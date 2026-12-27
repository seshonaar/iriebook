//! Editor branch lifecycle and explicit Refresh. External Markdown has no durable
//! chapter IDs, so importing it requires explicit complete chapter assignments.

use crate::{
    managers::editorial_manager::{EditorialManager, metadata_conflict_baseline},
    resource_access::{
        editorial_store::{EditorialLease, EditorialStore},
        translation_metadata as metadata_files,
    },
    utilities::{
        editorial::{EditorialState, MetadataChapter, Snapshot, SnapshotId},
        editorial_drafts::{
            ChapterEdit, DraftChapter, DraftCheckpoint, DraftMetadataChapter, EditorialToken,
            RefreshResult,
        },
        translation::TRANSLATION_FORMAT_VERSION,
        translation_chapters::ChapterId,
        translation_metadata,
    },
};
use anyhow::{Context, Result, ensure};
use std::{path::Path, sync::Arc};

pub struct EditorialDraftManager {
    pub(super) editorial: Arc<EditorialManager>,
}

impl Default for EditorialDraftManager {
    fn default() -> Self {
        Self::new(Arc::new(EditorialManager::default()))
    }
}

impl EditorialDraftManager {
    pub fn new(editorial: Arc<EditorialManager>) -> Self {
        Self { editorial }
    }

    /// List usable local checkpoints. An unavailable or malformed local branch is parked
    /// under the ignored local quarantine folder and skipped: local history is optional
    /// evidence and must never make the saved edition unopenable.
    pub fn list_checkpoints(&self, edition: &Path) -> Result<Vec<DraftCheckpoint>> {
        let lease = EditorialStore::lease(edition)?;
        let mut checkpoints = Vec::new();
        for id in lease.checkpoint_ids()? {
            let loaded = lease.load_checkpoint(id).and_then(|checkpoint| {
                self.validate_checkpoint(&lease, &checkpoint)?;
                Ok(checkpoint)
            });
            match loaded {
                Ok(checkpoint) => checkpoints.push(checkpoint),
                Err(error) => match lease.quarantine_checkpoint(id) {
                    Ok(path) => tracing::warn!(
                        checkpoint = %id,
                        error = %format!("{error:#}"),
                        quarantine = %path.display(),
                        "Parked unusable local editor checkpoint"
                    ),
                    Err(quarantine_error) => tracing::warn!(
                        checkpoint = %id,
                        error = %format!("{error:#}"),
                        quarantine_error = %format!("{quarantine_error:#}"),
                        "Skipped unusable local editor checkpoint without blocking open"
                    ),
                },
            }
        }
        Ok(checkpoints)
    }

    /// Loading a named branch does not replay it or select a latest checkpoint.
    pub fn resume_checkpoint(&self, edition: &Path, id: EditorialToken) -> Result<DraftCheckpoint> {
        let lease = EditorialStore::lease(edition)?;
        let checkpoint = lease.load_checkpoint(id)?;
        self.validate_checkpoint(&lease, &checkpoint)?;
        Ok(checkpoint)
    }

    pub fn start(&self, edition: &Path) -> Result<DraftCheckpoint> {
        let baseline = self.editorial.open(edition)?.state;
        let checkpoint = checkpoint_from_state(EditorialToken::new_v4(), baseline);
        let lease = EditorialStore::lease(edition)?;
        self.validate_checkpoint(&lease, &checkpoint)?;
        lease.save_checkpoint(None, &checkpoint, &[])?;
        Ok(checkpoint)
    }

    /// Adopt the checkpoint after a canonical transition that already committed the
    /// new baseline (retirement, proposal application, coverage advancement). The
    /// transition owns the write; this only advances the persisted draft so the next
    /// Refresh compares against the same revision the session holds.
    pub fn adopt_published(
        &self,
        edition: &Path,
        expected: &DraftCheckpoint,
        state: EditorialState,
    ) -> Result<DraftCheckpoint> {
        let lease = EditorialStore::lease(edition)?;
        lease.ensure_checkpoint(expected)?;
        self.validate_checkpoint(&lease, expected)?;
        let updated = checkpoint_from_state(expected.id, state);
        self.editorial
            .transitions
            .validate_successor(expected, &updated)?;
        self.validate_checkpoint(&lease, &updated)?;
        lease.advance_checkpoint(expected, &updated)?;
        Ok(updated)
    }

