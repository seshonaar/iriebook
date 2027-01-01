//! Book-wide auto translation must count chapters truthfully, preserve existing work by
//! default, and complete through the same editorial save/accept path as a person.

use iriebook::{
    engines::translation::contracts::SourceStructures,
    managers::{
        editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks, source_structure::SourceStructureManager,
    },
    resource_access::{
        editorial_store::EditorialStore,
        translation_connections::{ConnectionRecord, CredentialVault, TranslationConnections},
        translation_providers::ProviderKind,
        translation_store::TranslationStore,
    },
    utilities::{editorial_drafts::ChapterEdit, translation::EditionManifest},
};
use iriebook_ui_common::{
    editorial_sessions::{EditorialIntent, EditorialSessions},
    translation_auto::{AutoTranslationIntent, AutoTranslationRequest, TranslationAutoService},
    translation_generation::{
        GenerationStartRequest, TranslationGenerationService, production_manager,
    },
};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

#[derive(Default)]
struct MemoryVault(Mutex<std::collections::HashMap<String, String>>);

impl CredentialVault for MemoryVault {
    fn store(&self, account: &str, secret: &str) -> Result<(), String> {
        self.0.lock().unwrap().insert(account.into(), secret.into());
        Ok(())
    }

    fn retrieve(&self, account: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(account).cloned())
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        self.0.lock().unwrap().remove(account);
        Ok(())
    }
}

struct Fixture {
    _root: TempDir,
    library: std::path::PathBuf,
    manuscript: std::path::PathBuf,
    edition: std::path::PathBuf,
    connections: Arc<TranslationConnections>,
    sessions: Arc<EditorialSessions>,
    generation: Arc<TranslationGenerationService>,
    auto: Arc<TranslationAutoService>,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let source = root.path().join("book/source.md");
        std::fs::create_dir(source.parent().unwrap()).unwrap();
        std::fs::write(
            &source,
            "## One\nFirst chapter source.\n\n## Two\nSecond chapter source.\n",
        )
        .unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = root.path().join("english");
        std::fs::create_dir(&edition).unwrap();
        std::fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();

        let editorial = Arc::new(EditorialManager::default());
        let drafts = Arc::new(EditorialDraftManager::new(editorial.clone()));
        let structures = Arc::new(SourceStructureManager::new(
            drafts.clone(),
            Arc::new(SourceStructures),
        ));
        let locks = Arc::new(ChapterGenerationLocks::new());
        let sessions = Arc::new(EditorialSessions::with_managers(
            root.path().to_path_buf(),
            editorial.clone(),
            drafts,
            structures,
            locks.clone(),
        ));
        // Opening is what allocates stable chapter identities in the test edition.
        sessions.open(&edition).unwrap();

        let connections_root = root.path().join("machine");
        std::fs::create_dir(&connections_root).unwrap();
        let connections = Arc::new(TranslationConnections::with_vault(
            connections_root,
            Arc::new(MemoryVault::default()),
        ));
        let settings = connections.load().unwrap();
        let mut updated = settings.clone();
        let mut record = ConnectionRecord::new("Offline", ProviderKind::Deterministic);
        record.model = "deterministic/echo".into();
        updated.connections.push(record.clone());
        updated.roles.translator = Some(record.id);
        connections.save(&settings, &updated).unwrap();

        let generation = Arc::new(TranslationGenerationService::new(
            production_manager(editorial, locks),
            connections.clone(),
        ));
        let auto = Arc::new(TranslationAutoService::new(
            generation.clone(),
            sessions.clone(),
        ));

