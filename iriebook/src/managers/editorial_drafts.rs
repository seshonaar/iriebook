//! Editor branch lifecycle and explicit Refresh. External Markdown has no durable
//! chapter IDs, so importing it requires explicit complete chapter assignments.

use crate::{
    managers::editorial_manager::EditorialManager,
    resource_access::editorial_store::{EditorialLease, EditorialStore},
    utilities::{
        editorial::{EditorialState, Snapshot, SnapshotId},
        editorial_drafts::{
            ChapterEdit, DraftChapter, DraftCheckpoint, EditorialToken, RefreshResult,
        },
        translation::TRANSLATION_FORMAT_VERSION,
        translation_chapters::ChapterId,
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

    pub fn list_checkpoints(&self, edition: &Path) -> Result<Vec<DraftCheckpoint>> {
        let lease = EditorialStore::lease(edition)?;
        let checkpoints = lease.list_checkpoints()?;
        for checkpoint in &checkpoints {
            self.validate_checkpoint(&lease, checkpoint)?;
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
        let (state, snapshots) = self.editorial.transitions.plan_edits(
            &expected.baseline,
            &edits,
            EditorialToken::new_v4(),
        )?;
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
        let (state, snapshots) = self.editorial.transitions.plan_edits(
            &review.observed,
            edits,
            EditorialToken::new_v4(),
        )?;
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
        baseline,
    }
}