    pub fn edit(
        &self,
        edition: &Path,
        expected: &DraftCheckpoint,
        id: ChapterId,
        text: &str,
    ) -> Result<DraftCheckpoint> {
        let lease = EditorialStore::lease(edition)?;
        lease.ensure_checkpoint(expected)?;
        self.validate_checkpoint(&lease, expected)?;
        if expected
            .baseline
            .metadata
            .as_ref()
            .is_some_and(|metadata| metadata.id == id)
        {
            let mut updated = expected.clone();
            let draft = updated
                .metadata
                .as_mut()
                .context("Metadata chapter is missing from this editor checkpoint")?;
            if EditorialStore::read_snapshot(edition, &draft.text)? == text {
                return Ok(expected.clone());
            }
            let snapshot = Snapshot::new(text.into());
            draft.text = snapshot.id.clone();
            updated.revision = EditorialToken::new_v4();
            self.validate_checkpoint(&lease, &updated)?;
            lease.save_checkpoint(Some(expected), &updated, &[snapshot])?;
            return Ok(updated);
        }
        let mut updated = expected.clone();
        let chapter = updated
            .chapters
            .iter_mut()
            .find(|c| c.id == id)
            .context("Chapter does not belong to this editor checkpoint")?;
        // A mounted editor acknowledges its whole buffer on every settlement, so an
        // idle acknowledgment repeats text this checkpoint already publishes. Naming
        // a fresh revision there rewrites tracked editorial state for no editorial
        // reason, which would keep a settled library permanently unpullable.
        if EditorialStore::read_snapshot(edition, &chapter.text)? == text {
            return Ok(expected.clone());
        }
        let snapshot = Snapshot::new(text.into());
        chapter.text = snapshot.id.clone();
        updated.revision = EditorialToken::new_v4();
        self.validate_checkpoint(&lease, &updated)?;
        lease.save_checkpoint(Some(expected), &updated, &[snapshot])?;
        Ok(updated)
    }

    pub fn texts(&self, edition: &Path, checkpoint: &DraftCheckpoint) -> Result<Vec<ChapterEdit>> {
        checkpoint
            .chapters
            .iter()
            .map(|chapter| {
                Ok(ChapterEdit {
                    id: chapter.id,
                    text: EditorialStore::read_snapshot(edition, &chapter.text)?,
                })
            })
            .collect()
    }

    pub fn metadata_text(
        &self,
        edition: &Path,
        checkpoint: &DraftCheckpoint,
    ) -> Result<Option<ChapterEdit>> {
        checkpoint
            .metadata
            .as_ref()
            .map(|metadata| {
                Ok(ChapterEdit {
                    id: metadata.id,
                    text: EditorialStore::read_snapshot(edition, &metadata.text)?,
                })
            })
            .transpose()
    }

    /// Observe the original book's current metadata files and project the
    /// changes into the metadata chapter without writing anything.
    pub fn metadata_refresh_preview(
        &self,
        source: &Path,
        edition: &Path,
        expected: &DraftCheckpoint,
    ) -> Result<translation_metadata::MetadataRefresh> {
        let lease = EditorialStore::lease(edition)?;
        self.validate_checkpoint(&lease, expected)?;
        self.metadata_refresh_plan(source, edition, expected)
    }

    fn metadata_refresh_plan(
        &self,
        source: &Path,
        edition: &Path,
        expected: &DraftCheckpoint,
    ) -> Result<translation_metadata::MetadataRefresh> {
        let metadata = expected
            .baseline
            .metadata
            .as_ref()
            .context("This edition has no metadata chapter to refresh")?;
        let draft = expected
            .metadata
            .as_ref()
            .context("Metadata chapter is missing from this editor checkpoint")?;
        let source_folder = source
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let upstream = metadata_files::source_bundle(source_folder)?;
        ensure!(
            !upstream.is_empty(),
            "The original book has no metadata to refresh"
        );
        let old_source = translation_metadata::parse(&EditorialStore::read_snapshot(
            edition,
            &metadata.source,
        )?)?;
        let old_working =
            translation_metadata::parse(&EditorialStore::read_snapshot(edition, &draft.text)?)?;
        let config = metadata_files::cover_config(edition)?;
        translation_metadata::merge_refresh_with_config(
            &old_source,
            &old_working,
            &upstream,
            &config,
        )
    }

