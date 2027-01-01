//! The generation service resolves connections at the moment of action, reads status back
//! from disk, and never lets a synthetic acknowledgement pass for a translation.

use iriebook::engines::translation::context_budget::passages;
use iriebook::managers::{
    editorial_manager::EditorialManager, generation_locks::ChapterGenerationLocks,
};
use iriebook::resource_access::chapter_operations::OperationStore;
use iriebook::resource_access::editorial_store::EditorialStore;
use iriebook::resource_access::translation_connections::{
    ConnectionRecord, CredentialVault, TranslationConnections,
};
use iriebook::resource_access::translation_providers::ProviderKind;
use iriebook::resource_access::translation_store::TranslationStore;
use iriebook::utilities::translation::EditionManifest;
use iriebook_ui_common::translation_connections as editor;
use iriebook_ui_common::translation_generation::{
    GenerationStartRequest, TranslationGenerationService, production_manager,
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
    /// The library the edition and its source live in.
    library: std::path::PathBuf,
    /// The manuscript file, as the presentation layer knows it.
    manuscript: std::path::PathBuf,
    edition: std::path::PathBuf,
    editorial: Arc<EditorialManager>,
    locks: Arc<ChapterGenerationLocks>,
    connections: Arc<TranslationConnections>,
}

impl Fixture {
    fn new() -> Self {
        let paragraph = "Paragraph text long enough to occupy a measurable budget. ".repeat(2);
        Self::with_source(&format!(
            "## One\n{paragraph}\n\n{paragraph}\n\n## Two\nSource two.\n"
        ))
    }

    fn with_source(text: &str) -> Self {
        let root = TempDir::new().unwrap();
        // Both books live at scanning depth: the source in its own folder, the edition in a
        // sibling folder, so lineage is discovered the way it is in a real library.
        let source = root.path().join("book/source.md");
        std::fs::create_dir(source.parent().unwrap()).unwrap();
        std::fs::write(&source, text).unwrap();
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
        editorial.initialize(&source, &edition).unwrap();
        // Machine-local, deliberately outside the edition folder.
        let connections_root = root.path().join("machine");
        std::fs::create_dir(&connections_root).unwrap();
        Self {
            library: root.path().to_path_buf(),
            _root: root,
            manuscript: edition.join("manuscript.md"),
            edition,
            editorial,
            locks: Arc::new(ChapterGenerationLocks::new()),
            connections: Arc::new(TranslationConnections::with_vault(
                connections_root,
                Arc::new(MemoryVault::default()),
            )),
        }
    }

    fn service(&self) -> TranslationGenerationService {
        TranslationGenerationService::new(
            production_manager(self.editorial.clone(), self.locks.clone()),
            self.connections.clone(),
        )
    }

    fn book(&self) -> String {
        self.manuscript.to_string_lossy().into_owned()
    }

    fn chapter(&self) -> String {
        self.editorial.open(&self.edition).unwrap().state.chapters[0]
            .id
            .to_string()
    }

    fn add_connection(&self, model: &str) -> String {
        let settings = self.connections.load().unwrap();
        let mut updated = settings.clone();
        let mut record = ConnectionRecord::new("Offline", ProviderKind::Deterministic);
        record.model = model.into();
        updated.connections.push(record.clone());
        updated.roles.translator = Some(record.id);
        self.connections.save(&settings, &updated).unwrap();
        record.id.to_string()
    }

    fn request(&self, connection: Option<String>) -> GenerationStartRequest {
        GenerationStartRequest {
            chapter: self.chapter(),
            connection,
            library_path: self.library.to_string_lossy().into_owned(),
        }
    }
}

