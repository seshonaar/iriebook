//! Generation orchestration: preview, dispatch, failure, resume, cancellation, locking.

use iriebook::{
    engines::traits::TranslationContextEngine,
    engines::translation::{
        context_budget::{ContextBudget, ContextBudgetEngine},
        generation_validation::StructuralValidator,
        guidance::{BOOK_LABEL, EDITION_LABEL, compose},
        prompt_assembly::PromptAssembler,
    },
    managers::{
        editorial_drafts::EditorialDraftManager,
        editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks,
        translation_generation::{
            GenerationOutcome, GenerationPreview, GenerationRequest, TranslationGenerationManager,
        },
        translation_guidance::TranslationGuidanceManager,
        translation_knowledge::TranslationKnowledgeManager,
    },
    resource_access::{
        chapter_operations::OperationStore,
        editorial_store::EditorialStore,
        translation_instructions::InstructionLevel,
        translation_provider::{
            CancellationSignal, ModelDescriptor, ProviderCapabilities, ProviderError,
            ProviderErrorKind, TranslationProvider, TranslationRequest, TranslationResponse,
        },
        translation_store::TranslationStore,
    },
    utilities::{
        chapter_operations::{ModelProvenance, OperationStatus},
        translation::EditionManifest,
        translation_chapters::ChapterId,
        translation_knowledge::{
            Guidance, KnowledgeFile, KnowledgeKind, KnowledgeStatus, Terminology,
        },
    },
};
use iriebook_test_support::ScriptedProvider;
use std::sync::Mutex;
use std::{fs, path::PathBuf, sync::Arc};
use tempfile::TempDir;

/// A structurally valid response for one passage index.
fn framed(index: u32, body: &str) -> String {
    format!("<<<PASSAGE {index}>>>\n{body}\n<<<END PASSAGE {index}>>>\n")
}

/// A structurally faithful response for one batch: the real source passages with a
/// translated prefix, so headings, links and code structure survive as a translator would
/// preserve them.
fn framed_batch(
    f: &Fixture,
    operation: &iriebook::utilities::chapter_operations::ChapterOperation,
    batch: usize,
    label: &str,
) -> String {
    let source = f
        .editorial
        .open(&f.edition)
        .unwrap()
        .chapters
        .iter()
        .find(|chapter| chapter.id == operation.chapter)
        .unwrap()
        .source
        .clone();
    let segmented = ContextBudgetEngine.segment(&source);
    let planned = &operation.batches[batch];
    let (start, end) = planned.scope.as_source_passages().unwrap();
    (start..end)
        .map(|position| {
            let index = position - start + 1;
            // Append the marker rather than prepend it: a heading must stay at line start.
            let source = segmented[position as usize]
                .text
                .trim_end_matches(['\r', '\n']);
            framed(index, &format!("{source} {label}"))
        })
        .collect()
}

struct Fixture {
    _root: TempDir,
    source: PathBuf,
    edition: PathBuf,
    editorial: Arc<EditorialManager>,
    locks: Arc<ChapterGenerationLocks>,
}

impl Fixture {
    fn new() -> Self {
        let paragraph =
            "Paragraph text that is long enough to occupy a measurable budget. ".repeat(2);
        Self::with_manuscript(&format!(
            "## One\n{paragraph}\n\n{paragraph}\n\n{paragraph}\n\n## Two\nSource two.\n"
        ))
    }