    /// Explicitly rebase the metadata source on the original book. Working
    /// translations are preserved where still valid, acceptance history is
    /// untouched, and publication files are not written until the chapter is
    /// accepted again.
    pub fn refresh_metadata(
        &self,
        source: &Path,
        edition: &Path,
        expected: &DraftCheckpoint,
    ) -> Result<DraftCheckpoint> {
        let lease = EditorialStore::lease(edition)?;
        lease.ensure_checkpoint(expected)?;
        self.validate_checkpoint(&lease, expected)?;
        if expected.baseline.metadata.is_none() {
            return Ok(expected.clone());
        }
        let refresh = self.metadata_refresh_plan(source, edition, expected)?;
        if refresh.is_empty() {
            return Ok(expected.clone());
        }
        let source_snapshot = Snapshot::new(translation_metadata::render(&refresh.source));
        let working_snapshot = Snapshot::new(translation_metadata::render(&refresh.working));
        let mut state = expected.baseline.clone();
        state.revision = EditorialToken::new_v4();
        let metadata = state
            .metadata
            .as_mut()
            .expect("metadata presence checked above");
        metadata.source = source_snapshot.id.clone();
        metadata.working = working_snapshot.id.clone();
        let updated = checkpoint_from_state(expected.id, state);
        self.publish(
            &lease,
            expected,
            &updated,
            &[source_snapshot, working_snapshot],
        )?;
        Ok(updated)
    }

    /// Immutable presentation of the checkpoint's captured saved state, NOT a
    /// reload of current canonical files or an implicit external Refresh.
    pub fn captured_workspace(
        &self,
        edition: &Path,
        state: &EditorialState,
    ) -> Result<crate::utilities::editorial::EditorialWorkspace> {
        super::editorial_manager::workspace(edition, state.clone())
    }

    /// Immutable evidence already captured by an explicit Refresh.
    pub fn review_texts(
        &self,
        edition: &Path,
        review: &crate::utilities::editorial_drafts::RefreshReview,
    ) -> Result<(String, String)> {
        Ok((
            EditorialStore::read_snapshot(edition, &review.external_source)?,
            EditorialStore::read_snapshot(edition, &review.external_manuscript)?,
        ))
    }

    pub fn flush(&self, edition: &Path, expected: &DraftCheckpoint) -> Result<DraftCheckpoint> {
        let lease = EditorialStore::lease(edition)?;
        lease.ensure_checkpoint(expected)?;
        self.validate_checkpoint(&lease, expected)?;
        let edits = self.texts(edition, expected)?;
        let (mut state, mut snapshots) = self.editorial.transitions.plan_edits(
            &expected.baseline,
            &edits,
            EditorialToken::new_v4(),
        )?;
        if let (Some(saved), Some(draft)) = (state.metadata.as_mut(), expected.metadata.as_ref()) {
            let snapshot = Snapshot::new(EditorialStore::read_snapshot(edition, &draft.text)?);
            saved.working = snapshot.id.clone();
            snapshots.push(snapshot);
        }
        let updated = checkpoint_from_state(expected.id, state);
        // Nothing to publish: the checkpoint already names this exact state, so keep
        // its revision instead of dirtying tracked files. The external-manuscript
        // guard still runs, so a pull behind an open editor stays refused rather than
        // silently accepted. Acceptance never takes this path: it always appends a
        // record with its own identity and time.
        if plans_no_change(&expected.baseline, &updated.baseline) {
            lease.check_baseline(Some(&expected.baseline), None)?;
            return Ok(expected.clone());
        }
        self.publish(&lease, expected, &updated, &snapshots)?;
        Ok(updated)
    }

