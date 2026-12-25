//! Default, stateless strategies. Managers depend on the traits, not these types.

use super::{
    chapters, editorial_adoption, editorial_state, editorial_validation, source_coverage,
    source_evolution, source_structure, source_update_planning,
};
use crate::{
    engines::traits::{
        EditorialTransitionEngine, SourceCoverageEngine, SourceEvolutionEngine,
        SourceStructureEngine, SourceUpdateApplicationEngine, SourceUpdatePlanningEngine,
        SourceUpdatePromptEngine, TranslationChapterEngine,
    },
    utilities::{
        cover_field_config::CoverFieldConfig,
        editorial::{EditorialState, Snapshot, SnapshotContents},
        editorial_drafts::{ChapterEdit, DraftCheckpoint, RefreshReview},
        source_structure::{
            SourceAdoptionInput, SourceAlignment, SourceCorrespondencePlan, SourceSectionAssignment,
        },
        translation_chapters::{ChapterId, ChapterReconciliation, ChapterRecord, DetectedSection},
    },
};
use anyhow::Result;
use chrono::{DateTime, Utc};
use uuid::Uuid;

pub struct TranslationChapters;

impl TranslationChapterEngine for TranslationChapters {
    fn detect(&self, source: &str) -> Result<Vec<DetectedSection>> {
        chapters::detect_sections(source)
    }
    fn reconcile(&self, previous: &[ChapterRecord], source: &str) -> Result<ChapterReconciliation> {
        chapters::reconcile_sections(previous, source)
    }
}

pub struct EditorialTransitions;

impl EditorialTransitionEngine for EditorialTransitions {
    fn adopt_structure(
        &self,
        input: SourceAdoptionInput<'_>,
        chapters: &dyn TranslationChapterEngine,
    ) -> Result<(EditorialState, Vec<Snapshot>)> {
        editorial_adoption::adopt(input, chapters)
    }
    fn plan_edits(
        &self,
        expected: &EditorialState,
        edits: &[ChapterEdit],
        revision: Uuid,
    ) -> Result<(EditorialState, Vec<Snapshot>)> {
        editorial_state::plan_chapter_edits(expected, edits, revision)
    }
    fn validate_transition(
        &self,
        previous: Option<&EditorialState>,
        next: &EditorialState,
    ) -> Result<()> {
        editorial_state::validate_transition(previous, next)
    }
    fn validate_state(
        &self,
        state: &EditorialState,
        contents: &SnapshotContents,
        chapters: &dyn TranslationChapterEngine,
        cover_config: &CoverFieldConfig,
    ) -> Result<()> {
        editorial_validation::validate_state(state, contents, chapters, cover_config)
    }
    fn validate_checkpoint(&self, checkpoint: &DraftCheckpoint) -> Result<()> {
        editorial_validation::validate_checkpoint(checkpoint)
    }
    fn validate_successor(&self, previous: &DraftCheckpoint, next: &DraftCheckpoint) -> Result<()> {
        editorial_validation::validate_successor(previous, next)
    }
    fn validate_resolution(
        &self,
        previous: &DraftCheckpoint,
        review: &RefreshReview,
        next: &DraftCheckpoint,
    ) -> Result<()> {
        editorial_validation::validate_resolution(previous, review, next)
    }
    fn append_acceptance(
        &self,
        state: &mut EditorialState,
        chapter: ChapterId,
        acceptance: Uuid,
        at: DateTime<Utc>,
    ) -> Result<()> {
        editorial_state::append_acceptance(state, chapter, acceptance, at)
    }

    fn advance_source_coverage(
        &self,
        expected: &EditorialState,
        chapter: ChapterId,
        observed: &crate::utilities::source_structure::ObservedSourceChapter,
        revision: Uuid,
        acceptance: Uuid,
        at: DateTime<Utc>,
    ) -> Result<EditorialState> {
        editorial_state::advance_source_coverage(
            expected, chapter, observed, revision, acceptance, at,
        )
    }
}

pub struct SourceStructures;

impl SourceStructureEngine for SourceStructures {
    fn records(
        &self,
        state: &EditorialState,
        contents: &SnapshotContents,
        chapters: &dyn TranslationChapterEngine,
    ) -> Result<Vec<ChapterRecord>> {
        source_structure::records(state, contents, chapters)
    }
    fn preview(
        &self,
        previous: &[ChapterRecord],
        source: &str,
        chapters: &dyn TranslationChapterEngine,
    ) -> Result<SourceAlignment> {
        source_structure::preview_with(previous, source, chapters)
    }
    fn plan(
        &self,
        previous: &[ChapterId],
        section_count: usize,
        assignments: &[SourceSectionAssignment],
    ) -> Result<SourceCorrespondencePlan> {
        source_structure::plan_correspondence(previous, section_count, assignments)
    }
}

pub struct SourceChanges;

impl SourceEvolutionEngine for SourceChanges {
    fn diff(
        &self,
        covered: &str,
        observed: &str,
    ) -> Result<crate::utilities::source_evolution::SourceChangeSet> {
        source_evolution::diff_sources(covered, observed)
    }
}

pub struct SourceUpdateApplications;

impl SourceUpdateApplicationEngine for SourceUpdateApplications {
    fn apply(
        &self,
        edit: &crate::utilities::source_update_proposal::SourceUpdateEdit,
        working: &str,
    ) -> crate::utilities::source_update_application::ApplicationOutcome {
        crate::utilities::source_update_application::apply(edit, working)
    }

    fn locate(
        &self,
        edit: &crate::utilities::source_update_proposal::SourceUpdateEdit,
        working: &str,
    ) -> crate::utilities::source_update_application::TargetLocation {
        crate::utilities::source_update_application::locate(edit, working)
    }
}

pub struct SourceUpdatePrompts;

impl SourceUpdatePromptEngine for SourceUpdatePrompts {
    fn messages(
        &self,
        prompt: &crate::engines::translation::source_update_prompt::SourceUpdatePrompt<'_>,
    ) -> Vec<crate::resource_access::translation_provider::Message> {
        crate::engines::translation::source_update_prompt::messages(prompt)
    }
}

pub struct SourceUpdatePlanner;

impl SourceUpdatePlanningEngine for SourceUpdatePlanner {
    fn plan(
        &self,
        request: &source_update_planning::SourceUpdatePlanningRequest<'_>,
    ) -> Result<source_update_planning::SourceUpdatePlanOutcome> {
        source_update_planning::plan(request)
    }
}

pub struct SourceCoverages;

impl SourceCoverageEngine for SourceCoverages {
    fn project_chapter(
        &self,
        chapter: &crate::utilities::editorial::EditorialChapter,
        observed: Option<&crate::utilities::source_structure::ObservedSourceChapter>,
        retained: bool,
        change_set: Option<&crate::utilities::source_evolution::SourceChangeSet>,
        contents: &crate::utilities::editorial::SnapshotContents,
    ) -> Result<crate::utilities::source_coverage::ChapterSourceCoverage> {
        source_coverage::project(chapter, observed, retained, change_set, contents)
    }
}