    fn with_manuscript(manuscript: &str) -> Self {
        let root = TempDir::new().unwrap();
        let source = root.path().join("source.md");
        fs::write(&source, manuscript).unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = root.path().join("english");
        fs::create_dir(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        let editorial = Arc::new(EditorialManager::default());
        editorial.initialize(&source, &edition).unwrap();
        Self {
            _root: root,
            source: source.parent().unwrap().to_path_buf(),
            edition,
            editorial,
            locks: Arc::new(ChapterGenerationLocks::new()),
        }
    }

    fn manager(&self) -> TranslationGenerationManager {
        TranslationGenerationManager::new(
            self.editorial.clone(),
            Arc::new(ContextBudgetEngine),
            Arc::new(PromptAssembler),
            Arc::new(StructuralValidator),
            self.locks.clone(),
        )
    }

    fn chapter(&self) -> ChapterId {
        self.editorial.open(&self.edition).unwrap().state.chapters[0].id
    }

    fn knowledge(&self) -> TranslationKnowledgeManager {
        TranslationKnowledgeManager
    }

    fn add_knowledge(
        &self,
        kind: KnowledgeKind,
    ) -> iriebook::utilities::translation_knowledge::KnowledgeId {
        let expected = self
            .knowledge()
            .read(&self.edition)
            .unwrap()
            .map(|file| file.revision);
        let file = self
            .knowledge()
            .add(&self.edition, expected, kind, "reviewed rationale")
            .unwrap();
        file.entries.last().unwrap().id
    }

    fn store(&self) -> OperationStore {
        OperationStore::new(&self.edition)
    }

    fn request(&self, chapter: ChapterId) -> GenerationRequest {
        self.request_with(
            chapter,
            ContextBudget {
                context_window: 8192,
                reserved_output: 400,
                safety_headroom: 200,
                protocol_overhead: 50,
            },
        )
    }

    fn request_with(&self, chapter: ChapterId, budget: ContextBudget) -> GenerationRequest {
        GenerationRequest {
            chapter,
            source: self.source.clone(),
            model: ModelProvenance::new("fake", "deterministic/echo").unwrap(),
            budget,
            effort: iriebook::utilities::chapter_operations::ReasoningEffort::None,
        }
    }

    fn preview(&self) -> iriebook::utilities::chapter_operations::ChapterOperation {
        let chapter = self.chapter();
        match self
            .manager()
            .preview(&self.edition, self.request(chapter))
            .unwrap()
        {
            GenerationPreview::Planned { operation, .. } => operation,
            GenerationPreview::Refused(refusal) => panic!("unexpected refusal: {refusal:?}"),
        }
    }
}

#[tokio::test]
async fn preview_persists_a_bounded_plan_and_its_durable_inputs() {
    let f = Fixture::new();
    let chapter = f.chapter();
    let preview = f.manager().preview(&f.edition, f.request(chapter)).unwrap();
    let (operation, summary) = match preview {
        GenerationPreview::Planned {
            operation, summary, ..
        } => (operation, summary),
        GenerationPreview::Refused(refusal) => panic!("unexpected refusal: {refusal:?}"),
    };
    assert_eq!(operation.status, OperationStatus::Planned);
    assert!(!operation.batches.is_empty());
    assert_eq!(operation.batches.len(), summary.batches.len());
    assert_eq!(operation.estimator, summary.estimator);
    assert_eq!(operation.budget.context_window, 8192);
    // No guidance was written, so no instruction snapshot exists: absence is real.
    assert!(
        operation
            .translation()
            .unwrap()
            .inputs
            .instructions
            .is_none()
    );
    let stored = f.store().lease().unwrap().load(operation.id).unwrap();
    assert_eq!(stored, operation);
    // Preview holds no chapter lock: nothing is running yet.
    assert!(f.locks.generating(operation.edition_id).is_empty());
}

#[tokio::test]
async fn preview_snapshots_the_composed_durable_guidance_not_a_caller_string() {
    let f = Fixture::new();
    TranslationGuidanceManager
        .save(
            &f.source,
            &f.edition,
            InstructionLevel::Book,
            None,
            "Keep the narrator dry.",
        )
        .unwrap();
    TranslationGuidanceManager
        .save(
            &f.source,
            &f.edition,
            InstructionLevel::Edition,
            None,
            "British spelling.",
        )
        .unwrap();

    let operation = f.preview();
    let instructions = operation
        .translation()
        .unwrap()
        .inputs
        .instructions
        .clone()
        .unwrap();
    let snapshot = EditorialStore::read_snapshot(&f.edition, &instructions).unwrap();
    assert_eq!(
        snapshot,
        compose(Some("Keep the narrator dry."), Some("British spelling.")).text
    );
    // Both homes are labelled and present: composition never chose one over the other.
    assert!(snapshot.contains(BOOK_LABEL));
    assert!(snapshot.contains(EDITION_LABEL));
}

#[test]
fn a_source_outside_the_edition_lineage_is_refused_and_persists_nothing() {
    let f = Fixture::new();
    let elsewhere = TempDir::new().unwrap();
    let manuscript = elsewhere.path().join("other.md");
    fs::write(&manuscript, "# Other\nUnrelated source.\n").unwrap();
    TranslationStore::initialize_source(&manuscript).unwrap();
    let mut request = f.request(f.chapter());
    request.source = elsewhere.path().to_path_buf();

    let error = f.manager().preview(&f.edition, request).unwrap_err();
    assert!(format!("{error:#}").contains("lineage"));
    assert!(f.store().list().unwrap().is_empty());
}

#[tokio::test]
async fn an_infeasible_plan_is_refused_and_persists_nothing() {
    let f = Fixture::new();
    let chapter = f.chapter();
    let mut request = f.request(chapter);
    request.budget = ContextBudget {
        context_window: 120,
        reserved_output: 100,
        safety_headroom: 50,
        protocol_overhead: 10,
    };
    let preview = f.manager().preview(&f.edition, request).unwrap();
    assert!(matches!(preview, GenerationPreview::Refused(_)));
    assert!(f.store().list().unwrap().is_empty());
}

#[tokio::test]
async fn a_successful_run_completes_every_batch_and_releases_the_chapter() {
    let f = Fixture::new();
    let operation = f.preview();
    let provider = ScriptedProvider::new();
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    let GenerationOutcome::Completed(done) = outcome else {
        panic!("expected completion, got a different outcome");
    };
    assert_eq!(done.completed_outputs().len(), done.batches.len());
    assert_eq!(provider.calls().len(), done.batches.len());
    f.manager()
        .set_knowledge_before(&f.edition, done.id)
        .unwrap();
    let source = &done.translation().unwrap().inputs.chapter_source;
    assert_eq!(
        EditorialStore::knowledge_before(&f.edition, done.chapter, source).unwrap(),
        Some(f.manager().assemble_completed(&f.edition, &done).unwrap())
    );
    for (_, output) in done.completed_outputs() {
        assert!(
            !EditorialStore::read_snapshot(&f.edition, &output)
                .unwrap()
                .trim()
                .is_empty()
        );
    }
    assert!(f.locks.generating(done.edition_id).is_empty());
}

#[tokio::test]
async fn a_failed_batch_stops_the_run_and_resume_never_reruns_finished_work() {
    let f = Fixture::new();
    let chapter = f.chapter();
    let preview = f
        .manager()
        .preview(
            &f.edition,
            f.request_with(
                chapter,
                ContextBudget {
                    context_window: 230,
                    reserved_output: 80,
                    safety_headroom: 30,
                    protocol_overhead: 20,
                },
            ),
        )
        .unwrap();
    let operation = match preview {
        GenerationPreview::Planned { operation, .. } => operation,
        GenerationPreview::Refused(refusal) => panic!("unexpected refusal: {refusal:?}"),
    };
    assert!(
        operation.batches.len() >= 2,
        "the fixture must need several batches to prove resume semantics"
    );
    let provider = ScriptedProvider::new()
        .succeed(framed_batch(&f, &operation, 0, "first"))
        .then(Err(
            iriebook::resource_access::translation_provider::ProviderError::new(
                iriebook::resource_access::translation_provider::ProviderErrorKind::Timeout,
                "Provider timed out",
            ),
        ));
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    let GenerationOutcome::Incomplete(failed) = outcome else {
        panic!("expected an incomplete operation");
    };
    assert_eq!(
        failed.completed_outputs().len(),
        1,
        "outcome: {:?}",
        failed.batches[0].outcome
    );
    assert_eq!(provider.calls().len(), 2);

    // The fix that reserves protocol overhead may split the fixture into more than two
    // batches. Script every unfinished batch, not a hard-coded single retry.
    let mut retry = ScriptedProvider::new();
    for index in 1..failed.batches.len() {
        retry = retry.succeed(framed_batch(&f, &failed, index, "resumed"));
    }
    let outcome = f
        .manager()
        .run(&f.edition, failed.id, &retry)
        .await
        .unwrap();
    let GenerationOutcome::Completed(done) = outcome else {
        panic!("expected completion after resume");
    };
    assert_eq!(done.completed_outputs().len(), done.batches.len());
    // Only unfinished batches were resent; the finished first batch was not.
    assert_eq!(retry.calls().len(), failed.batches.len() - 1);
}

#[tokio::test]
async fn an_unknown_outcome_needs_acknowledgement_before_anything_is_resent() {
    let f = Fixture::new();
    let operation = f.preview();
    // Simulate a crash after dispatch reached disk.
    let store = f.store();
    let dispatched = {
        let lease = store.lease().unwrap();
        lease
            .dispatch(&operation, 0, "sha256:crash", chrono::Utc::now())
            .unwrap()
    };
    let provider = ScriptedProvider::new();
    let outcome = f
        .manager()
        .run(&f.edition, dispatched.id, &provider)
        .await
        .unwrap();
    let GenerationOutcome::NeedsAcknowledgement { batches, .. } = outcome else {
        panic!("expected an acknowledgement requirement");
    };
    assert_eq!(batches, vec![0]);
    assert!(provider.calls().is_empty(), "nothing may be resent");

    let acknowledged = {
        let lease = store.lease().unwrap();
        let recovered = lease.load(dispatched.id).unwrap();
        let mut acknowledged = recovered.clone();
        acknowledged
            .acknowledge_unknown(0, chrono::Utc::now())
            .unwrap();
        lease.save(&recovered, &acknowledged).unwrap();
        acknowledged
    };
    let retry = ScriptedProvider::new();
    let outcome = f
        .manager()
        .run(&f.edition, acknowledged.id, &retry)
        .await
        .unwrap();
    assert!(matches!(outcome, GenerationOutcome::Completed(_)));
}

#[tokio::test]
async fn changed_editorial_evidence_refuses_resume() {
    let f = Fixture::new();
    let operation = f.preview();
    let drafts = EditorialDraftManager::default();
    let started = drafts.start(&f.edition).unwrap();
    let edited = drafts
        .edit(
            &f.edition,
            &started,
            started.chapters[0].id,
            "Accepted wording\n",
        )
        .unwrap();
    let saved = drafts.flush(&f.edition, &edited).unwrap();
    drafts
        .accept(&f.edition, &saved, saved.chapters[0].id)
        .unwrap();

    let provider = ScriptedProvider::new();
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    assert!(matches!(outcome, GenerationOutcome::InputsChanged { .. }));
    assert!(provider.calls().is_empty());
}

#[tokio::test]
async fn new_generation_does_not_budget_or_send_the_accepted_translation() {
    use iriebook::utilities::chapter_operations::ReasoningEffort;

    let paragraph = "Source paragraph. ".repeat(500);
    let f = Fixture::with_manuscript(&format!(
        "## One\n{paragraph}\n\n{paragraph}\n\n{paragraph}\n"
    ));
    let chapter = f.chapter();
    let drafts = EditorialDraftManager::default();
    let started = drafts.start(&f.edition).unwrap();
    let baseline = format!("## One\n{}\n", "Accepted wording. ".repeat(1_760));
    let edited = drafts
        .edit(&f.edition, &started, chapter, &baseline)
        .unwrap();
    let saved = drafts.flush(&f.edition, &edited).unwrap();
    drafts.accept(&f.edition, &saved, chapter).unwrap();

    let effort = ReasoningEffort::Medium;
    let mut request = f.request_with(
        chapter,
        ContextBudget::for_generation_window(Some(1_000_000)),
    );
    request.effort = effort;
    let preview = f.manager().preview(&f.edition, request).unwrap();
    let GenerationPreview::Planned { operation, summary } = preview else {
        panic!("the source should fit without the baseline: {preview:?}");
    };
    assert_eq!(summary.previous_accepted_tokens, 0);
    assert_eq!(summary.reserved_output_per_batch, 32_768);
    let scopes: Vec<_> = operation
        .batches
        .iter()
        .map(|batch| batch.scope.as_source_passages().unwrap())
        .collect();
    assert_eq!(scopes, [(0, 2), (2, 3)]);
    assert!(
        operation
            .translation()
            .unwrap()
            .inputs
            .previous_accepted
            .is_none()
    );
    let provider = ScriptedProvider::new();
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    assert!(matches!(outcome, GenerationOutcome::Completed(_)));
    let calls = provider.calls();
    assert_eq!(calls.len(), operation.batches.len());
    assert!(
        calls
            .iter()
            .flat_map(|call| &call.messages)
            .all(|message| { !message.content.contains("Accepted wording") })
    );
}

/// A provider that holds the first request open until the test releases it, and then reports
/// what the manager did to the cancellation signal it was given.
struct HoldingProvider {
    started: tokio::sync::Notify,
    release: tokio::sync::Semaphore,
    observed_cancellation: Mutex<Option<bool>>,
}

impl Default for HoldingProvider {
    fn default() -> Self {
        Self {
            started: tokio::sync::Notify::new(),
            release: tokio::sync::Semaphore::new(0),
            observed_cancellation: Mutex::new(None),
        }
    }
}

#[async_trait::async_trait]
impl TranslationProvider for HoldingProvider {
    fn provider_name(&self) -> &'static str {
        "holding"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            model_discovery: false,
            structured_output: false,
            cancellation: true,
            usage_reporting: false,
        }
    }

    async fn list_models(&self) -> Result<Vec<ModelDescriptor>, ProviderError> {
        Ok(Vec::new())
    }

    async fn translate(
        &self,
        _request: TranslationRequest,
        cancellation: CancellationSignal,
    ) -> Result<TranslationResponse, ProviderError> {
        self.started.notify_one();
        let permit = self.release.acquire().await.unwrap();
        permit.forget();
        *self.observed_cancellation.lock().unwrap() = Some(cancellation.is_cancelled());
        Err(ProviderError::new(
            ProviderErrorKind::Cancelled,
            "stop requested",
        ))
    }
}