    pub fn accept(
        &self,
        edition: &Path,
        expected: &DraftCheckpoint,
        id: ChapterId,
    ) -> Result<DraftCheckpoint> {
        let lease = EditorialStore::lease(edition)?;
        lease.ensure_checkpoint(expected)?;
        self.validate_checkpoint(&lease, expected)?;
        let edits = self.texts(edition, expected)?;
        if let Some(metadata) = expected
            .baseline
            .metadata
            .as_ref()
            .filter(|metadata| metadata.id == id)
        {
            return self.accept_metadata(edition, &lease, expected, &edits, metadata);
        }
        let text = &edits
            .iter()
            .find(|edit| edit.id == id)
            .context("Chapter does not belong to this editor checkpoint")?
            .text;
        ensure!(
            !text.trim().is_empty(),
            "An untranslated empty chapter cannot be accepted"
        );
        self.editorial.chapters.detect(text)?;
        let (mut state, snapshots) = self.editorial.transitions.plan_edits(
            &expected.baseline,
            &edits,
            EditorialToken::new_v4(),
        )?;
        self.editorial.transitions.append_acceptance(
            &mut state,
            id,
            EditorialToken::new_v4(),
            chrono::Utc::now(),
        )?;
        let updated = checkpoint_from_state(expected.id, state);
        self.publish(&lease, expected, &updated, &snapshots)?;
        Ok(updated)
    }

    pub fn refresh(
        &self,
        source: &Path,
        edition: &Path,
        expected: &DraftCheckpoint,
    ) -> Result<RefreshResult> {
        let checkpoint = self.prepare_refresh(edition, expected)?;
        self.observe_refresh(source, edition, &checkpoint)
    }

    /// Settle safe pending input before observing external files. Session owners
    /// retain this successful revision even if a later source read/capture fails.
    pub fn prepare_refresh(
        &self,
        edition: &Path,
        expected: &DraftCheckpoint,
    ) -> Result<DraftCheckpoint> {
        ensure!(
            self.resume_checkpoint(edition, expected.id)? == *expected,
            "Editor checkpoint changed; reload explicitly"
        );
        let (state, manuscript) = self.inspect(edition)?;
        let unchanged = state == expected.baseline
            && SnapshotId::for_text(&manuscript) == expected.baseline.manuscript;
        if unchanged && expected.is_dirty() {
            self.flush(edition, expected)
        } else {
            Ok(expected.clone())
        }
    }

    /// Explicit observation phase; no implicit publication of pending wording.
    pub fn observe_refresh(
        &self,
        source: &Path,
        edition: &Path,
        checkpoint: &DraftCheckpoint,
    ) -> Result<RefreshResult> {
        ensure!(
            self.resume_checkpoint(edition, checkpoint.id)? == *checkpoint,
            "Editor checkpoint changed; reload explicitly"
        );
        let source = EditorialStore::initial_source(source, edition)?;
        // Reinspect after any flush so a concurrent external save is captured,
        // not hidden by the earlier clean observation. Never retry a failed flush.
        let (state, manuscript) = self.inspect(edition)?;
        let clean = state == checkpoint.baseline
            && SnapshotId::for_text(&manuscript) == checkpoint.baseline.manuscript
            && SnapshotId::for_text(&source) == checkpoint.baseline.source;
        let review = if clean {
            None
        } else {
            let lease = EditorialStore::lease(edition)?;
            self.validate_checkpoint(&lease, checkpoint)?;
            let (observed, _) = lease.inspect()?;
            self.editorial.validate_captured(&lease, &observed)?;
            Some(lease.capture_review(checkpoint, source)?)
        };
        Ok(RefreshResult {
            checkpoint: checkpoint.clone(),
            review,
        })
    }

    pub fn resolve(
        &self,
        edition: &Path,
        expected: &DraftCheckpoint,
        review_id: EditorialToken,
        edits: &[ChapterEdit],
    ) -> Result<DraftCheckpoint> {
        let lease = EditorialStore::lease(edition)?;
        let review = lease.current_review(expected, review_id)?;
        self.validate_checkpoint(&lease, expected)?;
        self.editorial.validate_captured(&lease, &review.observed)?;
        let (mut state, snapshots) = self.editorial.transitions.plan_edits(
            &review.observed,
            edits,
            EditorialToken::new_v4(),
        )?;
        let mut snapshots = snapshots;
        if let (Some(saved), Some(draft)) = (state.metadata.as_mut(), expected.metadata.as_ref()) {
            let snapshot = Snapshot::new(EditorialStore::read_snapshot(edition, &draft.text)?);
            saved.working = snapshot.id.clone();
            snapshots.push(snapshot);
        }
        let updated = checkpoint_from_state(expected.id, state);
        self.editorial
            .transitions
            .validate_resolution(expected, &review, &updated)?;
        self.editorial.prepare(
            &lease,
            Some(&review.observed),
            &updated.baseline,
            &snapshots,
            Some(&review.external_manuscript),
        )?;
        lease.finish()?;
        lease.advance_checkpoint(expected, &updated)?;
        Ok(updated)
    }
    pub(super) fn validate_checkpoint(
        &self,
        lease: &EditorialLease<'_>,
        checkpoint: &DraftCheckpoint,
    ) -> Result<()> {
        self.editorial.transitions.validate_checkpoint(checkpoint)?;
        self.editorial
            .validate_captured(lease, &checkpoint.baseline)
    }