#[test]
fn a_plan_without_discoverable_lineage_is_refused_before_it_persists() {
    let fixture = Fixture::new();
    let service = fixture.service();
    fixture.add_connection("deterministic/echo");
    let elsewhere = TempDir::new().unwrap();
    let mut request = fixture.request(None);
    request.library_path = elsewhere.path().to_string_lossy().into_owned();

    let error = service.preview(&fixture.book(), request).unwrap_err();
    assert!(format!("{error:#}").contains("active library"));
    assert!(
        OperationStore::new(&fixture.edition)
            .list()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_connection_edited_a_moment_ago_is_what_the_plan_uses() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let id = fixture.add_connection("deterministic/echo");

    let first = service
        .preview(&fixture.book(), fixture.request(None))
        .unwrap();
    let planned = first.operation.expect("a plan must be persisted");
    assert_eq!(planned.model, "deterministic/echo");
    assert_eq!(planned.provider, "deterministic");

    // Edit the connection through the editor, exactly as the settings surface would.
    let settings = editor::load(&fixture.connections).unwrap();
    let mut draft = iriebook_ui_common::translation_connections::ConnectionDraft {
        id: Some(id),
        name: "Offline".into(),
        kind: "deterministic".into(),
        base_url: String::new(),
        model: "deterministic/second".into(),
        capabilities: settings.connections[0].capabilities.clone(),
        context_window: None,
        reasoning_effort: None,
        api_key: None,
    };
    draft.model = "deterministic/second".into();
    editor::upsert(&fixture.connections, draft, &settings.revision).unwrap();

    let second = service
        .preview(&fixture.book(), fixture.request(None))
        .unwrap();
    assert_eq!(
        second.operation.unwrap().model,
        "deterministic/second",
        "the service must read the connection as it is now, not as it was"
    );
}

#[test]
fn a_missing_translator_role_is_refused_rather_than_defaulted() {
    let fixture = Fixture::new();
    let service = fixture.service();
    fixture.add_connection("deterministic/echo");
    let settings = fixture.connections.load().unwrap();
    let mut cleared = settings.clone();
    cleared.roles.translator = None;
    fixture.connections.save(&settings, &cleared).unwrap();

    let error = service
        .preview(&fixture.book(), fixture.request(None))
        .unwrap_err();
    assert!(
        error.to_string().contains("Choose a translator connection"),
        "{error}"
    );
}

#[test]
fn an_explicit_connection_that_vanished_is_not_silently_replaced() {
    let fixture = Fixture::new();
    let service = fixture.service();
    fixture.add_connection("deterministic/echo");
    let error = service
        .preview(
            &fixture.book(),
            fixture.request(Some("4ff7ba4e-0000-4000-8000-000000000000".into())),
        )
        .unwrap_err();
    assert!(error.to_string().contains("does not exist"), "{error}");
}

#[test]
fn a_preview_persists_a_plan_and_reports_its_shape() {
    let fixture = Fixture::new();
    let service = fixture.service();
    fixture.add_connection("deterministic/echo");
    let view = service
        .preview(&fixture.book(), fixture.request(None))
        .unwrap();
    let summary = view.summary.expect("a planned preview has a summary");
    let operation = view.operation.expect("a planned preview has an operation");
    assert!(summary.passage_count >= 2);
    assert_eq!(summary.batch_count, operation.total_batches);
    assert_eq!(operation.status, "planned");
    assert_eq!(operation.completed_batches, 0);
    assert!(view.refusal.is_none());
}

#[tokio::test]
async fn a_deterministic_run_completes_and_reports_state_from_disk() {
    let fixture = Fixture::new();
    let service = fixture.service();
    fixture.add_connection("deterministic/echo");
    let view = service
        .preview(&fixture.book(), fixture.request(None))
        .unwrap();
    let operation = view.operation.unwrap();

    let seen = Mutex::new(Vec::new());
    let outcome = service
        .run(
            &fixture.book(),
            &operation.id,
            None,
            Some(&|view| seen.lock().unwrap().push(view.completed_batches)),
        )
        .await
        .unwrap();

    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(
        outcome.operation.completed_batches,
        outcome.operation.total_batches
    );
    assert!(
        outcome.acknowledgement_required.is_empty(),
        "a completed run cannot demand acknowledgement"
    );
    assert!(
        !seen.lock().unwrap().is_empty(),
        "the UI is told what the record says while the run is in flight"
    );
    // The status shown afterwards is the status on disk, not a memory of the future.
    let reread = service.operation(&fixture.book(), &operation.id).unwrap();
    assert_eq!(reread.status, "completed");
    assert_eq!(reread.completed_batches, reread.total_batches);
}

#[test]
fn completed_batch_snapshots_assemble_into_editable_chapter_markdown() {
    let fixture =
        Fixture::with_source("## One\nFirst paragraph.\nSecond paragraph.\n\nNew scene.\n");
    let service = fixture.service();
    fixture.add_connection("deterministic/echo");
    let view = service
        .preview(&fixture.book(), fixture.request(None))
        .unwrap();
    let operation = view.operation.expect("a plan must be persisted");
    let id = iriebook::utilities::chapter_operations::OperationId::try_from(operation.id.as_str())
        .unwrap();
    let store = OperationStore::new(&fixture.edition);
    let mut record = store.lease().unwrap().load(id).unwrap();
    let source = EditorialStore::read_snapshot(
        &fixture.edition,
        &record.translation().unwrap().inputs.chapter_source,
    )
    .unwrap();
    let segmented = passages(&source);
    for batch in record.batches.clone() {
        record = store
            .lease()
            .unwrap()
            .dispatch(&record, batch.index, "sha256:test", chrono::Utc::now())
            .unwrap();
        let (start, end) = batch.scope.as_source_passages().unwrap();
        let response = segmented[start as usize..end as usize]
            .iter()
            .enumerate()
            .map(|(index, passage)| {
                let number = index + 1;
                let translated = passage.text.trim_end().replace("paragraph", "paragraf");
                let spaced = translated.replace('\n', "\n\n");
                format!("<<<PASSAGE {number}>>>\n{spaced}\n<<<END PASSAGE {number}>>>\n")
            })
            .collect::<String>();
        record = store
            .lease()
            .unwrap()
            .record_output(&record, batch.index, &response, None, chrono::Utc::now())
            .unwrap();
    }
    let mut settled = record.clone();
    settled.settle(chrono::Utc::now()).unwrap();
    store.lease().unwrap().save(&record, &settled).unwrap();

    let assembled = service.assembled(&fixture.book(), &operation.id).unwrap();
    assert!(assembled.complete, "{assembled:?}");
    assert_eq!(assembled.chapter, operation.chapter);
    assert!(assembled.missing_batches.is_empty());
    assert!(!assembled.text.contains("PASSAGE"));
    assert_eq!(assembled.text, source.replace("paragraph", "paragraf"));
}

#[tokio::test]
async fn an_unknown_outcome_must_be_acknowledged_before_any_resend() {
    let fixture = Fixture::new();
    let service = fixture.service();
    fixture.add_connection("deterministic/echo");
    let operation = service
        .preview(&fixture.book(), fixture.request(None))
        .unwrap()
        .operation
        .unwrap();

    // Simulate a crash after dispatch: the marker survives, the process does not.
    let store = OperationStore::new(&fixture.edition);
    let planned = store
        .lease()
        .unwrap()
        .load(
            iriebook::utilities::chapter_operations::OperationId::try_from(operation.id.as_str())
                .unwrap(),
        )
        .unwrap();
    store
        .lease()
        .unwrap()
        .dispatch(&planned, 0, "sha256:crash", chrono::Utc::now())
        .unwrap();

    let blocked = service
        .run(&fixture.book(), &operation.id, None, None)
        .await
        .unwrap();
    assert_eq!(blocked.state, "needs_acknowledgement");
    assert_eq!(blocked.acknowledgement_required, vec![0]);

    let acknowledged = service
        .acknowledge(&fixture.book(), &operation.id, &[0])
        .unwrap();
    assert!(acknowledged.unknown_batches.is_empty());

    let resumed = service
        .run(&fixture.book(), &operation.id, None, None)
        .await
        .unwrap();
    assert_eq!(resumed.state, "completed");
}

#[test]
fn cancelling_a_planned_operation_settles_it_truthfully() {
    let fixture = Fixture::new();
    let service = fixture.service();
    fixture.add_connection("deterministic/echo");
    let operation = service
        .preview(&fixture.book(), fixture.request(None))
        .unwrap()
        .operation
        .unwrap();
    let cancelled = service.cancel(&fixture.book(), &operation.id).unwrap();
    assert_eq!(cancelled.status, "incomplete");
    assert_eq!(cancelled.completed_batches, 0);
    assert!(
        !cancelled.resumable_batches.is_empty(),
        "an cancelled plan must still be resumable"
    );
}

#[test]
fn acknowledging_nothing_is_refused() {
    let fixture = Fixture::new();
    let service = fixture.service();
    fixture.add_connection("deterministic/echo");
    let operation = service
        .preview(&fixture.book(), fixture.request(None))
        .unwrap()
        .operation
        .unwrap();
    assert!(
        service
            .acknowledge(&fixture.book(), &operation.id, &[])
            .is_err()
    );
}

#[test]
fn the_declared_window_is_what_the_plan_budgets_and_an_empty_one_falls_back() {
    let fixture = Fixture::new();
    let service = fixture.service();
    fixture.add_connection("deterministic/echo");

    let borrowed = service
        .preview(&fixture.book(), fixture.request(None))
        .unwrap()
        .summary
        .unwrap();
    // The fallback is a ceiling on the declared window, not the batch size: the planner only
    // claims what its output reservation can answer.
    assert!(
        borrowed.context_window
            <= iriebook::engines::translation::context_budget::ContextBudget::FALLBACK_CONTEXT_WINDOW
    );
    assert!(borrowed.available_input > 0);

    // Declare a window on the record, exactly as the editor would.
    let settings = fixture.connections.load().unwrap();
    let mut updated = settings.clone();
    updated.connections[0].context_window = Some(32_000);
    fixture.connections.save(&settings, &updated).unwrap();

    let declared = service
        .preview(&fixture.book(), fixture.request(None))
        .unwrap()
        .summary
        .unwrap();
    assert!(
        declared.context_window <= 32_000,
        "a declared window must never be exceeded by the plan"
    );
    assert!(declared.available_input > 0);
    assert!(
        declared.available_input > 0,
        "a declared window must still leave room for input"
    );
}

/// The host boundary this pins: a sync command calling `start` has no reactor, and a panic
/// there cannot unwind, so the process aborts. It must be an error instead.
#[test]
fn starting_outside_a_runtime_is_an_error_rather_than_an_abort() {
    let fixture = Fixture::new();
    fixture.add_connection("deterministic/echo");
    let service = Arc::new(fixture.service());

    let error = service
        .start(
            fixture.book(),
            "operation-1".into(),
            None,
            Arc::new(|_| {}),
            Box::new(|_| {}),
        )
        .unwrap_err();
    assert!(error.to_string().contains("async host context"), "{error}");
}

#[test]
fn medium_reasoning_with_a_large_window_surfaces_the_allowance_and_plans_the_large_paragraph() {
    let paragraph = "x".repeat(42_822);
    let fixture = Fixture::with_source(&format!("## One\n{paragraph}\n"));
    let service = fixture.service();
    fixture.add_connection("deterministic/echo");
    let settings = fixture.connections.load().unwrap();
    let mut updated = settings.clone();
    updated.connections[0].context_window = Some(1_000_000);
    updated.connections[0].reasoning_effort =
        Some(iriebook::utilities::chapter_operations::ReasoningEffort::Medium);
    fixture.connections.save(&settings, &updated).unwrap();

    let preview = service
        .preview(&fixture.book(), fixture.request(None))
        .unwrap();
    assert!(
        preview.refusal.is_none(),
        "the large paragraph must plan: {:?}",
        preview.refusal
    );
    let summary = preview.summary.expect("a plan must carry its summary");
    assert_eq!(summary.context_window, 1_000_000);
    assert_eq!(summary.reserved_output_per_batch, 54_067);
    assert_eq!(summary.reserved_reasoning_per_batch, 21_299);
    assert_eq!(summary.available_input, 1_000_000 - 54_067 - 8_192 - 512);
    assert_eq!(summary.passage_count, 1);
    assert_eq!(summary.batch_count, 1);
    let operation = preview.operation.expect("a plan must be persisted");

    let stored = OperationStore::new(&fixture.edition)
        .lease()
        .unwrap()
        .list()
        .unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].id.to_string(), operation.id);
    assert_eq!(stored[0].budget.reserved_output, 54_067);
    assert_eq!(stored[0].budget.reserved_reasoning, 21_299);
    assert_eq!(
        stored[0].budget.reasoning_effort,
        iriebook::utilities::chapter_operations::ReasoningEffort::Medium
    );
    assert_eq!(stored[0].batches[0].reserved_output_tokens, 54_067);
}