/// Wait for the first dispatch, but never forever: a run that ends before dispatching is a
/// test-visible failure, not a hung suite.
async fn await_dispatch(
    running: &mut tokio::task::JoinHandle<anyhow::Result<GenerationOutcome>>,
    provider: &HoldingProvider,
) {
    tokio::select! {
        result = running => panic!("the run ended before dispatching: {result:?}"),
        _ = provider.started.notified() => {}
    }
}

#[tokio::test]
async fn a_stop_trips_the_signal_the_manager_owns_and_leaves_work_resumable() {
    let f = Fixture::new();
    let operation = f.preview();
    let manager = Arc::new(f.manager());
    let provider = Arc::new(HoldingProvider::default());

    let mut running = tokio::spawn({
        let manager = manager.clone();
        let provider = provider.clone();
        let edition = f.edition.clone();
        let id = operation.id;
        async move { manager.run(&edition, id, &*provider).await }
    });

    await_dispatch(&mut running, &provider).await;
    manager.cancel(&f.edition, operation.id).unwrap();
    provider.release.add_permits(1);

    let outcome = running.await.unwrap().unwrap();
    let GenerationOutcome::Cancelled(cancelled) = outcome else {
        panic!("expected cancellation");
    };
    assert_eq!(cancelled.status, OperationStatus::Incomplete);
    assert_eq!(
        *provider.observed_cancellation.lock().unwrap(),
        Some(true),
        "the adapter must see the signal the manager owns"
    );
    assert!(manager.running_operations().is_empty());
    assert!(f.locks.generating(cancelled.edition_id).is_empty());
}

