//! Acceptance: Draft with AI is a fresh request against the current translator
//! connection, while book-wide Translate remaining keeps crash-safe reuse.
//!
//! Contract docs/translation-editor-workflow.md and docs/translation-connections.md:
//! DraftChapter always resolves the translator role as it is at start, plans a fresh
//! attempt with that connection, and supersedes any live cached attempt; cached
//! completed/resumable/rejected state never satisfies it. Unknown provider outcomes
//! still block for explicit acknowledgement. Historical provider/model values stay
//! informational provenance only.

use chrono::Utc;
use iriebook::{
    engines::{
        traits::TranslationContextEngine,
        translation::{context_budget::ContextBudgetEngine, contracts::SourceStructures},
    },
    managers::{
        editorial_drafts::EditorialDraftManager,
        editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks,
        source_structure::SourceStructureManager,
        translation_generation::{GenerationOutcome, TranslationGenerationManager},
    },
    resource_access::{
        chapter_operations::OperationStore,
        editorial_store::EditorialStore,
        translation_connections::{ConnectionRecord, CredentialVault, TranslationConnections},
        translation_provider::{ProviderError, ProviderErrorKind},
        translation_providers::ProviderKind,
        translation_store::TranslationStore,
    },
    utilities::{
        chapter_operations::{BatchOutcome, OperationId, OperationStatus},
        editorial::AcceptanceState,
        editorial_drafts::ChapterEdit,
        translation::EditionManifest,
        translation_chapters::ChapterId,
    },
};
use iriebook_test_support::ScriptedProvider;
use iriebook_ui_common::{
    editorial_sessions::{EditorialIntent, EditorialSessions},
    translation_auto::{
        AutoTranslationIntent, AutoTranslationOutcomeView, AutoTranslationRequest,
        TranslationAutoService,
    },
    translation_generation::{
        GenerationStartRequest, TranslationGenerationService, production_manager,
    },
};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

const OLD_MODEL: &str = "deterministic/echo";
const NEW_MODEL: &str = "deterministic/newer";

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
    manager: Arc<TranslationGenerationManager>,
    generation: Arc<TranslationGenerationService>,
    auto: Arc<TranslationAutoService>,
}

impl Fixture {
    fn new() -> Self {
        Self::with_source("## One\nFirst chapter source.\n\n## Two\nSecond chapter source.\n")
    }