        Self {
            _root: root,
            library: source.parent().unwrap().parent().unwrap().to_path_buf(),
            manuscript: edition.join("manuscript.md"),
            edition,
            connections,
            sessions,
            generation,
            auto,
        }
    }

    fn set_translator_model(&self, model: &str) {
        let settings = self.connections.load().unwrap();
        let id = settings.roles.translator.unwrap();
        let mut updated = settings.clone();
        updated
            .connections
            .iter_mut()
            .find(|connection| connection.id == id)
            .unwrap()
            .model = model.into();
        self.connections.save(&settings, &updated).unwrap();
    }

    fn clear_translator_role(&self) {
        let settings = self.connections.load().unwrap();
        let mut updated = settings.clone();
        updated.roles.translator = None;
        self.connections.save(&settings, &updated).unwrap();
    }

    fn book(&self) -> String {
        self.manuscript.to_string_lossy().into_owned()
    }

    fn library(&self) -> String {
        self.library.to_string_lossy().into_owned()
    }

    fn chapter(&self, index: usize) -> iriebook::utilities::translation_chapters::ChapterId {
        self.sessions
            .open(&self.edition)
            .unwrap()
            .saved
            .state
            .chapters[index]
            .id
    }

    fn save_chapter(&self, index: usize, text: &str) {
        let view = self.sessions.open(&self.edition).unwrap();
        let settlement = self
            .sessions
            .settle(
                view.saved.state.edition_id,
                view.checkpoint.revision,
                Some(ChapterEdit {
                    id: self.chapter(index),
                    text: text.into(),
                }),
                EditorialIntent::Save,
            )
            .unwrap();
        assert!(
            settlement.operation_error.is_none(),
            "{:?}",
            settlement.operation_error
        );
    }

    fn accept_chapter(&self, index: usize, text: &str) {
        self.save_chapter(index, text);
        let view = self.sessions.open(&self.edition).unwrap();
        let settlement = self
            .sessions
            .settle(
                view.saved.state.edition_id,
                view.checkpoint.revision,
                None,
                EditorialIntent::Accept(self.chapter(index)),
            )
            .unwrap();
        assert!(
            settlement.operation_error.is_none(),
            "{:?}",
            settlement.operation_error
        );
    }

    fn book_request(&self, include_existing: bool) -> AutoTranslationRequest {
        AutoTranslationRequest {
            book_path: self.book(),
            library_path: self.library(),
            intent: AutoTranslationIntent::TranslateRemaining { include_existing },
        }
    }

    fn draft_request(&self, chapter: String) -> AutoTranslationRequest {
        AutoTranslationRequest {
            book_path: self.book(),
            library_path: self.library(),
            intent: AutoTranslationIntent::DraftChapter { chapter },
        }
    }
}

#[test]
fn preview_reads_while_another_writer_holds_the_edition_lease() {
    let fixture = Fixture::new();
    let _held = EditorialStore::lease(&fixture.edition).unwrap();
    let preview = fixture.auto.preview(&fixture.book_request(false)).unwrap();
    assert_eq!(preview.total_chapters, 2);
    assert!(preview.can_start);
}

#[test]
fn preview_plans_empty_unaccepted_chapters() {
    let fixture = Fixture::new();
    let preview = fixture.auto.preview(&fixture.book_request(false)).unwrap();
    assert!(preview.can_start, "{preview:?}");
    assert_eq!(preview.total_chapters, 2);
    assert_eq!(preview.candidates, 2);
    assert_eq!(preview.needs_plan, 2);
    assert_eq!(preview.accepted_current, 0);
    assert_eq!(preview.blocked, 0);
    assert_eq!(preview.provider.as_deref(), Some("deterministic"));
}

#[test]
fn accepted_chapters_are_not_candidates() {
    let fixture = Fixture::new();
    fixture.accept_chapter(0, "## One\nAccepted first chapter.\n");
    let preview = fixture.auto.preview(&fixture.book_request(false)).unwrap();
    assert_eq!(preview.accepted_current, 1);
    assert_eq!(preview.candidates, 1);
    assert_eq!(preview.needs_plan, 1);
}

#[test]
fn existing_text_is_preserved_until_the_operator_opts_in() {
    let fixture = Fixture::new();
    fixture.accept_chapter(0, "## One\nAccepted first chapter.\n");
    fixture.save_chapter(1, "## Two\nA human draft that must survive.\n");

    let safe = fixture.auto.preview(&fixture.book_request(false)).unwrap();
    assert_eq!(safe.skipped_existing, 1);
    assert_eq!(safe.candidates, 0);
    assert!(!safe.can_start);
    assert_eq!(safe.block_code.as_deref(), Some("nothing"));

    let overwrite = fixture.auto.preview(&fixture.book_request(true)).unwrap();
    assert_eq!(overwrite.skipped_existing, 0);
    assert_eq!(overwrite.candidates, 1);
    assert_eq!(overwrite.needs_plan, 1);
    assert!(overwrite.can_start);
}

#[test]
fn unsaved_editor_input_blocks_the_run() {
    let fixture = Fixture::new();
    let view = fixture.sessions.open(&fixture.edition).unwrap();
    fixture
        .sessions
        .edit(
            view.saved.state.edition_id,
            view.checkpoint.revision,
            fixture.chapter(0),
            "## One\nUnsaved.\n",
        )
        .unwrap();

    let preview = fixture.auto.preview(&fixture.book_request(false)).unwrap();
    assert!(preview.dirty);
    assert!(!preview.can_start);
    assert_eq!(preview.block_code.as_deref(), Some("dirty"));
}