#[tokio::test]
async fn a_second_run_for_a_busy_chapter_is_refused_before_it_touches_the_live_record() {
    let f = Fixture::new();
    let operation = f.preview();
    let manager = Arc::new(f.manager());
    let provider = Arc::new(HoldingProvider::default());

    let mut running = tokio::spawn({
        let manager = manager.clone();
        let provider = provider.clone();
        let edition = f.edition.clone();
        let id = operation.id;
        async move { manager.run(&edition, id, &*provider).await }
    });
    await_dispatch(&mut running, &provider).await;

    // A second run must fail on ownership, not recover the live dispatch marker.
    let error = manager
        .run(&f.edition, operation.id, &ScriptedProvider::new())
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("already being generated"),
        "{error}"
    );
    let during = f.store().lease().unwrap().load(operation.id).unwrap();
    assert!(
        !during.unacknowledged_unknown().contains(&0),
        "a live request must not be declared an unknown outcome by a second run"
    );

    provider.release.add_permits(1);
    let _ = running.await.unwrap().unwrap();
}

#[tokio::test]
async fn acknowledging_refuses_while_the_chapter_is_generating() {
    let f = Fixture::new();
    let operation = f.preview();
    let manager = Arc::new(f.manager());
    let provider = Arc::new(HoldingProvider::default());

    let mut running = tokio::spawn({
        let manager = manager.clone();
        let provider = provider.clone();
        let edition = f.edition.clone();
        let id = operation.id;
        async move { manager.run(&edition, id, &*provider).await }
    });
    await_dispatch(&mut running, &provider).await;

    let error = manager
        .acknowledge(&f.edition, operation.id, &[0])
        .unwrap_err();
    assert!(
        error.to_string().contains("already being generated"),
        "{error}"
    );

    provider.release.add_permits(1);
    let _ = running.await.unwrap();
}

#[tokio::test]
async fn a_chapter_already_generating_refuses_a_second_run() {
    let f = Fixture::new();
    let operation = f.preview();
    let _held = f
        .locks
        .acquire(operation.edition_id, operation.chapter)
        .unwrap();
    let provider = ScriptedProvider::new();
    let error = f
        .manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("already being generated"),
        "{error}"
    );
    assert!(provider.calls().is_empty());
}

#[tokio::test]
async fn a_plan_resumed_under_a_different_segmentation_is_refused() {
    let f = Fixture::new();
    let operation = f.preview();
    // Stand in for a build whose segmenter divides the same source differently.
    let store = f.store();
    let tampered = {
        let lease = store.lease().unwrap();
        let mut tampered = lease.load(operation.id).unwrap();
        let iriebook::utilities::chapter_operations::OperationWork::TranslateChapter(work) =
            &mut tampered.work
        else {
            panic!("expected a translation operation");
        };
        work.partition.digest = "sha256:different-boundaries".into();
        tampered.revision = uuid::Uuid::new_v4();
        lease.save(&operation, &tampered).unwrap();
        tampered
    };
    let provider = ScriptedProvider::new();
    let outcome = f
        .manager()
        .run(&f.edition, tampered.id, &provider)
        .await
        .unwrap();
    assert!(matches!(
        outcome,
        GenerationOutcome::SegmentationChanged { .. }
    ));
    assert!(
        provider.calls().is_empty(),
        "different boundaries must never be sent"
    );
}

#[tokio::test]
async fn malformed_output_is_retained_and_blocks_completion() {
    let f = Fixture::new();
    let operation = f.preview();
    let provider = ScriptedProvider::new().succeed("No passage framing at all.");
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    let GenerationOutcome::Incomplete(failed) = outcome else {
        panic!("malformed output must not complete the operation");
    };
    let iriebook::utilities::chapter_operations::BatchOutcome::Failed { detail, output } =
        &failed.batches[0].outcome
    else {
        panic!("the rejected batch must be recorded as failed");
    };
    assert!(
        detail.contains("Structural validation rejected"),
        "{detail}"
    );
    // The rejected text is retained as evidence, not discarded.
    let retained = output
        .clone()
        .expect("the rejected output must be retained");
    assert_eq!(
        EditorialStore::read_snapshot(&f.edition, &retained).unwrap(),
        "No passage framing at all."
    );
    assert!(failed.resumable_batches().contains(&0));

    // An explicit retry with well-formed output completes the operation.
    let retry = ScriptedProvider::new().succeed(framed_batch(&f, &failed, 0, "Tradus corect"));
    let outcome = f
        .manager()
        .run(&f.edition, failed.id, &retry)
        .await
        .unwrap();
    assert!(matches!(outcome, GenerationOutcome::Completed(_)));
}

#[tokio::test]
async fn regeneration_creates_a_new_attempt_and_retains_the_previous_record() {
    let f = Fixture::new();
    let chapter = f.chapter();
    let first = f.preview();
    let provider = ScriptedProvider::new();
    let GenerationOutcome::Completed(done) = f
        .manager()
        .run(&f.edition, first.id, &provider)
        .await
        .unwrap()
    else {
        panic!("expected completion");
    };

    let preview = f
        .manager()
        .regenerate(&f.edition, done.id, f.request(chapter))
        .unwrap();
    let second = match preview {
        GenerationPreview::Planned { operation, .. } => operation,
        GenerationPreview::Refused(refusal) => panic!("unexpected refusal: {refusal:?}"),
    };
    assert_eq!(second.attempt, 2);
    assert_eq!(second.supersedes, Some(done.id));

    // Both attempts exist; history is superseded, never rewritten.
    let stored = f.store().list().unwrap();
    assert_eq!(stored.len(), 2);
    let previous = stored.iter().find(|op| op.id == done.id).unwrap();
    assert_eq!(
        previous.status,
        iriebook::utilities::chapter_operations::OperationStatus::Superseded
    );
    assert_eq!(previous.completed_outputs().len(), done.batches.len());
    for (_, output) in previous.completed_outputs() {
        assert!(
            !EditorialStore::read_snapshot(&f.edition, &output)
                .unwrap()
                .is_empty()
        );
    }
}

