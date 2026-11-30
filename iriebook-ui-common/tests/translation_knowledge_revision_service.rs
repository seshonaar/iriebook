//! Service-level acceptance for the knowledge-review budget boundary.
//!
//! The core regression pins the two budget formulas. This test pins the UI service's choice
//! between them: a medium-effort connection with a large declared window must plan a whole
//! chapter review instead of inheriting assessment's proportional input ceiling.

use iriebook::{
    engines::translation::context_budget::ContextBudgetEngine,
    managers::{
        editorial_drafts::EditorialDraftManager,
        editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks,
        translation_knowledge_revision::TranslationKnowledgeRevisionManager,
    },
    resource_access::{
        translation_connections::{ConnectionRecord, ConnectionSettings, TranslationConnections},
        translation_providers::ProviderKind,
        translation_store::TranslationStore,
    },
    utilities::{
        chapter_operations::ReasoningEffort, translation::EditionManifest,
        translation_chapters::ChapterId,
    },
};
use iriebook_ui_common::translation_knowledge_revision::{
    KnowledgeRevisionStartRequest, TranslationKnowledgeRevisionService,
};
use std::{fs, path::PathBuf, sync::Arc};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    library: PathBuf,
    manuscript: PathBuf,
    chapter: ChapterId,
    acceptance: String,
    locks: Arc<ChapterGenerationLocks>,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let library = root.path().to_path_buf();
        let book_folder = library.join("book");
        fs::create_dir(&book_folder).unwrap();
        let paragraph = "A sentence long enough to weigh on the review budget. ".repeat(400);
        let source = format!("{paragraph}\n\n{paragraph}\n\n{paragraph}\n");
        let source_file = book_folder.join("source.md");
        fs::write(&source_file, &source).unwrap();
        let project = TranslationStore::initialize_source(&source_file).unwrap();
        let edition = library.join("english");
        fs::create_dir(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        let editorial = Arc::new(EditorialManager::default());
        editorial.initialize(&source_file, &edition).unwrap();
        let chapter = editorial.open(&edition).unwrap().state.chapters[0].id;
        let drafts = EditorialDraftManager::new(editorial.clone());
        let checkpoint = drafts.start(&edition).unwrap();
        let checkpoint = drafts.edit(&edition, &checkpoint, chapter, &source).unwrap();
        drafts.flush(&edition, &checkpoint).unwrap();
        let state = editorial.open(&edition).unwrap().state;
        let state = editorial.accept_chapter(&edition, &state, chapter).unwrap();
        let acceptance = state.state.chapters[0]
            .acceptances
            .last()
            .unwrap()
            .acceptance_id
            .to_string();
        let manuscript = edition.join("manuscript.md");
        Self {
            _root: root,
            library,
            manuscript,
            chapter,
            acceptance,
            locks: Arc::new(ChapterGenerationLocks::new()),
        }
    }

    fn service(&self) -> Arc<TranslationKnowledgeRevisionService> {
        let connections = TranslationConnections::new(self.library.join("connections"));
        let mut settings = ConnectionSettings::default();
        let mut record = ConnectionRecord::new("Reviewer", ProviderKind::Deterministic);
        record.model = "deterministic/echo".into();
        record.context_window = Some(1_000_000);
        record.reasoning_effort = Some(ReasoningEffort::Medium);
        settings.roles.knowledge = Some(record.id);
        settings.connections.push(record);
        connections
            .save(&ConnectionSettings::default(), &settings)
            .unwrap();
        Arc::new(TranslationKnowledgeRevisionService::new(
            Arc::new(TranslationKnowledgeRevisionManager::new(
                Arc::new(EditorialManager::default()),
                Arc::new(ContextBudgetEngine),
                self.locks.clone(),
            )),
            Arc::new(connections),
        ))
    }
}

#[tokio::test]
async fn a_medium_effort_large_window_knowledge_review_is_planned_by_the_service() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let view = service
        .start(
            fixture.manuscript.to_str().unwrap(),
            KnowledgeRevisionStartRequest {
                chapter: fixture.chapter.to_string(),
                acceptance: fixture.acceptance,
                library_path: fixture.library.to_str().unwrap().into(),
                connection: None,
            },
            Arc::new(|_| {}),
            Box::new(|_| {}),
        )
        .unwrap();
    assert_eq!(view.state, "planned", "{view:?}");
    let summary = view.summary.expect("a planned review must expose its budget");
    assert_eq!(summary.context_window, 1_000_000, "{summary:?}");
    assert!(
        summary.available_input > 900_000,
        "knowledge review inherited an assessment-sized input ceiling: {summary:?}"
    );
}
