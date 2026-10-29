//! Editor branch lifecycle and explicit Refresh. External Markdown has no durable
//! chapter IDs, so importing it requires explicit complete chapter assignments.

use crate::{
    managers::editorial_manager::EditorialManager,
    resource_access::{editorial_drafts::EditorialDraftStore, editorial_store::EditorialStore},
    utilities::{
        editorial::{ChapterAcceptance, EditorialState, Snapshot, SnapshotId},
        editorial_drafts::{
            ChapterEdit, DraftChapter, DraftCheckpoint, EditorialToken, RefreshResult,
        },
        translation::TRANSLATION_FORMAT_VERSION,
        translation_chapters::ChapterId,
    },
};
use anyhow::{Context, Result, ensure};
use std::path::Path;

pub struct EditorialDraftManager;

impl EditorialDraftManager {
    pub fn start(edition: &Path) -> Result<DraftCheckpoint> {
        let baseline = EditorialManager::open(edition)?.state;
        let checkpoint = checkpoint_from_state(EditorialToken::new_v4(), baseline);
        EditorialDraftStore::save(edition, None, &checkpoint, &[])?;
        Ok(checkpoint)
    }

    pub fn edit(
        edition: &Path,
        expected: &DraftCheckpoint,
        id: ChapterId,
        text: &str,
    ) -> Result<DraftCheckpoint> {
        let mut updated = expected.clone();
        let chapter = updated
            .chapters
            .iter_mut()
            .find(|c| c.id == id)
            .context("Chapter does not belong to this editor checkpoint")?;
        let snapshot = Snapshot::new(text.into());
        chapter.text = snapshot.id.clone();
        updated.revision = EditorialToken::new_v4();
        EditorialDraftStore::save(edition, Some(expected), &updated, &[snapshot])?;
        Ok(updated)
    }

    pub fn texts(edition: &Path, checkpoint: &DraftCheckpoint) -> Result<Vec<ChapterEdit>> {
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

    pub fn flush(edition: &Path, expected: &DraftCheckpoint) -> Result<DraftCheckpoint> {
        let edits = Self::texts(edition, expected)?;
        let (state, snapshots) = plan(&expected.baseline, &edits)?;
        let updated = checkpoint_from_state(expected.id, state);
        EditorialDraftStore::publish(edition, expected, &updated, &snapshots)?;
        Ok(updated)
    }

    pub fn accept(
        edition: &Path,
        expected: &DraftCheckpoint,
        id: ChapterId,
    ) -> Result<DraftCheckpoint> {
        let edits = Self::texts(edition, expected)?;
        let text = &edits
            .iter()
            .find(|edit| edit.id == id)
            .context("Chapter does not belong to this editor checkpoint")?
            .text;
        ensure!(
            !text.trim().is_empty(),
            "An untranslated empty chapter cannot be accepted"
        );
        crate::engines::translation::chapters::detect_sections(text)?;
        let (mut state, snapshots) = plan(&expected.baseline, &edits)?;
        let chapter = state
            .chapters
            .iter_mut()
            .find(|chapter| chapter.id == id)
            .unwrap();
        chapter.acceptances.push(ChapterAcceptance {
            acceptance_id: EditorialToken::new_v4(),
            accepted_at: chrono::Utc::now(),
            source_manuscript: state.source.clone(),
            source: chapter.source.clone(),
            translation: chapter.working.clone(),
        });
        let updated = checkpoint_from_state(expected.id, state);
        EditorialDraftStore::publish(edition, expected, &updated, &snapshots)?;
        Ok(updated)
    }

    pub fn refresh(
        source: &Path,
        edition: &Path,
        expected: &DraftCheckpoint,
    ) -> Result<RefreshResult> {
        ensure!(
            EditorialDraftStore::load(edition, expected.id)? == *expected,
            "Editor checkpoint changed; reload explicitly"
        );
        let (state, manuscript) = EditorialStore::inspect(edition)?;
        let unchanged = state == expected.baseline
            && SnapshotId::for_text(&manuscript) == expected.baseline.manuscript;
        let checkpoint = if unchanged && expected.is_dirty() {
            Self::flush(edition, expected)?
        } else {
            expected.clone()
        };
        let source = EditorialStore::initial_source(source, edition)?;
        // Reinspect after any flush so a concurrent external save is captured,
        // not hidden by the earlier clean observation. Never retry a failed flush.
        let (state, manuscript) = EditorialStore::inspect(edition)?;
        let clean = state == checkpoint.baseline
            && SnapshotId::for_text(&manuscript) == checkpoint.baseline.manuscript
            && SnapshotId::for_text(&source) == checkpoint.baseline.source;
        let review = if clean {
            None
        } else {
            Some(EditorialDraftStore::capture_review(
                edition,
                &checkpoint,
                source,
            )?)
        };
        Ok(RefreshResult { checkpoint, review })
    }

    pub fn resolve(
        edition: &Path,
        expected: &DraftCheckpoint,
        review_id: EditorialToken,
        edits: &[ChapterEdit],
    ) -> Result<DraftCheckpoint> {
        let review = EditorialDraftStore::load_review(edition, review_id)?;
        let (state, snapshots) = plan(&review.observed, edits)?;
        let updated = checkpoint_from_state(expected.id, state);
        EditorialDraftStore::resolve(edition, expected, review_id, &updated, &snapshots)?;
        Ok(updated)
    }
}

fn checkpoint_from_state(id: EditorialToken, baseline: EditorialState) -> DraftCheckpoint {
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
        baseline,
    }
}

fn plan(
    expected: &EditorialState,
    edits: &[ChapterEdit],
) -> Result<(EditorialState, Vec<Snapshot>)> {
    ensure!(
        expected.chapters.len() == edits.len()
            && expected
                .chapters
                .iter()
                .zip(edits)
                .all(|(chapter, edit)| chapter.id == edit.id),
        "Explicit assignment must include every chapter once in source order"
    );
    let mut state = expected.clone();
    state.revision = EditorialToken::new_v4();
    let mut snapshots = Vec::new();
    let mut manuscript = String::new();
    for (chapter, edit) in state.chapters.iter_mut().zip(edits) {
        let snapshot = Snapshot::new(edit.text.clone());
        chapter.working = snapshot.id.clone();
        manuscript.push_str(&snapshot.text);
        snapshots.push(snapshot);
    }
    let manuscript = Snapshot::new(manuscript);
    state.manuscript = manuscript.id.clone();
    snapshots.push(manuscript);
    Ok((state, snapshots))
}
