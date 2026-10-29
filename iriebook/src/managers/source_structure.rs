//! Source correspondence from portable Refresh evidence. No canonical write,
//! acceptance, new source coverage, or AI call is performed.

use super::editorial_drafts::EditorialDraftManager;
use crate::{
    engines::traits::SourceStructureEngine,
    resource_access::editorial_store::EditorialStore,
    utilities::{
        editorial_drafts::{DraftCheckpoint, EditorialToken},
        source_structure::{
            SourceChapterEvidence, SourceSectionAssignment, SourceStructurePlan,
            SourceStructurePreview,
        },
        translation_chapters::ChapterRecord,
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
        let captured = EditorialStore::read_snapshot(edition, &expected.baseline.source)?;
        let sections = self.drafts.editorial.chapters.detect(&captured)?;
        let mut records = Vec::new();
        let mut previous = Vec::new();
        for ((chapter, draft), section) in expected
            .baseline
            .chapters
            .iter()
            .zip(&expected.chapters)
            .zip(sections)
        {
            let source = captured[section.range].to_owned();
            records.push(ChapterRecord {
                id: chapter.id,
                kind: chapter.kind,
                heading: chapter.heading.clone(),
                source: source.clone(),
                body: captured[section.body_range].to_owned(),
            });
            previous.push(SourceChapterEvidence {
                chapter: chapter.clone(),
                source,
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
            captured_source: expected.baseline.source.clone(),
            external_source: review.external_source,
            source,
            previous,
            alignment,
        })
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