    /// Acceptance validates the projection, writes the edition files, and only
    /// then publishes the editorial record. The write is idempotent, so a retry
    /// after an interrupted publication does not look like an external edit.
    fn accept_metadata(
        &self,
        edition: &Path,
        lease: &EditorialLease<'_>,
        expected: &DraftCheckpoint,
        edits: &[ChapterEdit],
        metadata: &MetadataChapter,
    ) -> Result<DraftCheckpoint> {
        let draft = expected
            .metadata
            .as_ref()
            .context("Metadata chapter is missing from this editor checkpoint")?;
        let text = EditorialStore::read_snapshot(edition, &draft.text)?;
        ensure!(
            !text.trim().is_empty(),
            "An empty metadata chapter cannot be accepted"
        );
        let source_text = EditorialStore::read_snapshot(edition, &metadata.source)?;
        let source = translation_metadata::parse(&source_text)?;
        let translated = metadata_files::validate_translation(edition, &text, &source)?;
        let previous = metadata_conflict_baseline(edition, metadata, &source)?;
        metadata_files::apply(edition, &source, &translated, previous.as_ref())?;

        let (mut state, mut snapshots) = self.editorial.transitions.plan_edits(
            &expected.baseline,
            edits,
            EditorialToken::new_v4(),
        )?;
        let snapshot = Snapshot::new(text);
        state
            .metadata
            .as_mut()
            .context("Metadata chapter is missing from the planned state")?
            .working = snapshot.id.clone();
        snapshots.push(snapshot);
        self.editorial.transitions.append_acceptance(
            &mut state,
            metadata.id,
            EditorialToken::new_v4(),
            chrono::Utc::now(),
        )?;
        let updated = checkpoint_from_state(expected.id, state);
        self.publish(lease, expected, &updated, &snapshots)?;
        Ok(updated)
    }

    fn inspect(&self, edition: &Path) -> Result<(EditorialState, String)> {
        let lease = EditorialStore::lease(edition)?;
        let (state, manuscript) = lease.inspect()?;
        self.editorial.validate_captured(&lease, &state)?;
        Ok((state, manuscript))
    }

    fn publish(
        &self,
        lease: &EditorialLease<'_>,
        expected: &DraftCheckpoint,
        updated: &DraftCheckpoint,
        snapshots: &[Snapshot],
    ) -> Result<()> {
        self.editorial
            .transitions
            .validate_successor(expected, updated)?;
        self.editorial.prepare(
            lease,
            Some(&expected.baseline),
            &updated.baseline,
            snapshots,
            None,
        )?;
        lease.finish()?;
        lease.advance_checkpoint(expected, updated)
    }
}

/// A successor state that differs from the current baseline only by its identity
/// token plans no editorial change: same sources, snapshots, structure and
/// acceptance history.
fn plans_no_change(current: &EditorialState, planned: &EditorialState) -> bool {
    let mut normalized = current.clone();
    normalized.revision = planned.revision;
    normalized == *planned
}

pub(super) fn checkpoint_from_state(
    id: EditorialToken,
    baseline: EditorialState,
) -> DraftCheckpoint {
    DraftCheckpoint {
        format_version: TRANSLATION_FORMAT_VERSION,
        id,
        revision: EditorialToken::new_v4(),
        chapters: baseline
            .chapters
            .iter()
            .map(|c| DraftChapter {
                id: c.id,
                text: c.working.clone(),
            })
            .collect(),
        metadata: baseline
            .metadata
            .as_ref()
            .map(|metadata| DraftMetadataChapter {
                id: metadata.id,
                text: metadata.working.clone(),
            }),
        baseline,
    }
}
