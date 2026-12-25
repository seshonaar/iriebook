use anyhow::Result;
use iriebook::utilities::editorial_drafts::EditorialToken as Uuid;
use iriebook::{
    engines::{traits::*, translation::contracts::*},
    resource_access::{editorial_store::EditorialStore, translation_store::TranslationStore},
    utilities::{
        cover_field_config::CoverFieldConfig, editorial::*, editorial_drafts::*,
        source_structure::*, translation::EditionManifest, translation_chapters::*,
    },
};
use iriebook_ui_common::app_state::AppStateBuilder;
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

struct CheckedChapters {
    edition: PathBuf,
    detects: Arc<AtomicUsize>,
    reconciles: Arc<AtomicUsize>,
}

impl TranslationChapterEngine for CheckedChapters {
    fn detect(&self, source: &str) -> Result<Vec<DetectedSection>> {
        assert!(EditorialStore::lease(&self.edition).is_err());
        self.detects.fetch_add(1, Ordering::SeqCst);
        TranslationChapters.detect(source)
    }
    fn reconcile(&self, previous: &[ChapterRecord], source: &str) -> Result<ChapterReconciliation> {
        assert!(EditorialStore::lease(&self.edition).is_err());
        self.reconciles.fetch_add(1, Ordering::SeqCst);
        TranslationChapters.reconcile(previous, source)
    }
}

struct CheckedTransitions {
    edition: PathBuf,
    states: Arc<AtomicUsize>,
    plans: Arc<AtomicUsize>,
}

impl EditorialTransitionEngine for CheckedTransitions {
    fn adopt_structure(
        &self,
        input: SourceAdoptionInput<'_>,
        chapters: &dyn TranslationChapterEngine,
    ) -> Result<(EditorialState, Vec<Snapshot>)> {
        assert!(EditorialStore::lease(&self.edition).is_err());
        self.plans.fetch_add(1, Ordering::SeqCst);
        EditorialTransitions.adopt_structure(input, chapters)
    }
    fn plan_edits(
        &self,
        previous: &EditorialState,
        edits: &[ChapterEdit],
        revision: Uuid,
    ) -> Result<(EditorialState, Vec<Snapshot>)> {
        assert!(EditorialStore::lease(&self.edition).is_err());
        self.plans.fetch_add(1, Ordering::SeqCst);
        EditorialTransitions.plan_edits(previous, edits, revision)
    }
    fn validate_transition(
        &self,
        previous: Option<&EditorialState>,
        next: &EditorialState,
    ) -> Result<()> {
        assert!(EditorialStore::lease(&self.edition).is_err());
        EditorialTransitions.validate_transition(previous, next)
    }
    fn validate_state(
        &self,
        state: &EditorialState,
        contents: &SnapshotContents,
        chapters: &dyn TranslationChapterEngine,
        cover_config: &CoverFieldConfig,
    ) -> Result<()> {
        assert!(EditorialStore::lease(&self.edition).is_err());
        self.states.fetch_add(1, Ordering::SeqCst);
        EditorialTransitions.validate_state(state, contents, chapters, cover_config)
    }
    fn validate_checkpoint(&self, checkpoint: &DraftCheckpoint) -> Result<()> {
        EditorialTransitions.validate_checkpoint(checkpoint)
    }
    fn validate_successor(&self, previous: &DraftCheckpoint, next: &DraftCheckpoint) -> Result<()> {
        EditorialTransitions.validate_successor(previous, next)
    }
    fn validate_resolution(
        &self,
        previous: &DraftCheckpoint,
        review: &RefreshReview,
        next: &DraftCheckpoint,
    ) -> Result<()> {
        EditorialTransitions.validate_resolution(previous, review, next)
    }
    fn append_acceptance(
        &self,
        state: &mut EditorialState,
        chapter: ChapterId,
        id: Uuid,
        at: chrono::DateTime<chrono::Utc>,
    ) -> Result<()> {
        EditorialTransitions.append_acceptance(state, chapter, id, at)
    }
    fn advance_source_coverage(
        &self,
        expected: &EditorialState,
        chapter: ChapterId,
        observed: &ObservedSourceChapter,
        revision: Uuid,
        acceptance: Uuid,
        at: chrono::DateTime<chrono::Utc>,
    ) -> Result<EditorialState> {
        assert!(EditorialStore::lease(&self.edition).is_err());
        EditorialTransitions
            .advance_source_coverage(expected, chapter, observed, revision, acceptance, at)
    }
}