#[tokio::test]
async fn a_book_wide_run_plans_translates_applies_and_accepts() {
    let fixture = Fixture::new();
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let run_id = fixture
        .auto
        .start(
            fixture.book_request(false),
            Arc::new(|_| {}),
            Box::new(move |result| {
                let _ = sender.send(result);
            }),
        )
        .unwrap();
    assert!(!run_id.is_empty());
    let outcome = receiver.await.unwrap().unwrap();
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.accepted_count, 2, "{outcome:?}");
    assert!(outcome.failed.is_none(), "{outcome:?}");

    let view = fixture.sessions.open(&fixture.edition).unwrap();
    assert!(
        view.saved
            .state
            .chapters
            .iter()
            .all(|chapter| chapter.acceptance_state()
                == iriebook::utilities::editorial::AcceptanceState::Current),
        "both chapters must be current after the run"
    );
    let preview = fixture.auto.preview(&fixture.book_request(false)).unwrap();
    assert_eq!(preview.accepted_current, 2);
    assert_eq!(preview.candidates, 0);
}

#[tokio::test]
async fn a_chapter_draft_applies_only_the_requested_chapter_without_accepting() {
    let fixture = Fixture::new();
    let chapter = fixture.chapter(0).to_string();
    let preview = fixture
        .auto
        .preview(&fixture.draft_request(chapter.clone()))
        .unwrap();
    assert_eq!(preview.total_chapters, 1, "{preview:?}");
    assert_eq!(preview.candidates, 1);
    assert!(preview.can_start);
    assert_eq!(preview.chapters[0].id, chapter);

    let (sender, receiver) = tokio::sync::oneshot::channel();
    fixture
        .auto
        .start(
            fixture.draft_request(chapter.clone()),
            Arc::new(|_| {}),
            Box::new(move |result| {
                let _ = sender.send(result);
            }),
        )
        .unwrap();
    let outcome = receiver.await.unwrap().unwrap();
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.applied_count, 1, "{outcome:?}");
    assert_eq!(outcome.accepted_count, 0, "{outcome:?}");

    let view = fixture.sessions.open(&fixture.edition).unwrap();
    let acceptance = |index: usize| {
        view.saved
            .state
            .chapters
            .iter()
            .find(|record| record.id == fixture.chapter(index))
            .unwrap()
            .acceptance_state()
    };
    assert_ne!(
        acceptance(0),
        iriebook::utilities::editorial::AcceptanceState::Current
    );
    assert_ne!(
        acceptance(1),
        iriebook::utilities::editorial::AcceptanceState::Current
    );
}

#[tokio::test]
async fn a_scoped_draft_replaces_an_accepted_chapter_without_carrying_acceptance() {
    let fixture = Fixture::new();
    fixture.accept_chapter(0, "## One\nReviewed wording.\n");
    let chapter = fixture.chapter(0).to_string();
    let (sender, receiver) = tokio::sync::oneshot::channel();
    fixture
        .auto
        .start(
            fixture.draft_request(chapter),
            Arc::new(|_| {}),
            Box::new(move |result| {
                let _ = sender.send(result);
            }),
        )
        .unwrap();
    let outcome = receiver.await.unwrap().unwrap();
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.applied_count, 1, "{outcome:?}");
    assert_eq!(outcome.accepted_count, 0, "{outcome:?}");

    let view = fixture.sessions.open(&fixture.edition).unwrap();
    let record = view
        .saved
        .state
        .chapters
        .iter()
        .find(|record| record.id == fixture.chapter(0))
        .unwrap();
    assert_ne!(
        record.acceptance_state(),
        iriebook::utilities::editorial::AcceptanceState::Current,
        "a redrafted chapter must be reviewed again"
    );
}

#[tokio::test]
async fn a_chapter_draft_ignores_a_completed_attempt_and_uses_the_current_translator() {
    let fixture = Fixture::new();
    let chapter = fixture.chapter(0).to_string();
    let planned = fixture
        .generation
        .preview(
            &fixture.book(),
            GenerationStartRequest {
                chapter: chapter.clone(),
                connection: None,
                library_path: fixture.library(),
            },
        )
        .unwrap();
    let old_id = planned.operation.unwrap().id;
    let first = fixture
        .generation
        .run(&fixture.book(), &old_id, None, None)
        .await
        .unwrap();
    assert_eq!(first.state, "completed", "{first:?}");

    fixture.set_translator_model("deterministic/second");
    let request = fixture.draft_request(chapter);
    let preview = fixture.auto.preview(&request).unwrap();
    assert_eq!(preview.chapters[0].action, "plan", "{preview:?}");
    assert_eq!(preview.needs_plan, 1);
    assert_eq!(preview.reusable_completed, 0);
    assert_eq!(preview.model.as_deref(), Some("deterministic/second"));

    let (sender, receiver) = tokio::sync::oneshot::channel();
    fixture
        .auto
        .start(
            request,
            Arc::new(|_| {}),
            Box::new(move |result| {
                let _ = sender.send(result);
            }),
        )
        .unwrap();
    let outcome = receiver.await.unwrap().unwrap();
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.applied_count, 1, "{outcome:?}");

    let operations = fixture.generation.operations(&fixture.book()).unwrap();
    assert_eq!(operations.len(), 2);
    let live: Vec<_> = operations
        .iter()
        .filter(|operation| operation.status != "superseded")
        .collect();
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].model, "deterministic/second");
    assert_eq!(live[0].attempt, 2);
    assert_eq!(live[0].supersedes.as_deref(), Some(old_id.as_str()));
    let old = operations
        .iter()
        .find(|operation| operation.id == old_id)
        .unwrap();
    assert_eq!(old.status, "superseded");
}

