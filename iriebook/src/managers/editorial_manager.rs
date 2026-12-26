//! Durable manual chapter editing and whole-chapter acceptance. No AI or Git
//! commit is implicit. External changes block writes pending explicit Refresh.

use crate::{
    engines::traits::{EditorialTransitionEngine, TranslationChapterEngine},
    resource_access::{
        edition_files,
        editorial_store::{EditorialLease, EditorialStore},
        translation_metadata as metadata_files,
        translation_store::TranslationStore,
    },
    utilities::{
        editorial::{
            EditorialChapter, EditorialChapterText, EditorialState, EditorialWorkspace,
            MetadataChapter, Snapshot, SnapshotContents,
        },
        editorial_drafts::ChapterEdit,
        translation::TRANSLATION_FORMAT_VERSION,
        translation_chapters::ChapterId,
        translation_metadata,
    },
};
use anyhow::{Context, Result, ensure};
use chrono::Utc;
use std::{path::Path, sync::Arc};
use uuid::Uuid;

pub struct EditorialManager {
    pub(super) chapters: Arc<dyn TranslationChapterEngine>,
    pub(super) transitions: Arc<dyn EditorialTransitionEngine>,
}

impl Default for EditorialManager {
    fn default() -> Self {
        use crate::engines::translation::contracts::{EditorialTransitions, TranslationChapters};
        Self::new(
            Arc::new(TranslationChapters),
            Arc::new(EditorialTransitions),
        )
    }
}

impl EditorialManager {
    pub fn new(
        chapters: Arc<dyn TranslationChapterEngine>,
        transitions: Arc<dyn EditorialTransitionEngine>,
    ) -> Self {
        Self {
            chapters,
            transitions,
        }
    }

    /// Move legacy portable history sidecars and unreferenced snapshots into the local cache
    /// under the edition writer lease. The active translation state is left untouched.
    pub fn migrate_local_history(&self, edition: &Path) -> Result<()> {
        let lease = EditorialStore::lease(edition)?;
        EditorialStore::migrate_local_history_locked(&lease)
    }

    pub fn initialize(&self, source: &Path, edition: &Path) -> Result<EditorialWorkspace> {
        let text = EditorialStore::initial_source(source, edition)?;
        let lease = EditorialStore::lease(edition)?;
        if let Some(state) = lease.load()? {
            self.validate_captured(&lease, &state)?;
            if state.metadata.is_none() {
                let source_folder = source
                    .parent()
                    .filter(|path| !path.as_os_str().is_empty())
                    .unwrap_or_else(|| Path::new("."));
                edition_files::copy_missing_companions(source_folder, edition)?;
                if let Some((metadata, snapshot)) = metadata_chapter(edition)? {
                    // Existing translations gain the chapter on their first clean open.
                    // This is a normal editorial transition: unaccepted, new revision,
                    // and no publication file is written.
                    let mut upgraded = state.clone();
                    upgraded.revision = Uuid::new_v4();
                    upgraded.metadata = Some(metadata);
                    self.prepare(&lease, Some(&state), &upgraded, &[snapshot], None)?;
                    lease.finish()?;
                    return workspace(edition, upgraded);
                }
            }
            // Older metadata chapters did not store the edition-file baseline. Seed it when
            // the files still carry the captured source, so a refresh does not look like an
            // external edit at first acceptance. A real external edit stays unseeded.
            if let Some(metadata) = state.metadata.as_ref()
                && metadata.applied.is_none()
                && metadata_matches_current_files(edition, metadata)?
            {
                let mut upgraded = state.clone();
                upgraded.revision = Uuid::new_v4();
                upgraded
                    .metadata
                    .as_mut()
                    .expect("metadata presence checked above")
                    .applied = Some(metadata.source.clone());
                self.prepare(&lease, Some(&state), &upgraded, &[], None)?;
                lease.finish()?;
                return workspace(edition, upgraded);
            }
            return workspace(edition, state);
        }
        let manifest =
            TranslationStore::load_edition(edition)?.context("Edition manifest missing")?;
        let sections = self.chapters.detect(&text)?;
        let source_snapshot = Snapshot::new(text.clone());
        let empty = Snapshot::new(String::new());
        let mut snapshots = vec![source_snapshot.clone(), empty.clone()];
        let chapters = sections
            .into_iter()
            .map(|section| {
                let source = Snapshot::new(text[section.range].to_owned());
                let chapter = EditorialChapter {
                    id: ChapterId::new(),
                    kind: section.kind,
                    heading: section.heading,
                    source: source.id.clone(),
                    captured_manuscript: None,
                    working: empty.id.clone(),
                    acceptances: Vec::new(),
                    source_resolutions: Vec::new(),
                    retired: false,
                };
                snapshots.push(source);
                chapter
            })
            .collect();
        let metadata = metadata_chapter(edition)?.map(|(metadata, snapshot)| {
            snapshots.push(snapshot);
            metadata
        });
        let state = EditorialState {
            format_version: TRANSLATION_FORMAT_VERSION,
            edition_id: manifest.edition_id,
            source_id: manifest.source_id,
            revision: Uuid::new_v4(),
            source: source_snapshot.id,
            source_structure: None,
            manuscript: empty.id,
            chapters,
            metadata,
        };
        self.prepare(&lease, None, &state, &snapshots, None)?;
        lease.finish()?;
        workspace(edition, state)
    }

