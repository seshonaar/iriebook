//! Durable operation plans, write-ahead dispatch, crash recovery and regeneration.

use iriebook::{
    managers::editorial_manager::EditorialManager,
    resource_access::{
        chapter_operations::OperationStore, editorial_store::EditorialStore,
        translation_store::TranslationStore,
    },
    utilities::{
        chapter_operations::{
            BatchOutcome, ChapterOperation, ModelProvenance, OperationBudget, OperationKind,
            OperationStatus, Partition, PlannedBatch, TranslationInputs, TranslationPlan,
        },
        editorial::SnapshotId,
        translation::EditionManifest,
        translation_chapters::ChapterId,
    },
};
use std::{fs, path::PathBuf};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    edition: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let source = root.path().join("source.md");
        fs::write(&source, "## One\nSource one\n\n## Two\nSource two\n").unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = root.path().join("english");
        fs::create_dir(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        EditorialManager::default()
            .initialize(&source, &edition)
            .unwrap();
        Self {
            _root: root,
            edition,
        }
    }

    fn store(&self) -> OperationStore {
        OperationStore::new(&self.edition)
    }

    fn folder(&self, operation: &ChapterOperation) -> PathBuf {
        self.edition
            .join(".iriebook/local/translation/operations")
            .join(operation.id.to_string())
    }
}

fn inputs(tag: &str) -> TranslationInputs {
    TranslationInputs {
        source_manuscript: SnapshotId::for_text(&format!("manuscript {tag}")),
        chapter_source: SnapshotId::for_text(&format!("chapter {tag}")),
        previous_source: None,
        previous_accepted: None,
        instructions: None,
        knowledge: None,
        source_language: Some("ro".into()),
        target_language: Some("en".into()),
    }
}

fn budget() -> OperationBudget {
    OperationBudget {
        context_window: 8192,
        reserved_output: 400,
        safety_headroom: 200,
        protocol_overhead: 50,
        reasoning_effort: iriebook::utilities::chapter_operations::ReasoningEffort::None,
    }
}

fn plan(chapter: ChapterId, inputs: TranslationInputs) -> ChapterOperation {
    ChapterOperation::translate(
        TranslationPlan {
            edition_id: iriebook::utilities::translation::EditionId::new(),
            chapter,
            attempt: 1,
            supersedes: None,
            model: ModelProvenance::new("fake", "deterministic/echo").unwrap(),
            budget: budget(),
            inputs,
            batches: vec![
                PlannedBatch::planned(0, 0, 2, 120, 400),
                PlannedBatch::planned(1, 2, 4, 110, 400),
            ],
            estimator: "utf8_bytes/3_round_up".into(),
            partition: Partition::new("blank_line_paragraphs/v1", "sha256:fixture").unwrap(),
            knowledge_selector: None,
            knowledge_facts: None,
        },
        chrono::Utc::now(),
    )
    .unwrap()
}

fn persisted(f: &Fixture) -> ChapterOperation {
    let chapter = ChapterId::new();
    let operation = plan(chapter, inputs("one"));
    f.store().lease().unwrap().save_new(&operation).unwrap();
    operation
}

#[test]
fn read_views_do_not_take_the_writer_lease() {
    let f = Fixture::new();
    let operation = persisted(&f);
    // A view projection must remain readable while an editor save or run owns the writer
    // lease; only mutations need that ownership.
    let store = f.store();
    let _held = store.lease().unwrap();
    assert_eq!(store.read(operation.id).unwrap(), operation);
    assert_eq!(f.store().list().unwrap(), vec![operation]);
}

#[test]
fn waiting_lease_absorbs_a_transient_writer() {
    let f = Fixture::new();
    let store = f.store();
    let held = store.lease().unwrap();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            drop(held);
        });
        let lease = store.lease_wait_tagged("test").unwrap();
        drop(lease);
    });
}

#[test]
fn listing_skips_a_plan_folder_whose_record_is_not_published_yet() {
    let f = Fixture::new();
    let operations = f.edition.join(".iriebook/local/translation/operations");
    fs::create_dir_all(operations.join(uuid::Uuid::new_v4().to_string())).unwrap();
    assert!(f.store().list().unwrap().is_empty());
}

#[test]
fn a_planned_operation_is_durable_before_any_dispatch() {
    let f = Fixture::new();
    let operation = persisted(&f);
    let loaded = f.store().lease().unwrap().load(operation.id).unwrap();
    assert_eq!(loaded, operation);
    assert_eq!(loaded.status, OperationStatus::Planned);
    assert!(
        loaded
            .batches
            .iter()
            .all(|batch| batch.outcome == BatchOutcome::Planned)
    );
    assert_eq!(loaded.translation().unwrap().inputs, inputs("one"));
    assert_eq!(loaded.estimator, "utf8_bytes/3_round_up");
}