#[tokio::test]
async fn a_chapter_draft_does_not_resume_a_cached_resumable_attempt() {
    let fixture = Fixture::new();
    let chapter = fixture.chapter(0).to_string();
    let planned = fixture
        .generation
        .preview(
            &fixture.book(),
            GenerationStartRequest {
                chapter: chapter.clone(),
                connection: None,
                library_path: fixture.library(),
            },
        )
        .unwrap();
    let old_id = planned.operation.unwrap().id;

    fixture.set_translator_model("deterministic/second");
    let request = fixture.draft_request(chapter);
    let preview = fixture.auto.preview(&request).unwrap();
    assert_eq!(preview.chapters[0].action, "plan", "{preview:?}");
    assert_eq!(preview.needs_plan, 1);
    assert_eq!(preview.resumable, 0);

    let (sender, receiver) = tokio::sync::oneshot::channel();
    fixture
        .auto
        .start(
            request,
            Arc::new(|_| {}),
            Box::new(move |result| {
                let _ = sender.send(result);
            }),
        )
        .unwrap();
    let outcome = receiver.await.unwrap().unwrap();
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.applied_count, 1, "{outcome:?}");

    let operations = fixture.generation.operations(&fixture.book()).unwrap();
    assert_eq!(operations.len(), 2);
    let live: Vec<_> = operations
        .iter()
        .filter(|operation| operation.status != "superseded")
        .collect();
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].model, "deterministic/second");
    assert_eq!(live[0].attempt, 2);
    assert_eq!(live[0].supersedes.as_deref(), Some(old_id.as_str()));
}

#[tokio::test]
async fn a_chapter_draft_without_a_translator_role_refuses_instead_of_reusing_cached_text() {
    let fixture = Fixture::new();
    let chapter = fixture.chapter(0).to_string();
    let planned = fixture
        .generation
        .preview(
            &fixture.book(),
            GenerationStartRequest {
                chapter: chapter.clone(),
                connection: None,
                library_path: fixture.library(),
            },
        )
        .unwrap();
    let operation = planned.operation.unwrap().id;
    fixture
        .generation
        .run(&fixture.book(), &operation, None, None)
        .await
        .unwrap();

    fixture.clear_translator_role();
    let request = fixture.draft_request(chapter);
    let preview = fixture.auto.preview(&request).unwrap();
    assert_eq!(preview.block_code.as_deref(), Some("connection"));
    assert!(!preview.can_start);
    assert_eq!(preview.chapters[0].action, "plan");
    assert!(
        fixture
            .auto
            .start(request, Arc::new(|_| {}), Box::new(|_| {}),)
            .is_err()
    );
}

#[tokio::test]
async fn a_completed_attempt_is_reused_before_planning_again() {
    let fixture = Fixture::new();
    let chapter = fixture.chapter(0).to_string();
    let planned = fixture
        .generation
        .preview(
            &fixture.book(),
            GenerationStartRequest {
                chapter,
                connection: None,
                library_path: fixture.library(),
            },
        )
        .unwrap();
    let operation = planned.operation.unwrap().id;
    let outcome = fixture
        .generation
        .run(&fixture.book(), &operation, None, None)
        .await
        .unwrap();
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(
        fixture
            .generation
            .operations(&fixture.book())
            .unwrap()
            .len(),
        1
    );

    let preview = fixture.auto.preview(&fixture.book_request(false)).unwrap();
    assert_eq!(preview.reusable_completed, 1);
    assert_eq!(preview.needs_plan, 1);
    assert_eq!(preview.candidates, 2);

    let (sender, receiver) = tokio::sync::oneshot::channel();
    fixture
        .auto
        .start(
            fixture.book_request(false),
            Arc::new(|_| {}),
            Box::new(move |result| {
                let _ = sender.send(result);
            }),
        )
        .unwrap();
    let outcome = receiver.await.unwrap().unwrap();
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.accepted_count, 2, "{outcome:?}");
    assert_eq!(
        fixture
            .generation
            .operations(&fixture.book())
            .unwrap()
            .len(),
        2,
        "the completed attempt must be applied, not planned a second time"
    );
}