    pub fn open(&self, edition: &Path) -> Result<EditorialWorkspace> {
        let lease = EditorialStore::lease(edition)?;
        let state = lease
            .load()?
            .context("Editorial workspace has not been initialized")?;
        self.validate_captured(&lease, &state)?;
        workspace(edition, state)
    }

    /// Read-only open for view projections. Same state and captured-snapshot validation,
    /// without taking the edition's writer lease while the snapshots are read.
    pub fn open_readonly(&self, edition: &Path) -> Result<EditorialWorkspace> {
        let (state, _) = self.open_readonly_evidence(edition)?;
        workspace(edition, state)
    }

    /// Read-only state plus every referenced snapshot, already validated. Projections that
    /// need source evidence use this rather than reading the state twice.
    pub fn open_readonly_evidence(
        &self,
        edition: &Path,
    ) -> Result<(EditorialState, SnapshotContents)> {
        let state = EditorialStore::read_state(edition)?;
        let snapshots = EditorialStore::read_state_snapshots(edition, &state)?;
        let cover_config = metadata_files::cover_config(edition)?;
        self.transitions.validate_state(
            &state,
            &snapshots,
            self.chapters.as_ref(),
            &cover_config,
        )?;
        Ok((state, snapshots))
    }

    pub fn save_chapter(
        &self,
        edition: &Path,
        expected: &EditorialState,
        id: ChapterId,
        text: &str,
    ) -> Result<EditorialWorkspace> {
        let lease = EditorialStore::lease(edition)?;
        let edits = self.edits_with_replacement(edition, expected, id, text)?;
        let (updated, snapshots) = self
            .transitions
            .plan_edits(expected, &edits, Uuid::new_v4())?;
        self.prepare(&lease, Some(expected), &updated, &snapshots, None)?;
        lease.finish()?;
        workspace(edition, updated)
    }

    /// The one "replace this chapter, retain every other working snapshot" assembly shared
    /// by manual save and source-edit application.
    pub(super) fn workspace_from(
        &self,
        edition: &Path,
        state: EditorialState,
    ) -> Result<EditorialWorkspace> {
        workspace(edition, state)
    }

    pub(super) fn edits_with_replacement(
        &self,
        edition: &Path,
        expected: &EditorialState,
        id: ChapterId,
        text: &str,
    ) -> Result<Vec<ChapterEdit>> {
        ensure!(
            expected.chapters.iter().any(|chapter| chapter.id == id),
            "Chapter does not belong to this edition"
        );
        expected
            .chapters
            .iter()
            .map(|chapter| {
                Ok(ChapterEdit {
                    id: chapter.id,
                    text: if chapter.id == id {
                        text.to_owned()
                    } else {
                        EditorialStore::read_snapshot(edition, &chapter.working)?
                    },
                })
            })
            .collect()
    }