#[test]
fn oversized_paragraph_refusal_surfaces_the_new_source_limit_message() {
    let paragraph = "y".repeat(61_441);
    let fixture = Fixture::with_source(&format!("## One\n{paragraph}\n"));
    let service = fixture.service();
    fixture.add_connection("deterministic/echo");
    let settings = fixture.connections.load().unwrap();
    let mut updated = settings.clone();
    updated.connections[0].context_window = Some(1_000_000);
    updated.connections[0].reasoning_effort =
        Some(iriebook::utilities::chapter_operations::ReasoningEffort::Medium);
    fixture.connections.save(&settings, &updated).unwrap();

    let preview = service
        .preview(&fixture.book(), fixture.request(None))
        .unwrap();
    assert!(preview.operation.is_none());
    assert!(preview.summary.is_none());
    let refusal = preview
        .refusal
        .expect("the oversized paragraph must be refused");
    assert_eq!(refusal.reason, "passage_exceeds_budget");
    assert!(
        refusal.message.contains("available for source text")
            && refusal
                .message
                .contains("a larger model window does not raise it")
            && refusal
                .message
                .contains("split the paragraph in the source"),
        "refusal must explain the source limit: {}",
        refusal.message
    );
    assert!(
        OperationStore::new(&fixture.edition)
            .list()
            .unwrap()
            .is_empty(),
        "a refused plan must persist nothing"
    );
}