#[tokio::test]
async fn an_unacknowledged_unknown_outcome_blocks_regeneration() {
    let f = Fixture::new();
    let chapter = f.chapter();
    let operation = f.preview();
    {
        let store = f.store();
        let lease = store.lease().unwrap();
        lease
            .dispatch(&operation, 0, "sha256:crashed", chrono::Utc::now())
            .unwrap();
    }
    let error = f
        .manager()
        .regenerate(&f.edition, operation.id, f.request(chapter))
        .unwrap_err();
    assert!(error.to_string().contains("Acknowledge"), "{error}");
    // No new attempt was created behind the gate.
    assert_eq!(f.store().list().unwrap().len(), 1);
}

#[tokio::test]
async fn acknowledging_the_unknown_outcome_unblocks_regeneration() {
    let f = Fixture::new();
    let chapter = f.chapter();
    let operation = f.preview();
    let dispatched = {
        let store = f.store();
        let lease = store.lease().unwrap();
        lease
            .dispatch(&operation, 0, "sha256:crashed", chrono::Utc::now())
            .unwrap()
    };
    // Recovery discloses the unknown outcome; a human acknowledges it.
    let recovered = f
        .store()
        .lease()
        .unwrap()
        .recover(&dispatched, chrono::Utc::now())
        .unwrap()
        .expect("the marker must be disclosed");
    {
        let store = f.store();
        let lease = store.lease().unwrap();
        let mut acknowledged = recovered.clone();
        acknowledged
            .acknowledge_unknown(0, chrono::Utc::now())
            .unwrap();
        lease.save(&recovered, &acknowledged).unwrap();
    }
    let preview = f
        .manager()
        .regenerate(&f.edition, operation.id, f.request(chapter))
        .unwrap();
    let second = match preview {
        GenerationPreview::Planned { operation, .. } => operation,
        GenerationPreview::Refused(refusal) => panic!("unexpected refusal: {refusal:?}"),
    };
    assert_eq!(second.attempt, 2);
    assert_eq!(second.supersedes, Some(operation.id));
}

#[tokio::test]
async fn an_infeasible_regeneration_persists_nothing_and_leaves_the_prior_attempt_alone() {
    let f = Fixture::new();
    let chapter = f.chapter();
    let first = f.preview();
    let provider = ScriptedProvider::new();
    let GenerationOutcome::Completed(done) = f
        .manager()
        .run(&f.edition, first.id, &provider)
        .await
        .unwrap()
    else {
        panic!("expected completion");
    };
    let refused = f
        .manager()
        .regenerate(
            &f.edition,
            done.id,
            f.request_with(
                chapter,
                ContextBudget {
                    context_window: 90,
                    reserved_output: 60,
                    safety_headroom: 20,
                    protocol_overhead: 5,
                },
            ),
        )
        .unwrap();
    assert!(matches!(refused, GenerationPreview::Refused(_)));
    let stored = f.store().list().unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(
        stored[0].status,
        iriebook::utilities::chapter_operations::OperationStatus::Completed
    );
}

#[tokio::test]
async fn a_regeneration_cannot_target_a_different_chapter() {
    let f = Fixture::new();
    let chapters = f.editorial.open(&f.edition).unwrap();
    let first_chapter = chapters.state.chapters[0].id;
    let other_chapter = chapters.state.chapters[1].id;
    let preview = f
        .manager()
        .preview(&f.edition, f.request(first_chapter))
        .unwrap();
    let GenerationPreview::Planned { operation, .. } = preview else {
        panic!("unexpected refusal");
    };
    let provider = ScriptedProvider::new();
    f.manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();

    let error = f
        .manager()
        .regenerate(&f.edition, operation.id, f.request(other_chapter))
        .unwrap_err();
    assert!(
        error.to_string().contains("same edition and chapter"),
        "{error}"
    );
}

#[tokio::test]
async fn an_interrupted_regeneration_cannot_produce_two_attempts_with_one_number() {
    let f = Fixture::new();
    let chapter = f.chapter();
    let first = f.preview();
    let provider = ScriptedProvider::new();
    let GenerationOutcome::Completed(done) = f
        .manager()
        .run(&f.edition, first.id, &provider)
        .await
        .unwrap()
    else {
        panic!("expected completion");
    };

    // Stand in for a crash after the successor was published but before the prior was marked
    // superseded: a live successor sits beside a still-Completed predecessor.
    let orphan = iriebook::utilities::chapter_operations::ChapterOperation::translate(
        iriebook::utilities::chapter_operations::TranslationPlan {
            edition_id: done.edition_id,
            chapter: done.chapter,
            attempt: done.attempt + 1,
            supersedes: Some(done.id),
            model: done.model.clone(),
            budget: done.budget,
            inputs: done.translation().unwrap().inputs.clone(),
            batches: done.batches.clone(),
            estimator: done.estimator.clone(),
            partition: done.translation().unwrap().partition.clone(),
            knowledge_selector: None,
            knowledge_facts: None,
        },
        chrono::Utc::now(),
    )
    .unwrap();
    f.store().lease().unwrap().save_new(&orphan).unwrap();

    let error = f
        .manager()
        .regenerate(&f.edition, done.id, f.request(chapter))
        .unwrap_err();
    // The interrupted supersede is repaired and the refusal names the attempt to continue.
    assert!(
        error.to_string().contains("superseded by a later attempt"),
        "{error}"
    );
    assert!(error.to_string().contains("Regenerate attempt"), "{error}");
}