#[test]
fn dispatch_is_write_ahead_and_recovers_as_an_unknown_outcome() {
    let f = Fixture::new();
    let operation = persisted(&f);
    let dispatched = {
        let store = f.store();
        let lease = store.lease().unwrap();
        lease
            .dispatch(&operation, 0, "sha256:request", chrono::Utc::now())
            .unwrap()
    };
    assert!(matches!(
        dispatched.batches[0].outcome,
        BatchOutcome::Dispatched { .. }
    ));
    assert_eq!(dispatched.status, OperationStatus::Running);

    // Crash: the request may already have been executed and billed.
    let recovered = {
        let store = f.store();
        let lease = store.lease().unwrap();
        let current = lease.load(operation.id).unwrap();
        lease.recover(&current, chrono::Utc::now()).unwrap()
    }
    .expect("a surviving dispatch marker must be disclosed");
    assert!(matches!(
        recovered.batches[0].outcome,
        BatchOutcome::OutcomeUnknown { .. }
    ));
    assert_eq!(recovered.status, OperationStatus::Incomplete);
    assert!(!recovered.retry_allowed(0));
    assert!(!f.folder(&operation).join("pending-dispatch.json").exists());

    // Recovery is idempotent and never resurrects the marker.
    let again = {
        let store = f.store();
        let lease = store.lease().unwrap();
        let current = lease.load(operation.id).unwrap();
        lease.recover(&current, chrono::Utc::now()).unwrap()
    };
    assert!(again.is_none());
}

#[test]
fn a_marker_that_never_reached_the_record_is_not_an_unknown_outcome() {
    let f = Fixture::new();
    let operation = persisted(&f);
    // Simulate a crash between writing the marker and publishing the dispatch.
    fs::write(
        f.folder(&operation).join("pending-dispatch.json"),
        br#"{"batch":0,"started_at":"2026-01-01T00:00:00Z","request_digest":"sha256:never-sent"}"#,
    )
    .unwrap();

    let recovered = {
        let store = f.store();
        let lease = store.lease().unwrap();
        let current = lease.load(operation.id).unwrap();
        lease.recover(&current, chrono::Utc::now()).unwrap()
    };
    assert!(recovered.is_none());
    let loaded = f.store().lease().unwrap().load(operation.id).unwrap();
    assert_eq!(loaded.batches[0].outcome, BatchOutcome::Planned);
    assert_eq!(loaded.resumable_batches(), vec![0, 1]);
}

#[test]
fn a_completed_output_is_durable_before_the_batch_is_marked_complete() {
    let f = Fixture::new();
    let operation = persisted(&f);
    let (dispatched, completed) = {
        let store = f.store();
        let lease = store.lease().unwrap();
        let dispatched = lease
            .dispatch(&operation, 0, "sha256:request", chrono::Utc::now())
            .unwrap();
        let completed = lease
            .record_output(&dispatched, 0, "## One\nTradus\n", None, chrono::Utc::now())
            .unwrap();
        (dispatched, completed)
    };
    assert!(matches!(
        completed.batches[0].outcome,
        BatchOutcome::Completed { .. }
    ));
    let BatchOutcome::Completed { output, .. } = &completed.batches[0].outcome else {
        unreachable!()
    };
    assert_eq!(
        EditorialStore::read_snapshot(&f.edition, output).unwrap(),
        "## One\nTradus\n"
    );
    assert!(!f.folder(&operation).join("pending-dispatch.json").exists());
    assert_eq!(completed.resumable_batches(), vec![1]);
    assert!(matches!(
        dispatched.batches[0].outcome,
        BatchOutcome::Dispatched { .. }
    ));

    // A reload does not reopen or re-dispatch the completed batch.
    let reloaded = f.store().lease().unwrap().load(operation.id).unwrap();
    assert!(matches!(
        reloaded.batches[0].outcome,
        BatchOutcome::Completed { .. }
    ));
}

#[test]
fn a_stale_record_cannot_overwrite_a_newer_transition() {
    let f = Fixture::new();
    let operation = persisted(&f);
    let store = f.store();
    let lease = store.lease().unwrap();
    let dispatched = lease
        .dispatch(&operation, 0, "sha256:request", chrono::Utc::now())
        .unwrap();
    // The pre-dispatch record is stale now.
    let mut stale = operation.clone();
    stale.status = OperationStatus::Incomplete;
    stale.revision = uuid::Uuid::new_v4();
    let error = lease.save(&operation, &stale).unwrap_err();
    assert!(
        error.to_string().contains("changed since it was loaded"),
        "{error}"
    );
    // The newer record is intact.
    assert_eq!(lease.load(operation.id).unwrap(), dispatched);
}