struct CheckedStructures {
    previews: Arc<AtomicUsize>,
    plans: Arc<AtomicUsize>,
}

impl SourceStructureEngine for CheckedStructures {
    fn records(
        &self,
        state: &EditorialState,
        contents: &SnapshotContents,
        chapters: &dyn TranslationChapterEngine,
    ) -> Result<Vec<ChapterRecord>> {
        SourceStructures.records(state, contents, chapters)
    }
    fn preview(
        &self,
        previous: &[ChapterRecord],
        source: &str,
        chapters: &dyn TranslationChapterEngine,
    ) -> Result<SourceAlignment> {
        self.previews.fetch_add(1, Ordering::SeqCst);
        SourceStructures.preview(previous, source, chapters)
    }
    fn plan(
        &self,
        previous: &[ChapterId],
        count: usize,
        assignments: &[SourceSectionAssignment],
    ) -> Result<SourceCorrespondencePlan> {
        self.plans.fetch_add(1, Ordering::SeqCst);
        SourceStructures.plan(previous, count, assignments)
    }
}

#[test]
fn app_state_injects_all_three_strategies_into_cached_editorial_sessions() {
    let root = tempfile::tempdir().unwrap();
    let book = root.path().join("novel");
    fs::create_dir(&book).unwrap();
    let source = book.join("source.md");
    fs::write(&source, "## One\nOriginal\n").unwrap();
    let project = TranslationStore::initialize_source(&source).unwrap();
    let edition = book.join("translations/english");
    fs::create_dir_all(&edition).unwrap();
    fs::write(edition.join("manuscript.md"), "").unwrap();
    TranslationStore::create_edition(
        &edition,
        &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
    )
    .unwrap();
    let detects = Arc::new(AtomicUsize::new(0));
    let reconciles = Arc::new(AtomicUsize::new(0));
    let states = Arc::new(AtomicUsize::new(0));
    let edit_plans = Arc::new(AtomicUsize::new(0));
    let previews = Arc::new(AtomicUsize::new(0));
    let structure_plans = Arc::new(AtomicUsize::new(0));
    let app = AppStateBuilder::new()
        .workspace_path(root.path().into())
        .with_translation_chapters(Arc::new(CheckedChapters {
            edition: edition.clone(),
            detects: detects.clone(),
            reconciles: reconciles.clone(),
        }))
        .with_editorial_transitions(Arc::new(CheckedTransitions {
            edition: edition.clone(),
            states: states.clone(),
            plans: edit_plans.clone(),
        }))
        .with_source_structures(Arc::new(CheckedStructures {
            previews: previews.clone(),
            plans: structure_plans.clone(),
        }))
        .with_defaults_for_remaining()
        .build();
    let sessions = app.editorial_sessions();
    assert!(Arc::ptr_eq(&sessions, &app.editorial_sessions()));
    let opened = sessions.open(&edition).unwrap();
    let id = opened.checkpoint.baseline.edition_id;
    let chapter = opened.chapters[0].id;
    let edited = sessions
        .edit(id, opened.checkpoint.revision, chapter, "Translated\n")
        .unwrap();
    let accepted = sessions
        .accept(id, edited.checkpoint.revision, chapter)
        .unwrap();
    fs::write(&source, "## Renamed\nOriginal\n").unwrap();
    let refreshed = sessions.refresh(id, accepted.checkpoint.revision).unwrap();
    let review = refreshed.review.unwrap();
    let revision = refreshed.checkpoint.revision;
    sessions
        .review_source_structure(id, revision, review.id)
        .unwrap();
    sessions
        .plan_source_structure(
            id,
            revision,
            review.id,
            &[SourceSectionAssignment {
                section_index: 0,
                previous: Some(chapter),
            }],
        )
        .unwrap();
    sessions
        .adopt_source_structure(
            id,
            revision,
            review.id,
            &[SourceSectionAssignment {
                section_index: 0,
                previous: Some(chapter),
            }],
        )
        .unwrap();
    for count in [
        &detects,
        &reconciles,
        &states,
        &edit_plans,
        &previews,
        &structure_plans,
    ] {
        assert!(
            count.load(Ordering::SeqCst) > 0,
            "An injected strategy was bypassed"
        );
    }
}