#[tokio::test]
async fn following_the_refusal_to_the_child_cannot_fork_the_lineage() {
    let f = Fixture::new();
    let chapter = f.chapter();
    let first = f.preview();
    let provider = ScriptedProvider::new();
    let GenerationOutcome::Completed(done) = f
        .manager()
        .run(&f.edition, first.id, &provider)
        .await
        .unwrap()
    else {
        panic!("expected completion");
    };

    // Crash window: the successor A exists, the predecessor's status write was lost.
    let build = |prior: &iriebook::utilities::chapter_operations::ChapterOperation,
                 attempt: u32| {
        iriebook::utilities::chapter_operations::ChapterOperation::translate(
            iriebook::utilities::chapter_operations::TranslationPlan {
                edition_id: prior.edition_id,
                chapter: prior.chapter,
                attempt,
                supersedes: Some(prior.id),
                model: prior.model.clone(),
                budget: prior.budget,
                inputs: prior.translation().unwrap().inputs.clone(),
                batches: prior.batches.clone(),
                estimator: prior.estimator.clone(),
                partition: prior.translation().unwrap().partition.clone(),
                knowledge_selector: None,
                knowledge_facts: None,
            },
            chrono::Utc::now(),
        )
        .unwrap()
    };
    let orphan = build(&done, done.attempt + 1);
    f.store().lease().unwrap().save_new(&orphan).unwrap();

    // Refused, and the predecessor's record now tells the truth instead of looking current.
    let error = f
        .manager()
        .regenerate(&f.edition, done.id, f.request(chapter))
        .map(|_| ())
        .unwrap_err();
    assert!(
        error.to_string().contains("superseded by a later attempt"),
        "{error}"
    );
    let healed = f.store().lease().unwrap().load(done.id).unwrap();
    assert_eq!(
        healed.status,
        iriebook::utilities::chapter_operations::OperationStatus::Superseded
    );

    // Following the advice to the child is legitimate and continues the line.
    let child = f
        .manager()
        .regenerate(&f.edition, orphan.id, f.request(chapter))
        .unwrap();
    let grandchild = match child {
        GenerationPreview::Planned { operation, .. } => operation,
        GenerationPreview::Refused(refusal) => panic!("unexpected refusal: {refusal:?}"),
    };
    assert_eq!(grandchild.attempt, 3);
    assert_eq!(grandchild.supersedes, Some(orphan.id));

    // And the predecessor can never be regenerated again: no fork, no duplicate number.
    assert!(
        f.manager()
            .regenerate(&f.edition, done.id, f.request(chapter))
            .is_err()
    );
    let stored = f.store().list().unwrap();
    let mut attempts: Vec<u32> = stored.iter().map(|operation| operation.attempt).collect();
    attempts.sort();
    assert_eq!(attempts, vec![1, 2, 3]);
    let live: Vec<_> = stored
        .iter()
        .filter(|operation| {
            operation.status != iriebook::utilities::chapter_operations::OperationStatus::Superseded
        })
        .collect();
    assert_eq!(live.len(), 1, "exactly one attempt may remain in play");
}

#[tokio::test]
async fn the_deterministic_connection_completes_a_run_without_a_network() {
    let f = Fixture::new();
    let operation = f.preview();
    let provider =
        iriebook::resource_access::translation_providers::DeterministicProvider::default();
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    let GenerationOutcome::Completed(done) = outcome else {
        panic!("the deterministic provider must complete structurally");
    };
    assert_eq!(done.completed_outputs().len(), done.batches.len());
}

#[test]
fn operations_listing_stays_readable_while_another_writer_holds_the_lease() {
    let f = Fixture::new();
    let operation = f.preview();
    let store = f.store();
    let lease = store.lease().unwrap();
    let planned = lease.load(operation.id).unwrap();
    lease
        .dispatch(&planned, 0, "sha256:abandoned", chrono::Utc::now())
        .unwrap();
    drop(lease);
    let _held = store.lease().unwrap();
    let listed = f.manager().operations(&f.edition).unwrap();
    assert!(listed.iter().any(|candidate| candidate.id == operation.id));
}

#[tokio::test]
async fn inspect_recovers_an_abandoned_marker_but_leaves_a_live_run_alone() {
    let f = Fixture::new();
    let operation = f.preview();
    let manager = Arc::new(f.manager());

    // A marker with no owner is what a crash leaves behind.
    let planned = f.store().lease().unwrap().load(operation.id).unwrap();
    f.store()
        .lease()
        .unwrap()
        .dispatch(&planned, 0, "sha256:abandoned", chrono::Utc::now())
        .unwrap();
    let recovered = manager.inspect(&f.edition, operation.id).unwrap();
    assert_eq!(recovered.unacknowledged_unknown(), vec![0]);

    // Now a live run owns the chapter: its marker is not evidence of a crash.
    let live = f.preview();
    let provider = Arc::new(HoldingProvider::default());
    let mut running = tokio::spawn({
        let manager = manager.clone();
        let provider = provider.clone();
        let edition = f.edition.clone();
        let id = live.id;
        async move { manager.run(&edition, id, &*provider).await }
    });
    await_dispatch(&mut running, &provider).await;
    let observed = manager.inspect(&f.edition, live.id).unwrap();
    assert!(
        observed.unacknowledged_unknown().is_empty(),
        "a dispatched batch under a live run must not read as an unknown outcome"
    );
    provider.release.add_permits(1);
    let _ = running.await.unwrap();
}

#[tokio::test]
async fn cancelling_a_chapter_owned_by_another_attempt_is_refused_rather_than_written() {
    let f = Fixture::new();
    let operation = f.preview();
    let manager = f.manager();
    // Something owns the chapter but has no handle for this operation, which is the only way
    // the busy-without-signal branch is reachable.
    let _held = f
        .locks
        .acquire(operation.edition_id, operation.chapter)
        .unwrap();

    let error = manager.cancel(&f.edition, operation.id).unwrap_err();
    assert!(error.to_string().contains("another attempt"), "{error}");

    let unchanged = f.store().lease().unwrap().load(operation.id).unwrap();
    assert_eq!(
        unchanged.status,
        OperationStatus::Planned,
        "a cancel that owns nothing must not write"
    );
}

#[tokio::test]
async fn a_run_sends_the_effort_the_plan_recorded_and_keeps_the_planned_spans() {
    use iriebook::utilities::chapter_operations::ReasoningEffort;

    let f = Fixture::new();
    let mut request = f.request(f.chapter());
    request.effort = ReasoningEffort::High;
    let GenerationPreview::Planned { operation, .. } =
        f.manager().preview(&f.edition, request).unwrap()
    else {
        panic!("expected a plan");
    };
    let spans_before: Vec<(u32, u32)> = operation
        .batches
        .iter()
        .map(|batch| batch.scope.as_source_passages().unwrap())
        .collect();

    // The connection's effort is nowhere on the run path: the record is the only source.
    let provider = ScriptedProvider::new();
    f.manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();

    let calls = provider.calls();
    assert!(!calls.is_empty());
    assert!(
        calls
            .iter()
            .all(|call| call.reasoning_effort == Some(ReasoningEffort::High)),
        "every request must carry the effort the plan was made under"
    );
    let after = f.store().lease().unwrap().load(operation.id).unwrap();
    assert_eq!(after.budget.reasoning_effort, ReasoningEffort::High);
    let spans_after: Vec<(u32, u32)> = after
        .batches
        .iter()
        .map(|batch| batch.scope.as_source_passages().unwrap())
        .collect();
    assert_eq!(
        spans_before, spans_after,
        "a resume must not re-derive batches from a different budget"
    );
}

