//! Source correspondence and explicit adoption from portable Refresh evidence.
//! Adoption changes observed ordering, never existing translation-source coverage.

use super::editorial_drafts::{EditorialDraftManager, checkpoint_from_state};
use crate::{
    engines::traits::SourceStructureEngine,
    resource_access::editorial_store::EditorialStore,
    utilities::{
        editorial_drafts::{DraftCheckpoint, EditorialToken},
        source_structure::{
            SourceAdoptionInput, SourceChapterEvidence, SourceSectionAssignment,
            SourceStructurePlan, SourceStructurePreview,
        },
        translation_chapters::ChapterId,
    },
};
use anyhow::{Result, ensure};
use std::{path::Path, sync::Arc};

pub struct SourceStructureManager {
    drafts: Arc<EditorialDraftManager>,
    structures: Arc<dyn SourceStructureEngine>,
}

impl Default for SourceStructureManager {
    fn default() -> Self {
        Self::new(
            Arc::new(EditorialDraftManager::default()),
            Arc::new(crate::engines::translation::contracts::SourceStructures),
        )
    }
}

impl SourceStructureManager {
    pub fn new(
        drafts: Arc<EditorialDraftManager>,
        structures: Arc<dyn SourceStructureEngine>,
    ) -> Self {
        Self { drafts, structures }
    }

    pub fn preview(
        &self,
        edition: &Path,
        expected: &DraftCheckpoint,
        review_id: EditorialToken,
    ) -> Result<SourceStructurePreview> {
        let lease = EditorialStore::lease(edition)?;
        let review = lease.current_review(expected, review_id)?;
        self.drafts.validate_checkpoint(&lease, expected)?;
        self.drafts
            .editorial
            .validate_captured(&lease, &review.observed)?;
        ensure!(
            review.observed == expected.baseline,
            "Saved editorial state changed; reconcile the saved branch before reviewing source correspondence"
        );
        let contents = lease.snapshots(&expected.baseline)?;
        let records = self.structures.records(
            &expected.baseline,
            &contents,
            self.drafts.editorial.chapters.as_ref(),
        )?;
        let mut previous = Vec::new();
        for ((chapter, draft), record) in expected
            .baseline
            .chapters
            .iter()
            .zip(&expected.chapters)
            .zip(&records)
        {
            previous.push(SourceChapterEvidence {
                chapter: chapter.clone(),
                source: record.source.clone(),
                saved: EditorialStore::read_snapshot(edition, &chapter.working)?,
                pending: EditorialStore::read_snapshot(edition, &draft.text)?,
            });
        }
        let source = EditorialStore::read_snapshot(edition, &review.external_source)?;
        let alignment =
            self.structures
                .preview(&records, &source, self.drafts.editorial.chapters.as_ref())?;
        Ok(SourceStructurePreview {
            review_id,
            checkpoint_revision: expected.revision,
            captured_source: expected
                .baseline
                .source_structure
                .as_ref()
                .map(|structure| structure.source.clone())
                .unwrap_or_else(|| expected.baseline.source.clone()),
            external_source: review.external_source,
            source,
            previous,
            alignment,
        })
    }

    /// Explicit publication action, distinct from read-only preview/plan. Active
    /// assigned chapters are ordered first; unmatched wording remains retained at
    /// the end. Competing/pending translation edits must be settled separately.
    pub fn adopt(
        &self,
        edition: &Path,
        expected: &DraftCheckpoint,
        review_id: EditorialToken,
        assignments: &[SourceSectionAssignment],
    ) -> Result<DraftCheckpoint> {
        let lease = EditorialStore::lease(edition)?;
        let review = lease.current_review(expected, review_id)?;
        self.drafts.validate_checkpoint(&lease, expected)?;
        self.drafts
            .editorial
            .validate_captured(&lease, &review.observed)?;
        ensure!(
            !expected.is_dirty()
                && review.observed == expected.baseline
                && review.external_manuscript == expected.baseline.manuscript,
            "Settle pending and competing translation edits before adopting source structure"
        );
        let contents = lease.snapshots(&expected.baseline)?;
        let source = EditorialStore::read_snapshot(edition, &review.external_source)?;
        let previous: Vec<_> = expected
            .baseline
            .chapters
            .iter()
            .map(|chapter| chapter.id)
            .collect();
        let sections = self.drafts.editorial.chapters.detect(&source)?;
        let correspondence = self
            .structures
            .plan(&previous, sections.len(), assignments)?;
        let new_ids: Vec<_> = assignments
            .iter()
            .filter(|choice| choice.previous.is_none())
            .map(|_| ChapterId::new())
            .collect();
        let (next, snapshots) = self.drafts.editorial.transitions.adopt_structure(
            SourceAdoptionInput {
                baseline: &expected.baseline,
                review_id,
                source: &source,
                contents: &contents,
                correspondence: &correspondence,
                new_ids: &new_ids,
                revision: EditorialToken::new_v4(),
            },
            self.drafts.editorial.chapters.as_ref(),
        )?;
        let updated = checkpoint_from_state(expected.id, next);
        self.drafts.editorial.prepare(
            &lease,
            Some(&expected.baseline),
            &updated.baseline,
            &snapshots,
            None,
        )?;
        lease.finish()?;
        lease.advance_checkpoint(expected, &updated)?;
        Ok(updated)
    }

    /// Validate a complete explicit choice without applying or persisting it.
    /// Missing old chapters are retained, not discarded or treated as translated.
    pub fn plan(
        &self,
        edition: &Path,
        expected: &DraftCheckpoint,
        review_id: EditorialToken,
        assignments: &[SourceSectionAssignment],
    ) -> Result<SourceStructurePlan> {
        let preview = self.preview(edition, expected, review_id)?;
        let previous: Vec<_> = preview
            .previous
            .iter()
            .map(|evidence| evidence.chapter.id)
            .collect();
        let correspondence =
            self.structures
                .plan(&previous, preview.alignment.sections.len(), assignments)?;
        Ok(SourceStructurePlan {
            review_id,
            checkpoint_revision: expected.revision,
            external_source: preview.external_source,
            correspondence,
        })
    }
}