    pub fn accept_chapter(
        &self,
        edition: &Path,
        expected: &EditorialState,
        id: ChapterId,
    ) -> Result<EditorialWorkspace> {
        let lease = EditorialStore::lease(edition)?;
        let mut updated = expected.clone();
        if let Some(metadata) = expected
            .metadata
            .as_ref()
            .filter(|metadata| metadata.id == id)
        {
            let (source, translated, previous) = self.metadata_projection(edition, metadata)?;
            metadata_files::apply(edition, &source, &translated, previous.as_ref())?;
            self.transitions
                .append_acceptance(&mut updated, id, Uuid::new_v4(), Utc::now())?;
            updated.revision = Uuid::new_v4();
            self.prepare(&lease, Some(expected), &updated, &[], None)?;
            lease.finish()?;
            return workspace(edition, updated);
        }
        let chapter = updated
            .chapters
            .iter_mut()
            .find(|c| c.id == id)
            .context("Chapter does not belong to this edition")?;
        let text = EditorialStore::read_snapshot(edition, &chapter.working)?;
        ensure!(
            !text.trim().is_empty(),
            "An untranslated empty chapter cannot be accepted"
        );
        self.chapters.detect(&text)?;
        self.transitions
            .append_acceptance(&mut updated, id, Uuid::new_v4(), Utc::now())?;
        updated.revision = Uuid::new_v4();
        self.prepare(&lease, Some(expected), &updated, &[], None)?;
        lease.finish()?;
        workspace(edition, updated)
    }

    /// Read and parse the three bundles an acceptance needs: the captured
    /// source projection, the translator's accepted projection, and the last
    /// projection written to the edition files (the conflict baseline).
    pub(super) fn metadata_projection(
        &self,
        edition: &Path,
        metadata: &MetadataChapter,
    ) -> Result<(
        translation_metadata::MetadataBundle,
        translation_metadata::MetadataBundle,
        Option<translation_metadata::MetadataBundle>,
    )> {
        let source_text = EditorialStore::read_snapshot(edition, &metadata.source)?;
        let source = translation_metadata::parse(&source_text)?;
        let working_text = EditorialStore::read_snapshot(edition, &metadata.working)?;
        let translated = metadata_files::validate_translation(edition, &working_text, &source)?;
        let previous = metadata_conflict_baseline(edition, metadata, &source)?;
        Ok((source, translated, previous))
    }

    pub fn recover_interrupted_save(&self, edition: &Path) -> Result<EditorialWorkspace> {
        let lease = EditorialStore::lease(edition)?;
        self.validated_recovery(&lease)?
            .context("No interrupted editorial save is available")?;
        let state = lease.finish()?;
        workspace(edition, state)
    }

    pub fn recovery_required(&self, edition: &Path) -> Result<bool> {
        let lease = EditorialStore::lease(edition)?;
        Ok(self.validated_recovery(&lease)?.is_some())
    }

    /// Read whether an interrupted editorial intent exists without taking the writer lease.
    /// A present intent still goes through `recovery_required` under the lease.
    pub fn pending_editorial_present(&self, edition: &Path) -> Result<bool> {
        EditorialStore::pending_present(edition)
    }

    fn validated_recovery(
        &self,
        lease: &EditorialLease<'_>,
    ) -> Result<Option<crate::utilities::editorial::PendingEditorialWrite>> {
        let Some(intent) = lease.pending_write()? else {
            return Ok(None);
        };
        self.transitions
            .validate_transition(intent.previous.as_ref(), &intent.next)?;
        self.validate_captured(lease, &intent.next)?;
        if let Some(current) = lease.stored_state()? {
            self.validate_captured(lease, &current)?;
        }
        Ok(Some(intent))
    }

    /// Explicit first phase for interrupted-write recovery. Policy checks and
    /// intent publication share a lease, just as they do for ordinary saves.
    pub fn prepare_save(
        &self,
        edition: &Path,
        expected: Option<&EditorialState>,
        next: &EditorialState,
        snapshots: &[Snapshot],
    ) -> Result<()> {
        let lease = EditorialStore::lease(edition)?;
        self.prepare(&lease, expected, next, snapshots, None)
    }
    pub(super) fn validate_captured(
        &self,
        lease: &EditorialLease<'_>,
        state: &EditorialState,
    ) -> Result<()> {
        let cover_config = metadata_files::cover_config(lease.edition())?;
        self.validate_captured_with_config(lease, state, &cover_config)
    }

    fn validate_captured_with_config(
        &self,
        lease: &EditorialLease<'_>,
        state: &EditorialState,
        cover_config: &crate::utilities::cover_field_config::CoverFieldConfig,
    ) -> Result<()> {
        self.transitions.validate_state(
            state,
            &lease.snapshots(state)?,
            self.chapters.as_ref(),
            cover_config,
        )
    }