    fn with_source(source_text: &str) -> Self {
        let root = TempDir::new().unwrap();
        let source = root.path().join("book/source.md");
        std::fs::create_dir(source.parent().unwrap()).unwrap();
        std::fs::write(&source, source_text).unwrap();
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
        // Opening allocates stable chapter identities in the test edition.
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
        record.model = OLD_MODEL.into();
        updated.connections.push(record.clone());
        updated.roles.translator = Some(record.id);
        connections.save(&settings, &updated).unwrap();

        let manager = production_manager(editorial, locks);
        let generation = Arc::new(TranslationGenerationService::new(
            manager.clone(),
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
            manager,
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

    fn chapter(&self, index: usize) -> String {
        self.sessions
            .open(&self.edition)
            .unwrap()
            .saved
            .state
            .chapters[index]
            .id
            .to_string()
    }

    fn draft_request(&self, chapter: String) -> AutoTranslationRequest {
        AutoTranslationRequest {
            book_path: self.book(),
            library_path: self.library(),
            intent: AutoTranslationIntent::DraftChapter { chapter },
        }
    }

    fn book_request(&self, include_existing: bool) -> AutoTranslationRequest {
        AutoTranslationRequest {
            book_path: self.book(),
            library_path: self.library(),
            intent: AutoTranslationIntent::TranslateRemaining { include_existing },
        }
    }

    fn plan_chapter(&self, chapter: &str) -> String {
        let preview = self
            .generation
            .preview(
                &self.book(),
                GenerationStartRequest {
                    chapter: chapter.to_owned(),
                    connection: None,
                    library_path: self.library(),
                },
            )
            .unwrap();
        match preview.operation {
            Some(operation) => operation.id,
            None => panic!("the fixture chapter must plan: {preview:?}"),
        }
    }

    async fn run_chapter(&self, operation: &str) {
        let outcome = self
            .generation
            .run(&self.book(), operation, None, None)
            .await
            .unwrap();
        assert_eq!(outcome.state, "completed", "{outcome:?}");
    }

    async fn run_auto(&self, request: AutoTranslationRequest) -> AutoTranslationOutcomeView {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.auto
            .start(
                request,
                Arc::new(|_| {}),
                Box::new(move |result| {
                    let _ = sender.send(result);
                }),
            )
            .unwrap();
        receiver.await.unwrap().unwrap()
    }

    fn chapter_text(&self, index: usize) -> String {
        self.sessions.open(&self.edition).unwrap().saved.chapters[index]
            .working
            .clone()
    }

    fn save_chapter(&self, index: usize, text: &str) {
        let view = self.sessions.open(&self.edition).unwrap();
        let chapter = ChapterId::try_from(self.chapter(index).as_str()).unwrap();
        let settlement = self
            .sessions
            .settle(
                view.saved.state.edition_id,
                view.checkpoint.revision,
                Some(ChapterEdit {
                    id: chapter,
                    text: text.to_owned(),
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

    fn chapter_acceptance(&self, index: usize) -> AcceptanceState {
        self.sessions
            .open(&self.edition)
            .unwrap()
            .saved
            .state
            .chapters[index]
            .acceptance_state()
    }
}

#[tokio::test]
async fn fresh_draft_supersedes_cached_completed_attempt_with_current_model_and_applies_draft() {
    let fixture = Fixture::new();
    let chapter = fixture.chapter(0);
    let old_id = fixture.plan_chapter(&chapter);
    fixture.run_chapter(&old_id).await;

    fixture.set_translator_model(NEW_MODEL);
    let preview = fixture
        .auto
        .preview(&fixture.draft_request(chapter.clone()))
        .unwrap();
    assert!(preview.can_start, "{preview:?}");
    assert_eq!(preview.chapters.len(), 1);
    assert_eq!(preview.chapters[0].action, "plan", "{preview:?}");
    assert_eq!(
        preview.chapters[0].operation.as_deref(),
        Some(old_id.as_str())
    );
    assert_eq!(preview.model.as_deref(), Some(NEW_MODEL));
    assert_eq!(preview.provider.as_deref(), Some("deterministic"));
    assert_eq!(preview.reusable_completed, 0);
    assert_eq!(preview.needs_plan, 1);

    let outcome = fixture
        .run_auto(fixture.draft_request(chapter.clone()))
        .await;
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.applied_count, 1, "{outcome:?}");
    assert_eq!(outcome.accepted_count, 0, "{outcome:?}");

    let operations = fixture.generation.operations(&fixture.book()).unwrap();
    assert_eq!(operations.len(), 2, "{operations:?}");
    let old = operations
        .iter()
        .find(|operation| operation.id == old_id)
        .unwrap();
    assert_eq!(old.status, "superseded");
    assert_eq!(old.model, OLD_MODEL);
    assert_eq!(old.attempt, 1);

    let live: Vec<_> = operations
        .iter()
        .filter(|operation| operation.status != "superseded")
        .collect();
    assert_eq!(live.len(), 1, "{operations:?}");
    let fresh = live[0];
    assert_eq!(
        fresh.model, NEW_MODEL,
        "the fresh plan records the current connection"
    );
    assert_eq!(fresh.provider, "deterministic");
    assert_eq!(fresh.attempt, 2);
    assert_eq!(fresh.supersedes.as_deref(), Some(old_id.as_str()));

    let assembled = fixture
        .generation
        .assembled(&fixture.book(), &fresh.id)
        .unwrap();
    assert!(assembled.complete, "{assembled:?}");
    assert_eq!(
        fixture.chapter_text(0).trim(),
        assembled.text.trim(),
        "the fresh draft must be applied to the chapter"
    );
    assert_ne!(
        fixture.chapter_acceptance(0),
        AcceptanceState::Current,
        "a fresh draft is applied for review, never accepted"
    );
}

#[tokio::test]
async fn fresh_draft_does_not_resume_cached_planned_attempt_and_uses_current_model() {
    let fixture = Fixture::new();
    let chapter = fixture.chapter(0);
    let old_id = fixture.plan_chapter(&chapter);

    fixture.set_translator_model(NEW_MODEL);
    let preview = fixture
        .auto
        .preview(&fixture.draft_request(chapter.clone()))
        .unwrap();
    assert!(preview.can_start, "{preview:?}");
    assert_eq!(preview.chapters[0].action, "plan", "{preview:?}");
    assert_eq!(preview.resumable, 0);
    assert_eq!(preview.needs_plan, 1);

    let outcome = fixture.run_auto(fixture.draft_request(chapter)).await;
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.applied_count, 1, "{outcome:?}");

    let operations = fixture.generation.operations(&fixture.book()).unwrap();
    assert_eq!(operations.len(), 2, "{operations:?}");
    let old = operations
        .iter()
        .find(|operation| operation.id == old_id)
        .unwrap();
    assert_eq!(old.status, "superseded");
    assert_eq!(old.model, OLD_MODEL);
    let fresh = operations
        .iter()
        .find(|operation| operation.status != "superseded")
        .unwrap();
    assert_eq!(fresh.attempt, 2);
    assert_eq!(fresh.model, NEW_MODEL);
    assert_eq!(fresh.supersedes.as_deref(), Some(old_id.as_str()));
}

#[tokio::test]
async fn fresh_draft_supersedes_a_cached_rejected_attempt() {
    let fixture = Fixture::new();
    let chapter = fixture.chapter(0);
    let old_id = fixture.plan_chapter(&chapter);
    let operation_id = OperationId::try_from(old_id.as_str()).unwrap();
    let malformed = ScriptedProvider::new().succeed("A response with no passage frames.");
    let rejected = fixture
        .manager
        .run(&fixture.edition, operation_id, &malformed)
        .await
        .unwrap();
    let GenerationOutcome::Incomplete(rejected) = rejected else {
        panic!("malformed output must not complete: {rejected:?}");
    };
    assert!(
        rejected.batches.iter().any(|batch| matches!(
            batch.outcome,
            BatchOutcome::Failed {
                output: Some(_),
                ..
            }
        )),
        "the cached attempt must carry a rejected batch"
    );

    fixture.set_translator_model(NEW_MODEL);
    let preview = fixture
        .auto
        .preview(&fixture.draft_request(chapter.clone()))
        .unwrap();
    assert!(preview.can_start, "{preview:?}");
    assert_eq!(preview.chapters[0].action, "plan", "{preview:?}");
    assert_eq!(preview.blocked, 0);
    assert_eq!(preview.needs_plan, 1);

    let outcome = fixture.run_auto(fixture.draft_request(chapter)).await;
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.applied_count, 1, "{outcome:?}");
    let operations = fixture.generation.operations(&fixture.book()).unwrap();
    let old = operations
        .iter()
        .find(|operation| operation.id == old_id)
        .unwrap();
    assert_eq!(old.status, "superseded");
    let fresh = operations
        .iter()
        .find(|operation| operation.status != "superseded")
        .unwrap();
    assert_eq!(fresh.attempt, 2);
    assert_eq!(fresh.model, NEW_MODEL);
    assert_eq!(fresh.supersedes.as_deref(), Some(old_id.as_str()));
}

#[tokio::test]
async fn unknown_provider_outcome_blocks_fresh_draft_until_acknowledged() {
    let fixture = Fixture::new();
    let chapter = fixture.chapter(0);
    let old_id = fixture.plan_chapter(&chapter);
    let operation_id = OperationId::try_from(old_id.as_str()).unwrap();
    let store = OperationStore::new(&fixture.edition);
    let planned = store.lease().unwrap().load(operation_id).unwrap();
    // Simulate a crash after dispatch reached disk: the marker survives without a live run.
    store
        .lease()
        .unwrap()
        .dispatch(&planned, 0, "sha256:crash", Utc::now())
        .unwrap();

    fixture.set_translator_model(NEW_MODEL);
    let request = fixture.draft_request(chapter.clone());
    let preview = fixture.auto.preview(&request).unwrap();
    assert!(!preview.can_start, "{preview:?}");
    assert_eq!(preview.chapters[0].action, "blocked", "{preview:?}");
    assert_eq!(preview.block_code.as_deref(), Some("blocked"));
    let detail = preview.chapters[0].detail.as_deref().unwrap_or("");
    assert!(detail.contains("unknown provider outcome"), "{detail}");
    assert!(detail.contains("acknowledgement"), "{detail}");
    assert!(
        fixture
            .auto
            .start(request, Arc::new(|_| {}), Box::new(|_| {}))
            .is_err(),
        "an unacknowledged unknown outcome must refuse to start a fresh draft"
    );
    assert_eq!(
        fixture
            .generation
            .operations(&fixture.book())
            .unwrap()
            .len(),
        1
    );

    let acknowledged = fixture
        .generation
        .acknowledge(&fixture.book(), &old_id, &[0])
        .unwrap();
    assert!(acknowledged.unknown_batches.is_empty());
    assert_eq!(acknowledged.acknowledged_batches, vec![0]);

    let outcome = fixture.run_auto(fixture.draft_request(chapter)).await;
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.applied_count, 1, "{outcome:?}");
    let operations = fixture.generation.operations(&fixture.book()).unwrap();
    assert_eq!(operations.len(), 2, "{operations:?}");
    let old = operations
        .iter()
        .find(|operation| operation.id == old_id)
        .unwrap();
    assert_eq!(old.status, "superseded");
    let fresh = operations
        .iter()
        .find(|operation| operation.status != "superseded")
        .unwrap();
    assert_eq!(fresh.model, NEW_MODEL);
    assert_eq!(fresh.attempt, 2);
    assert_eq!(fresh.supersedes.as_deref(), Some(old_id.as_str()));
}

#[tokio::test]
async fn book_wide_run_reuses_completed_attempt_and_translates_remaining_with_current_model() {
    let fixture = Fixture::new();
    let first_chapter = fixture.chapter(0);
    let second_chapter = fixture.chapter(1);
    let old_id = fixture.plan_chapter(&first_chapter);
    fixture.run_chapter(&old_id).await;

    fixture.set_translator_model(NEW_MODEL);
    let preview = fixture.auto.preview(&fixture.book_request(false)).unwrap();
    let row = preview
        .chapters
        .iter()
        .find(|chapter| chapter.id == first_chapter)
        .unwrap();
    assert!(
        matches!(row.action.as_str(), "apply_completed" | "accept_completed"),
        "book-wide run must reuse the completed attempt: {preview:?}"
    );
    assert_eq!(preview.reusable_completed, 1);
    assert_eq!(preview.needs_plan, 1);
    assert_eq!(preview.model.as_deref(), Some(NEW_MODEL));

    let outcome = fixture.run_auto(fixture.book_request(false)).await;
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.accepted_count, 2, "{outcome:?}");

    let operations = fixture.generation.operations(&fixture.book()).unwrap();
    assert_eq!(operations.len(), 2, "{operations:?}");
    let old = operations
        .iter()
        .find(|operation| operation.id == old_id)
        .unwrap();
    assert_eq!(
        old.status, "completed",
        "book-wide reuse keeps the old attempt"
    );
    assert_eq!(
        old.model, OLD_MODEL,
        "historical provenance stays plan-time info"
    );
    let second = operations
        .iter()
        .find(|operation| operation.chapter == second_chapter)
        .unwrap();
    assert_eq!(second.model, NEW_MODEL);
    assert_eq!(second.attempt, 1);
    assert_eq!(
        operations
            .iter()
            .filter(|operation| operation.chapter == first_chapter)
            .count(),
        1,
        "book-wide reuse must not create a second attempt for the cached chapter"
    );
    assert_eq!(fixture.chapter_acceptance(0), AcceptanceState::Current);
    assert_eq!(fixture.chapter_acceptance(1), AcceptanceState::Current);
}

#[tokio::test]
async fn book_wide_run_resumes_planned_attempt_without_superseding_it() {
    let fixture = Fixture::new();
    let first_chapter = fixture.chapter(0);
    let second_chapter = fixture.chapter(1);
    let old_id = fixture.plan_chapter(&first_chapter);

    fixture.set_translator_model(NEW_MODEL);
    let preview = fixture.auto.preview(&fixture.book_request(false)).unwrap();
    let row = preview
        .chapters
        .iter()
        .find(|chapter| chapter.id == first_chapter)
        .unwrap();
    assert_eq!(row.action, "resume", "{preview:?}");
    assert_eq!(preview.resumable, 1);
    assert_eq!(preview.needs_plan, 1);

    let outcome = fixture.run_auto(fixture.book_request(false)).await;
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.accepted_count, 2, "{outcome:?}");

    let operations = fixture.generation.operations(&fixture.book()).unwrap();
    assert_eq!(operations.len(), 2, "{operations:?}");
    let resumed = operations
        .iter()
        .find(|operation| operation.id == old_id)
        .unwrap();
    assert_eq!(resumed.status, "completed");
    assert_eq!(resumed.attempt, 1, "resumed attempt is not superseded");
    assert_eq!(resumed.model, OLD_MODEL);
    let second = operations
        .iter()
        .find(|operation| operation.chapter == second_chapter)
        .unwrap();
    assert_eq!(second.model, NEW_MODEL);
    assert_eq!(second.attempt, 1);
}

#[tokio::test]
async fn book_wide_run_resumes_partial_attempt_after_model_change_without_redoing_finished_batch() {
    let paragraph = "A source paragraph with enough words to consume budget. ".repeat(100);
    let body = (0..8)
        .map(|index| format!("{paragraph} marker-{index}."))
        .collect::<Vec<_>>()
        .join("\n\n");
    let source = format!("## One\n{body}\n\n## Two\nSecond chapter source.\n");
    let fixture = Fixture::with_source(&source);
    let settings = fixture.connections.load().unwrap();
    let translator = settings.roles.translator.unwrap();
    let mut updated = settings.clone();
    updated
        .connections
        .iter_mut()
        .find(|connection| connection.id == translator)
        .unwrap()
        .context_window = Some(16_384);
    fixture.connections.save(&settings, &updated).unwrap();
    let first_chapter = fixture.chapter(0);
    let old_id = fixture.plan_chapter(&first_chapter);
    let operation_id = OperationId::try_from(old_id.as_str()).unwrap();
    let store = OperationStore::new(&fixture.edition);
    let planned = store.lease().unwrap().load(operation_id).unwrap();
    assert!(
        planned.batches.len() >= 2,
        "the fixture must plan at least two batches to leave a partial attempt"
    );
    let chapter_source = fixture
        .sessions
        .open(&fixture.edition)
        .unwrap()
        .saved
        .chapters[0]
        .source
        .clone();
    let segmented = ContextBudgetEngine.segment(&chapter_source);
    let (start, end) = planned.batches[0].scope.as_source_passages().unwrap();
    let first_batch = (start..end)
        .enumerate()
        .map(|(offset, position)| {
            let index = offset as u32 + 1;
            let body = segmented[position as usize]
                .text
                .trim_end_matches(['\r', '\n']);
            format!("<<<PASSAGE {index}>>>\n{body} old-batch\n<<<END PASSAGE {index}>>>\n")
        })
        .collect::<String>();
    let interrupting = ScriptedProvider::new()
        .with_model(OLD_MODEL)
        .succeed(first_batch)
        .then(Err(ProviderError::new(
            ProviderErrorKind::Transport,
            "simulated interruption after the first batch",
        )));
    let partial = fixture
        .manager
        .run(&fixture.edition, operation_id, &interrupting)
        .await
        .unwrap();
    let GenerationOutcome::Incomplete(partial) = partial else {
        panic!("simulated failure must leave an incomplete attempt: {partial:?}");
    };
    assert_eq!(partial.status, OperationStatus::Incomplete);
    let first_snapshot = partial
        .completed_outputs()
        .into_iter()
        .find(|(index, _)| *index == 0)
        .expect("batch 0 must be completed before the interruption")
        .1;
    let first_text = EditorialStore::read_snapshot(&fixture.edition, &first_snapshot).unwrap();

    fixture.set_translator_model(NEW_MODEL);
    let preview = fixture.auto.preview(&fixture.book_request(false)).unwrap();
    let row = preview
        .chapters
        .iter()
        .find(|chapter| chapter.id == first_chapter)
        .unwrap();
    assert_eq!(row.action, "resume", "{preview:?}");
    assert!(preview.resumable >= 1, "{preview:?}");
    assert_eq!(preview.blocked, 0, "{preview:?}");

    let outcome = fixture.run_auto(fixture.book_request(false)).await;
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.accepted_count, 2, "{outcome:?}");