#[tokio::test]
async fn regenerating_during_a_live_run_is_refused_without_touching_its_record() {
    let f = Fixture::new();
    let operation = f.preview();
    let manager = Arc::new(f.manager());
    let provider = Arc::new(HoldingProvider::default());

    let mut running = tokio::spawn({
        let manager = manager.clone();
        let provider = provider.clone();
        let edition = f.edition.clone();
        let id = operation.id;
        async move { manager.run(&edition, id, &*provider).await }
    });
    await_dispatch(&mut running, &provider).await;

    let error = manager
        .regenerate(&f.edition, operation.id, f.request(f.chapter()))
        .unwrap_err();
    assert!(
        error.to_string().contains("already being generated"),
        "{error}"
    );

    let during = f.store().lease().unwrap().load(operation.id).unwrap();
    assert!(
        during.unacknowledged_unknown().is_empty(),
        "regeneration must not declare a live request's outcome unknown"
    );
    assert!(
        matches!(
            during.batches[0].outcome,
            iriebook::utilities::chapter_operations::BatchOutcome::Dispatched { .. }
        ),
        "the live dispatch must still be in flight"
    );

    provider.release.add_permits(1);
    let outcome = running.await.unwrap().unwrap();
    assert!(
        !matches!(outcome, GenerationOutcome::AlreadyFinished(_)),
        "the live run must still settle on its own terms"
    );
}

#[test]
fn preview_freezes_active_knowledge_and_records_the_selector() {
    let f = Fixture::new();
    f.add_knowledge(KnowledgeKind::AuthorialVoice(Guidance {
        text: "Dry wit.".into(),
    }));
    let chapter = f.chapter();
    let preview = f.manager().preview(&f.edition, f.request(chapter)).unwrap();
    let (operation, summary) = match preview {
        GenerationPreview::Planned { operation, summary } => (operation, summary),
        GenerationPreview::Refused(refusal) => panic!("unexpected refusal: {refusal:?}"),
    };
    let knowledge = operation
        .translation()
        .unwrap()
        .knowledge_facts
        .expect("the plan used knowledge");
    assert_eq!(knowledge.guidance_entries, 1);
    assert_eq!(knowledge.active_terminology, 0);
    assert!(knowledge.allowance_tokens > 0);
    assert_eq!(summary.knowledge_reserve_tokens, knowledge.allowance_tokens);
    let batch = operation
        .batches
        .iter()
        .find(|batch| batch.knowledge.is_some())
        .unwrap();
    let text =
        EditorialStore::read_snapshot(&f.edition, batch.knowledge.as_ref().unwrap()).unwrap();
    let facts = batch
        .knowledge_facts
        .expect("facts must be frozen with the block");
    assert_eq!(
        facts.selected_tokens,
        iriebook::engines::translation::context_budget::estimate_tokens(&text)
    );
    assert!(facts.selected_tokens <= knowledge.allowance_tokens);
    let work = operation.translation().unwrap();
    let expected_selector = iriebook::engines::translation::knowledge_selection::selector_identity(
        iriebook::engines::translation::context_budget::ESTIMATOR,
    );
    assert_eq!(
        work.knowledge_selector.as_deref(),
        Some(expected_selector.as_str())
    );
    assert!(summary.knowledge_reserve_tokens > 0);
    let snapshot = work
        .inputs
        .knowledge
        .as_ref()
        .expect("active knowledge must be frozen");
    let frozen = EditorialStore::read_snapshot(&f.edition, snapshot).unwrap();
    let file: KnowledgeFile = serde_json::from_str(&frozen).unwrap();
    assert_eq!(file.active().count(), 1);
    // The record also says what was selected, not only where it came from.
    assert!(text.contains("Dry wit."));
}

#[tokio::test]
async fn a_run_renders_selected_knowledge_and_never_a_disabled_entry() {
    let f = Fixture::new();
    f.add_knowledge(KnowledgeKind::AuthorialVoice(Guidance {
        text: "Dry wit.".into(),
    }));
    f.add_knowledge(KnowledgeKind::Terminology(Terminology {
        source: "Paragraph".into(),
        preferred: "Secțiune".into(),
    }));
    let disabled = f.add_knowledge(KnowledgeKind::Terminology(Terminology {
        source: "AbsentWord".into(),
        preferred: "Nicăieri".into(),
    }));
    let file = f.knowledge().read(&f.edition).unwrap().unwrap();
    f.knowledge()
        .set_status(
            &f.edition,
            file.revision,
            disabled,
            KnowledgeStatus::Disabled,
        )
        .unwrap();

    let operation = f.preview();
    let provider = ScriptedProvider::new();
    f.manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    let calls = provider.calls();
    assert!(!calls.is_empty());
    let system = &calls[0].messages[0].content;
    assert!(system.contains("Dry wit."));
    assert!(system.contains("Secțiune"), "{system}");
    assert!(!system.contains("Nicăieri"), "{system}");
}

#[tokio::test]
async fn knowledge_edited_after_planning_does_not_change_that_run() {
    let f = Fixture::new();
    f.add_knowledge(KnowledgeKind::AuthorialVoice(Guidance {
        text: "First wording.".into(),
    }));
    let operation = f.preview();
    // Edited after the plan: the next attempt may see it, this one must not.
    f.add_knowledge(KnowledgeKind::AuthorialVoice(Guidance {
        text: "Second wording.".into(),
    }));

    let provider = ScriptedProvider::new();
    f.manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    let system = &provider.calls()[0].messages[0].content;
    assert!(system.contains("First wording."));
    assert!(!system.contains("Second wording."));
}

#[test]
fn guidance_that_exceeds_the_knowledge_allowance_refuses_before_persisting() {
    let f = Fixture::new();
    f.add_knowledge(KnowledgeKind::AuthorialVoice(Guidance {
        text: "x".repeat(200),
    }));
    let chapter = f.chapter();
    let preview = f
        .manager()
        .preview(
            &f.edition,
            f.request_with(
                chapter,
                ContextBudget {
                    context_window: 240,
                    reserved_output: 80,
                    safety_headroom: 20,
                    protocol_overhead: 10,
                },
            ),
        )
        .unwrap();
    match preview {
        GenerationPreview::Refused(refusal) => assert!(
            matches!(
                refusal.reason,
                iriebook::engines::translation::context_budget::RefusalReason::KnowledgeExceedsReserve { .. }
            ),
            "{refusal:?}"
        ),
        GenerationPreview::Planned { .. } => panic!("guidance must not be shortened silently"),
    }
    assert!(f.store().list().unwrap().is_empty());
}