    pub(super) fn prepare(
        &self,
        lease: &EditorialLease<'_>,
        expected: Option<&EditorialState>,
        next: &EditorialState,
        snapshots: &[Snapshot],
        observed: Option<&crate::utilities::editorial::SnapshotId>,
    ) -> Result<()> {
        lease.check_baseline(expected, observed)?;
        let cover_config = metadata_files::cover_config(lease.edition())?;
        if let Some(current) = lease.stored_state()? {
            self.validate_captured_with_config(lease, &current, &cover_config)?;
        }
        self.transitions.validate_transition(expected, next)?;
        lease.stage(snapshots)?;
        self.validate_captured_with_config(lease, next, &cover_config)?;
        lease.prepare(expected, next, observed)
    }
}

/// The initial metadata chapter for one edition, or `None` when the edition has
/// no translatable metadata fields. Shared by new initialization and the
/// clean-open upgrade of older editions.
fn metadata_chapter(edition: &Path) -> Result<Option<(MetadataChapter, Snapshot)>> {
    let bundle = metadata_files::source_bundle(edition)?;
    if bundle.is_empty() {
        return Ok(None);
    }
    let snapshot = Snapshot::new(translation_metadata::render(&bundle));
    let chapter = MetadataChapter {
        id: ChapterId::new(),
        source: snapshot.id.clone(),
        working: snapshot.id.clone(),
        acceptances: Vec::new(),
        // Edition creation writes this projection to the publication files. It is the
        // conflict baseline until the first acceptance replaces it.
        applied: Some(snapshot.id.clone()),
    };
    Ok(Some((chapter, snapshot)))
}

/// True when the edition's publication files still carry the metadata chapter's
/// captured source projection. Used to seed the conflict baseline for chapters
/// created before the baseline was stored.
pub(super) fn metadata_matches_current_files(
    edition: &Path,
    metadata: &MetadataChapter,
) -> Result<bool> {
    let source_text = EditorialStore::read_snapshot(edition, &metadata.source)?;
    let source = translation_metadata::parse(&source_text)?;
    let Ok(files) = metadata_files::source_bundle(edition) else {
        return Ok(false);
    };
    let current = translation_metadata::parse(&translation_metadata::render(&files))?;
    Ok(source == current)
}

/// The projection currently written to the edition files, or the captured source when an
/// older chapter has no stored baseline and its files still match that source.
pub(super) fn metadata_conflict_baseline(
    edition: &Path,
    metadata: &MetadataChapter,
    source: &translation_metadata::MetadataBundle,
) -> Result<Option<translation_metadata::MetadataBundle>> {
    match metadata.applied.as_ref() {
        Some(id) => {
            let text = EditorialStore::read_snapshot(edition, id)?;
            Ok(Some(translation_metadata::parse(&text)?))
        }
        None if metadata_matches_current_files(edition, metadata)? => Ok(Some(source.clone())),
        None => Ok(None),
    }
}

pub(super) fn workspace(edition: &Path, state: EditorialState) -> Result<EditorialWorkspace> {
    let chapters = state
        .chapters
        .iter()
        .map(|chapter| {
            let observed = state.observed_descriptor(chapter.id);
            Ok(EditorialChapterText {
                id: chapter.id,
                source: EditorialStore::read_snapshot(
                    edition,
                    observed.map_or(&chapter.source, |(entry, _)| &entry.source),
                )?,
                retained: observed.is_some_and(|(_, retained)| retained),
                retired: chapter.retired,
                observed_source_differs: observed
                    .is_some_and(|(entry, _)| entry.source != chapter.source),
                working: EditorialStore::read_snapshot(edition, &chapter.working)?,
                edited_since_acceptance: chapter.acceptance_state()
                    == crate::utilities::editorial::AcceptanceState::Edited,
            })
        })
        .collect::<Result<_>>()?;
    let metadata = state
        .metadata
        .as_ref()
        .map(|metadata| -> Result<EditorialChapterText> {
            Ok(EditorialChapterText {
                id: metadata.id,
                source: EditorialStore::read_snapshot(edition, &metadata.source)?,
                working: EditorialStore::read_snapshot(edition, &metadata.working)?,
                edited_since_acceptance: metadata
                    .acceptances
                    .last()
                    .is_some_and(|accepted| accepted.translation != metadata.working),
                retained: false,
                retired: false,
                observed_source_differs: false,
            })
        })
        .transpose()?;
    Ok(EditorialWorkspace {
        state,
        chapters,
        metadata,
    })
}