#[test]
fn cancellation_keeps_completed_batches_and_stops_new_dispatch() {
    let f = Fixture::new();
    let operation = persisted(&f);
    let store = f.store();
    let lease = store.lease().unwrap();
    let dispatched = lease
        .dispatch(&operation, 0, "sha256:request", chrono::Utc::now())
        .unwrap();
    let completed = lease
        .record_output(&dispatched, 0, "done", None, chrono::Utc::now())
        .unwrap();
    let mut cancelled = completed.clone();
    cancelled.request_cancel(chrono::Utc::now()).unwrap();
    let cancelled = {
        lease.save(&completed, &cancelled).unwrap();
        cancelled
    };
    let error = lease
        .dispatch(&cancelled, 1, "sha256:next", chrono::Utc::now())
        .unwrap_err();
    assert!(error.to_string().contains("Cancellation"), "{error}");
    let mut settled = cancelled.clone();
    settled.settle(chrono::Utc::now()).unwrap();
    lease.save(&cancelled, &settled).unwrap();
    let loaded = lease.load(operation.id).unwrap();
    assert_eq!(loaded.status, OperationStatus::Incomplete);
    assert_eq!(loaded.completed_outputs().len(), 1);
}

#[test]
fn explicit_regeneration_retains_the_previous_attempt() {
    let f = Fixture::new();
    let first = persisted(&f);
    let store = f.store();
    let lease = store.lease().unwrap();
    let dispatched = lease
        .dispatch(&first, 0, "sha256:a", chrono::Utc::now())
        .unwrap();
    let completed = lease
        .record_output(&dispatched, 0, "first attempt", None, chrono::Utc::now())
        .unwrap();
    let dispatched = lease
        .dispatch(&completed, 1, "sha256:b", chrono::Utc::now())
        .unwrap();
    let completed = lease
        .record_output(
            &dispatched,
            1,
            "first attempt two",
            None,
            chrono::Utc::now(),
        )
        .unwrap();
    let mut done = completed.clone();
    done.settle(chrono::Utc::now()).unwrap();
    let done = {
        lease.save(&completed, &done).unwrap();
        done
    };
    assert_eq!(done.status, OperationStatus::Completed);

    let second = ChapterOperation::translate(
        TranslationPlan {
            edition_id: done.edition_id,
            chapter: done.chapter,
            attempt: 2,
            supersedes: Some(done.id),
            model: done.model.clone(),
            budget: done.budget,
            inputs: done.translation().unwrap().inputs.clone(),
            batches: vec![PlannedBatch::planned(0, 0, 4, 120, 400)],
            estimator: done.estimator.clone(),
            partition: done.translation().unwrap().partition.clone(),
            knowledge_selector: None,
            knowledge_facts: None,
        },
        chrono::Utc::now(),
    )
    .unwrap();
    lease.save_new(&second).unwrap();
    let mut superseded = done.clone();
    superseded.supersede(chrono::Utc::now()).unwrap();
    lease.save(&done, &superseded).unwrap();

    drop(lease);
    let stored = store.list().unwrap();
    assert_eq!(stored.len(), 2);
    let old = stored.iter().find(|op| op.id == first.id).unwrap();
    let new = stored.iter().find(|op| op.id == second.id).unwrap();
    assert_eq!(old.status, OperationStatus::Superseded);
    assert_eq!(old.completed_outputs().len(), 2);
    assert_eq!(new.attempt, 2);
    assert_eq!(new.supersedes, Some(first.id));
}

#[test]
fn an_operation_kind_travels_with_its_own_evidence() {
    let operation = plan(ChapterId::new(), inputs("kind"));
    assert_eq!(operation.kind(), OperationKind::TranslateChapter);
    let json = serde_json::to_value(&operation).unwrap();
    assert_eq!(json["work"]["kind"], "translate_chapter");
    assert_eq!(
        json["work"]["partition"]["algorithm"],
        "blank_line_paragraphs/v1"
    );
    // The kind lives only inside `work`: a record cannot carry one kind's tag beside
    // another kind's inputs.
    assert!(json.get("kind").is_none());
}

#[test]
fn a_version_one_record_is_refused_by_version() {
    let f = Fixture::new();
    let operation = plan(ChapterId::new(), inputs("version"));
    let folder = f.folder(&operation);
    fs::create_dir_all(&folder).unwrap();
    // Same bytes, only the version differs: the refusal must name the version rather than
    // fail on the M4 shape as an unknown field.
    let mut json = serde_json::to_value(&operation).unwrap();
    json["format_version"] = serde_json::json!(1);
    fs::write(
        folder.join("operation.json"),
        serde_json::to_vec(&json).unwrap(),
    )
    .unwrap();
    let error = f.store().lease().unwrap().load(operation.id).unwrap_err();
    assert!(
        error.to_string().contains("Unsupported format version 1"),
        "{error}"
    );
}

#[test]
fn a_batch_scope_round_trips_without_reinterpretation() {
    let f = Fixture::new();
    let operation = plan(ChapterId::new(), inputs("scope"));
    f.store().lease().unwrap().save_new(&operation).unwrap();
    let loaded = f.store().lease().unwrap().load(operation.id).unwrap();
    assert_eq!(loaded.batches[0].scope.as_source_passages(), Some((0, 2)));
    assert_eq!(loaded.batches[1].scope.as_source_passages(), Some((2, 4)));
}