    let resumed = store.lease().unwrap().load(operation_id).unwrap();
    assert_eq!(resumed.status, OperationStatus::Completed);
    assert_eq!(resumed.attempt, 1, "the resumed attempt is not superseded");
    assert_eq!(
        resumed.model.model, OLD_MODEL,
        "the plan-time model stays historical provenance"
    );
    assert_eq!(
        resumed
            .completed_outputs()
            .into_iter()
            .find(|(index, _)| *index == 0)
            .unwrap()
            .1,
        first_snapshot,
        "the already completed batch keeps its original output snapshot"
    );
    assert_eq!(
        EditorialStore::read_snapshot(&fixture.edition, &first_snapshot).unwrap(),
        first_text,
        "the already completed batch output is byte-identical after model change and resume"
    );
    let operations = fixture.generation.operations(&fixture.book()).unwrap();
    let first_operations: Vec<_> = operations
        .iter()
        .filter(|operation| operation.chapter == first_chapter)
        .collect();
    assert_eq!(first_operations.len(), 1);
    assert_eq!(first_operations[0].id, old_id);
    assert_eq!(fixture.chapter_acceptance(0), AcceptanceState::Current);
}

#[tokio::test]
async fn missing_translator_role_refuses_fresh_draft_despite_cached_completed_text() {
    let fixture = Fixture::new();
    let chapter = fixture.chapter(0);
    let old_id = fixture.plan_chapter(&chapter);
    fixture.run_chapter(&old_id).await;
    let completed_text = fixture
        .generation
        .assembled(&fixture.book(), &old_id)
        .unwrap()
        .text;
    fixture.save_chapter(0, &completed_text);
    assert_eq!(fixture.chapter_text(0), completed_text);

    fixture.clear_translator_role();
    let request = fixture.draft_request(chapter.clone());
    let preview = fixture.auto.preview(&request).unwrap();
    assert!(!preview.can_start, "{preview:?}");
    assert_eq!(preview.block_code.as_deref(), Some("connection"));
    assert_eq!(preview.chapters[0].action, "plan");
    assert!(
        fixture
            .auto
            .start(request, Arc::new(|_| {}), Box::new(|_| {}))
            .is_err(),
        "a missing translator role must not fall back to cached text"
    );
    let operations = fixture.generation.operations(&fixture.book()).unwrap();
    assert_eq!(operations.len(), 1);
    assert_eq!(operations[0].id, old_id);
    assert_eq!(operations[0].status, "completed");
    assert_eq!(fixture.chapter_text(0), completed_text);
}