#[test]
fn preview_discloses_omitted_and_not_applicable_terminology_from_the_plan() {
    let f = Fixture::new();
    f.add_knowledge(KnowledgeKind::AuthorialVoice(Guidance {
        text: "Dry wit.".into(),
    }));
    f.add_knowledge(KnowledgeKind::Terminology(Terminology {
        source: "Paragraph".into(),
        preferred: "Secțiune foarte lungă pentru a nu încăpea".into(),
    }));
    f.add_knowledge(KnowledgeKind::Terminology(Terminology {
        source: "text".into(),
        preferred: "Text foarte lung pentru a nu încăpea deloc".into(),
    }));
    f.add_knowledge(KnowledgeKind::Terminology(Terminology {
        source: "AbsentWord".into(),
        preferred: "Nicăieri".into(),
    }));
    let chapter = f.chapter();
    let preview = f
        .manager()
        .preview(
            &f.edition,
            f.request_with(
                chapter,
                ContextBudget {
                    context_window: 240,
                    reserved_output: 80,
                    safety_headroom: 20,
                    protocol_overhead: 10,
                },
            ),
        )
        .unwrap();
    let (operation, summary) = match preview {
        GenerationPreview::Planned { operation, summary } => (operation, summary),
        GenerationPreview::Refused(refusal) => panic!("unexpected refusal: {refusal:?}"),
    };
    let knowledge = operation
        .translation()
        .unwrap()
        .knowledge_facts
        .expect("the plan used knowledge");
    assert_eq!(knowledge.active_terminology, 3);
    assert_eq!(knowledge.allowance_tokens, summary.knowledge_reserve_tokens);
    // The first batch contains both real terms; the third occurs nowhere in the chapter.
    let facts = operation.batches[0]
        .knowledge_facts
        .expect("facts must be frozen with the plan");
    assert_eq!(facts.terminology_included, 0);
    assert_eq!(facts.terminology_omitted, 2);
    assert_eq!(facts.terminology_irrelevant, 1);
    assert!(facts.selected_tokens <= knowledge.allowance_tokens);
}

#[test]
fn a_record_without_knowledge_facts_still_loads_and_resumes() {
    let f = Fixture::new();
    f.add_knowledge(KnowledgeKind::AuthorialVoice(Guidance {
        text: "Dry wit.".into(),
    }));
    let operation = f.preview();
    // A record written before M4.3c carried the snapshot and selector but no facts.
    let mut json = serde_json::to_value(&operation).unwrap();
    assert!(json["work"]["knowledge_facts"].is_object());
    assert!(json["batches"][0]["knowledge_facts"].is_object());
    json["work"]
        .as_object_mut()
        .unwrap()
        .remove("knowledge_facts");
    for batch in json["batches"].as_array_mut().unwrap() {
        batch.as_object_mut().unwrap().remove("knowledge_facts");
    }
    let loaded: iriebook::utilities::chapter_operations::ChapterOperation =
        serde_json::from_value(json).unwrap();
    loaded.validate().unwrap();
    let work = loaded.translation().unwrap();
    assert!(work.knowledge_selector.is_some());
    assert!(work.knowledge_facts.is_none());
    assert!(
        loaded
            .batches
            .iter()
            .all(|batch| batch.knowledge_facts.is_none())
    );
    // The run reconstructs the work with the recorded (absent) facts, so nothing refuses.
    let current = iriebook::utilities::chapter_operations::OperationWork::TranslateChapter(
        iriebook::utilities::chapter_operations::TranslationWork {
            inputs: work.inputs.clone(),
            partition: work.partition.clone(),
            knowledge_selector: work.knowledge_selector.clone(),
            knowledge_facts: work.knowledge_facts,
        },
    );
    assert_eq!(
        loaded.resume_verdict(&current),
        iriebook::utilities::chapter_operations::ResumeVerdict::Matches
    );
}

#[tokio::test]
async fn regenerating_a_translation_ignores_an_assessment_record() {
    use iriebook::utilities::chapter_operations::{
        AssessmentInputs, AssessmentPlan, ChapterOperation, Partition, PlannedBatch,
    };

    let f = Fixture::new();
    let operation = f.preview();
    let work = operation.translation().unwrap();
    let manifest = TranslationStore::load_edition(&f.edition).unwrap().unwrap();
    // A synthetic shape the managers would never create: an assessment naming the translation
    // as its predecessor. The store can hold it, so the filter must still keep translation
    // history translation-only.
    let assessment = ChapterOperation::assess(
        AssessmentPlan {
            edition_id: manifest.edition_id,
            chapter: operation.chapter,
            attempt: 1,
            supersedes: Some(operation.id),
            model: ModelProvenance::new("fake", "deterministic/echo").unwrap(),
            budget: operation.budget,
            inputs: AssessmentInputs {
                source_manuscript: work.inputs.source_manuscript.clone(),
                chapter_source: work.inputs.chapter_source.clone(),
                translation: iriebook::utilities::editorial::SnapshotId::for_text(
                    "working translation",
                ),
                instructions: None,
                knowledge: None,
                source_language: "ro".into(),
                target_language: "en".into(),
                review_language: "en".into(),
            },
            batches: vec![PlannedBatch::planned(0, 0, 1, 100, 200).with_scope(
                iriebook::utilities::chapter_operations::BatchScope::paired_passages(0, 1),
            )],
            estimator: "utf8_bytes/3_round_up".into(),
            partition: Partition::new("blank_line_paragraphs/v1", "sha256:assess").unwrap(),
            knowledge_selector: None,
        },
        chrono::Utc::now(),
    )
    .unwrap();
    f.store().lease().unwrap().save_new(&assessment).unwrap();

    let preview = f
        .manager()
        .regenerate(&f.edition, operation.id, f.request(operation.chapter))
        .unwrap();
    let successor = match preview {
        GenerationPreview::Planned { operation, .. } => operation,
        GenerationPreview::Refused(refusal) => panic!("unexpected refusal: {refusal:?}"),
    };
    assert_eq!(successor.attempt, 2);
    // The assessment was neither treated as a successor nor superseded by this act.
    let settled = f.store().lease().unwrap().load(assessment.id).unwrap();
    assert_eq!(settled.status, OperationStatus::Planned);
    assert_eq!(settled.supersedes, Some(operation.id));
}
