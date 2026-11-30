use super::*;
use crate::{
    engines::translation::companion_prompt::{
        COMPANION_PROMPT_POLICY_VERSION, CompanionPromptPolicy,
    },
    resource_access::{
        companion_proposal_store::{
            CompanionApplicationGuard, CompanionProposalStore, CompanionStoreError,
        },
        translation_provider::{
            CancellationSignal, FinishReason, MessageRole, ModelDescriptor, ProviderCapabilities,
            ProviderError, ProviderErrorKind, TranslationProvider, TranslationRequest,
            TranslationResponse,
        },
    },
    utilities::{
        chapter_operations::ReasoningEffort,
        companion_generation::{
            CompanionCancellationStage, CompanionContextFailureCode, CompanionFailure,
            CompanionGenerationContext, CompanionProviderFailureKind, CompanionStoreFailureKind,
        },
        companion_proposal::{
            CompanionModelIdentity, CompanionProposal, CompanionProposalId,
            CompanionSourceIdentity, CompanionSourceSnapshot, CompanionTarget,
            CompanionTargetBaseline,
        },
        hash::sha256_hex_bytes,
        translation::EditionId,
    },
};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::sync::Notify;

const SOURCE: &str = "# Capitol\n\nUn [link](https://example.com).\n\nNotă[^1].\n\n[^1]: text\n";
const TRANSLATED: &str = "# Chapter\n\nA [link](https://example.com).\n\nNote[^1].\n\n[^1]: text\n";

fn context() -> CompanionGenerationContext {
    CompanionGenerationContext {
        source_identity: CompanionSourceIdentity::Edition {
            edition_id: EditionId::new(),
        },
        target: CompanionTarget::Blurb,
        target_baseline: CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "Old blurb"),
        source: CompanionSourceSnapshot::new(SOURCE),
        source_language: "ro".into(),
        target_language: "en".into(),
        review_language: "en".into(),
        policy_version: COMPANION_PROMPT_POLICY_VERSION,
        model: CompanionModelIdentity {
            provider: "stub".into(),
            model: "local".into(),
        },
        reserved_output_tokens: 1024,
        reasoning_effort: Some(ReasoningEffort::Low),
    }
}

fn complete(text: impl Into<String>) -> TranslationResponse {
    TranslationResponse {
        text: text.into(),
        usage: None,
        finish: FinishReason::Complete,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StubMiss {
    request_digest: String,
    at: DateTime<Utc>,
}

#[derive(Debug)]
struct CannedStub {
    name: &'static str,
    replies: Mutex<HashMap<String, Result<TranslationResponse, ProviderError>>>,
    misses: Mutex<Vec<StubMiss>>,
    calls: AtomicUsize,
}

impl CannedStub {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            replies: Mutex::new(HashMap::new()),
            misses: Mutex::new(Vec::new()),
            calls: AtomicUsize::new(0),
        }
    }

    fn insert(
        &self,
        request: &TranslationRequest,
        reply: Result<TranslationResponse, ProviderError>,
    ) {
        self.replies
            .lock()
            .unwrap()
            .insert(canonical_request_digest(request), reply);
    }

    fn miss_log(&self) -> Vec<StubMiss> {
        self.misses.lock().unwrap().clone()
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl TranslationProvider for CannedStub {
    fn provider_name(&self) -> &'static str {
        self.name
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
        request: TranslationRequest,
        cancellation: CancellationSignal,
    ) -> Result<TranslationResponse, ProviderError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if cancellation.is_cancelled() {
            return Err(ProviderError::new(
                ProviderErrorKind::Cancelled,
                "cancelled before the stub could answer",
            ));
        }
        let digest = canonical_request_digest(&request);
        if let Some(reply) = self.replies.lock().unwrap().remove(&digest) {
            return reply;
        }
        self.misses.lock().unwrap().push(StubMiss {
            request_digest: digest,
            at: Utc::now(),
        });
        Err(ProviderError::unsupported(
            "no canned companion answer for this request digest",
        ))
    }
}

fn canonical_request_digest(request: &TranslationRequest) -> String {
    sha256_hex_bytes(&serde_json::to_vec(request).expect("request serializes"))
}

#[derive(Debug, Default)]
struct RecordingStore {
    proposals: Mutex<Vec<CompanionProposal>>,
    fail: Mutex<Option<CompanionStoreError>>,
}

impl RecordingStore {
    fn fail_with(&self, error: CompanionStoreError) {
        *self.fail.lock().unwrap() = Some(error);
    }

    fn published(&self) -> Vec<CompanionProposal> {
        self.proposals.lock().unwrap().clone()
    }
}

impl CompanionProposalStore for RecordingStore {
    fn publish_proposal(&self, proposal: &CompanionProposal) -> Result<(), CompanionStoreError> {
        if let Some(error) = self.fail.lock().unwrap().clone() {
            return Err(error);
        }
        proposal.validate()?;
        self.proposals.lock().unwrap().push(proposal.clone());
        Ok(())
    }

    fn read_proposal(
        &self,
        id: CompanionProposalId,
    ) -> Result<Option<CompanionProposal>, CompanionStoreError> {
        Ok(self
            .proposals
            .lock()
            .unwrap()
            .iter()
            .find(|proposal| proposal.id == id)
            .cloned())
    }

    fn list_proposals(&self) -> Result<Vec<CompanionProposal>, CompanionStoreError> {
        Ok(self.proposals.lock().unwrap().clone())
    }

    fn append_application(
        &self,
        _proposal: &CompanionProposal,
        _record: &crate::utilities::companion_proposal::CompanionApplicationRecord,
    ) -> Result<(), CompanionStoreError> {
        Ok(())
    }

    fn read_applications(
        &self,
        _proposal: CompanionProposalId,
    ) -> Result<
        Vec<crate::utilities::companion_proposal::CompanionApplicationRecord>,
        CompanionStoreError,
    > {
        Ok(Vec::new())
    }

    fn owner_edition(
        &self,
    ) -> Result<crate::utilities::translation::EditionId, CompanionStoreError> {
        Ok(crate::utilities::translation::EditionId::new())
    }

    fn acquire_application_guard(
        &self,
    ) -> Result<Box<dyn CompanionApplicationGuard + '_>, CompanionStoreError> {
        Err(CompanionStoreError::Io(
            "not used by generation tests".into(),
        ))
    }
}

fn generator(stub: Arc<CannedStub>, store: Arc<RecordingStore>) -> CompanionProposalGenerator {
    CompanionProposalGenerator::new(stub, store)
}

async fn generate_with_reply(
    reply: Result<TranslationResponse, ProviderError>,
) -> (
    Result<CompanionProposal, CompanionFailure>,
    Arc<CannedStub>,
    Arc<RecordingStore>,
) {
    let context = context();
    let prompt = CompanionPromptPolicy::assemble(&context).unwrap();
    let stub = Arc::new(CannedStub::new("stub"));
    stub.insert(&prompt.request, reply);
    let store = Arc::new(RecordingStore::default());
    let result = generator(stub.clone(), store.clone())
        .generate(context, CancellationSignal::new())
        .await;
    (result, stub, store)
}

#[tokio::test]
async fn success_publishes_one_immutable_proposal_with_identity_and_budget() {
    let context = context();
    let prompt = CompanionPromptPolicy::assemble(&context).unwrap();
    let stub = Arc::new(CannedStub::new("stub"));
    stub.insert(&prompt.request, Ok(complete(TRANSLATED)));
    let store = Arc::new(RecordingStore::default());
    let proposal = generator(stub.clone(), store.clone())
        .generate(context.clone(), CancellationSignal::new())
        .await
        .unwrap();

    assert_eq!(stub.calls(), 1);
    assert!(stub.miss_log().is_empty());
    assert_eq!(store.published(), vec![proposal.clone()]);
    assert_eq!(
        proposal.format_version,
        crate::utilities::companion_proposal::COMPANION_PROPOSAL_FORMAT_VERSION
    );
    assert_eq!(proposal.proposed_text, TRANSLATED);
    assert_eq!(proposal.provenance.prompt, prompt.identity);
    assert_eq!(proposal.provenance.model, context.model);
    assert_eq!(
        proposal.provenance.reserved_output_tokens,
        context.reserved_output_tokens
    );
    assert_eq!(
        proposal.provenance.reasoning_effort,
        context.reasoning_effort
    );
    assert_eq!(prompt.request.model, proposal.provenance.model.model);
    assert_eq!(
        prompt.request.reserved_output_tokens,
        proposal.provenance.reserved_output_tokens
    );
    assert_eq!(
        prompt.request.reasoning_effort,
        proposal.provenance.reasoning_effort
    );
    assert_eq!(proposal.provenance.model.provider, "stub");
    assert_eq!(proposal.provenance.target_baseline, context.target_baseline);

    let reassembled = CompanionGenerationContext {
        source_identity: proposal.provenance.source_identity,
        target: proposal.target,
        target_baseline: proposal.provenance.target_baseline.clone(),
        source: proposal.provenance.source.clone(),
        source_language: proposal.provenance.source_language.clone(),
        target_language: proposal.provenance.target_language.clone(),
        review_language: proposal.provenance.review_language.clone(),
        policy_version: proposal.provenance.prompt.policy_version,
        model: proposal.provenance.model.clone(),
        reserved_output_tokens: proposal.provenance.reserved_output_tokens,
        reasoning_effort: proposal.provenance.reasoning_effort,
    };
    assert_eq!(
        CompanionPromptPolicy::assemble(&reassembled)
            .unwrap()
            .identity,
        proposal.provenance.prompt
    );
}

#[tokio::test]
async fn stub_miss_is_logged_and_maps_to_provider_unsupported_without_a_proposal() {
    let context = context();
    let prompt = CompanionPromptPolicy::assemble(&context).unwrap();
    let stub = Arc::new(CannedStub::new("stub"));
    stub.insert(&prompt.request, Ok(complete(TRANSLATED)));

    let mut other = context.clone();
    other.source = CompanionSourceSnapshot::new("# Different\n\nA [link](https://example.com).\n");
    let other_prompt = CompanionPromptPolicy::assemble(&other).unwrap();
    let store = Arc::new(RecordingStore::default());
    let failure = generator(stub.clone(), store.clone())
        .generate(other, CancellationSignal::new())
        .await
        .unwrap_err();

    assert!(matches!(
        failure,
        CompanionFailure::Provider {
            kind: CompanionProviderFailureKind::Unsupported,
            ..
        }
    ));
    assert!(store.published().is_empty());
    let misses = stub.miss_log();
    assert_eq!(misses.len(), 1);
    assert_eq!(
        misses[0].request_digest,
        canonical_request_digest(&other_prompt.request)
    );
}

#[tokio::test]
async fn provider_error_is_typed_and_publishes_nothing() {
    let (result, _stub, store) = generate_with_reply(Err(ProviderError::new(
        ProviderErrorKind::Transport,
        "connection failed",
    )))
    .await;
    assert_eq!(
        result.unwrap_err(),
        CompanionFailure::Provider {
            kind: CompanionProviderFailureKind::Transport,
            detail: "connection failed".into(),
        }
    );
    assert!(store.published().is_empty());
}

#[tokio::test]
async fn truncation_and_incomplete_answers_publish_nothing() {
    let (result, _stub, store) = generate_with_reply(Ok(TranslationResponse {
        text: "partial".into(),
        usage: None,
        finish: FinishReason::Truncated,
    }))
    .await;
    assert_eq!(result.unwrap_err(), CompanionFailure::Truncated);
    assert!(store.published().is_empty());

    for response in [
        complete(""),
        complete("   \n\t"),
        TranslationResponse {
            text: SOURCE.into(),
            usage: None,
            finish: FinishReason::Filtered,
        },
        TranslationResponse {
            text: SOURCE.into(),
            usage: None,
            finish: FinishReason::Unknown("length".into()),
        },
    ] {
        let (result, _stub, store) = generate_with_reply(Ok(response)).await;
        assert_eq!(result.unwrap_err(), CompanionFailure::Incomplete);
        assert!(store.published().is_empty());
    }
}

#[tokio::test]
async fn nonempty_structure_mismatch_is_structure_violation() {
    let (result, _stub, store) = generate_with_reply(Ok(complete(
        "## Chapter\n\nA [link](https://example.com).\n\nNote[^1].\n\n[^1]: text\n",
    )))
    .await;
    assert_eq!(result.unwrap_err(), CompanionFailure::StructureViolation);
    assert!(store.published().is_empty());
}

#[tokio::test]
async fn empty_answer_is_incomplete_before_structure() {
    let (result, _stub, store) = generate_with_reply(Ok(complete("  "))).await;
    assert_eq!(result.unwrap_err(), CompanionFailure::Incomplete);
    assert!(store.published().is_empty());
}

#[tokio::test]
async fn timeout_is_distinct_and_publishes_nothing() {
    let (result, _stub, store) =
        generate_with_reply(Err(ProviderError::new(ProviderErrorKind::Timeout, "slow"))).await;
    assert_eq!(result.unwrap_err(), CompanionFailure::Timeout);
    assert!(store.published().is_empty());
}

#[tokio::test]
async fn provider_cancellation_is_during_provider_and_publishes_nothing() {
    let (result, _stub, store) = generate_with_reply(Err(ProviderError::new(
        ProviderErrorKind::Cancelled,
        "stopped",
    )))
    .await;
    assert_eq!(
        result.unwrap_err(),
        CompanionFailure::Cancelled {
            stage: CompanionCancellationStage::DuringProvider
        }
    );
    assert!(store.published().is_empty());
}

#[tokio::test]
async fn cancellation_before_dispatch_is_distinct_and_does_not_call_the_provider() {
    let stub = Arc::new(CannedStub::new("stub"));
    let store = Arc::new(RecordingStore::default());
    let cancellation = CancellationSignal::new();
    cancellation.cancel();
    let failure = generator(stub.clone(), store.clone())
        .generate(context(), cancellation)
        .await
        .unwrap_err();
    assert_eq!(
        failure,
        CompanionFailure::Cancelled {
            stage: CompanionCancellationStage::BeforeDispatch
        }
    );
    assert_eq!(stub.calls(), 0);
    assert!(store.published().is_empty());
}

#[tokio::test]
async fn invalid_context_is_typed_and_does_not_dispatch() {
    let stub = Arc::new(CannedStub::new("stub"));
    let store = Arc::new(RecordingStore::default());
    let mut invalid = context();
    invalid.target_baseline =
        CompanionTargetBaseline::from_text(CompanionTarget::Title, "Wrong kind");
    let failure = generator(stub.clone(), store.clone())
        .generate(invalid, CancellationSignal::new())
        .await
        .unwrap_err();
    assert_eq!(
        failure,
        CompanionFailure::InvalidContext {
            code: CompanionContextFailureCode::InvalidTargetBaseline
        }
    );
    assert_eq!(stub.calls(), 0);
    assert!(store.published().is_empty());
}

#[tokio::test]
async fn provider_label_mismatch_is_invalid_context_and_does_not_dispatch() {
    let stub = Arc::new(CannedStub::new("other-provider"));
    let store = Arc::new(RecordingStore::default());
    let failure = generator(stub.clone(), store.clone())
        .generate(context(), CancellationSignal::new())
        .await
        .unwrap_err();
    assert_eq!(
        failure,
        CompanionFailure::InvalidContext {
            code: CompanionContextFailureCode::ProviderMismatch
        }
    );
    assert_eq!(stub.calls(), 0);
    assert!(store.published().is_empty());
}

#[tokio::test]
async fn store_failure_is_typed_and_reports_no_success() {
    let context = context();
    let prompt = CompanionPromptPolicy::assemble(&context).unwrap();
    let stub = Arc::new(CannedStub::new("stub"));
    stub.insert(&prompt.request, Ok(complete(TRANSLATED)));
    let store = Arc::new(RecordingStore::default());
    store.fail_with(CompanionStoreError::Io("disk full".into()));
    let failure = generator(stub, store.clone())
        .generate(context, CancellationSignal::new())
        .await
        .unwrap_err();
    assert_eq!(
        failure,
        CompanionFailure::Store {
            kind: CompanionStoreFailureKind::Io
        }
    );
    assert!(store.published().is_empty());
}

struct BlockingProvider {
    started: Arc<Notify>,
}

#[async_trait]
impl TranslationProvider for BlockingProvider {
    fn provider_name(&self) -> &'static str {
        "stub"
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
        while !cancellation.is_cancelled() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        Err(ProviderError::new(
            ProviderErrorKind::Cancelled,
            "cancelled during provider call",
        ))
    }
}

#[tokio::test]
async fn cancellation_during_the_provider_call_stops_without_a_proposal() {
    let started = Arc::new(Notify::new());
    let provider = Arc::new(BlockingProvider {
        started: started.clone(),
    });
    let store = Arc::new(RecordingStore::default());
    let generator = CompanionProposalGenerator::new(provider, store.clone());
    let cancellation = CancellationSignal::new();
    let task = tokio::spawn({
        let cancellation = cancellation.clone();
        async move { generator.generate(context(), cancellation).await }
    });
    started.notified().await;
    cancellation.cancel();
    let failure = tokio::time::timeout(Duration::from_secs(2), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap_err();
    assert_eq!(
        failure,
        CompanionFailure::Cancelled {
            stage: CompanionCancellationStage::DuringProvider
        }
    );
    assert!(store.published().is_empty());
}

#[test]
fn request_digest_includes_message_roles_and_order() {
    let request = TranslationRequest {
        model: "local".into(),
        messages: vec![
            crate::resource_access::translation_provider::Message {
                role: MessageRole::System,
                content: "a".into(),
            },
            crate::resource_access::translation_provider::Message {
                role: MessageRole::User,
                content: "b".into(),
            },
        ],
        reserved_output_tokens: 1,
        reasoning_effort: None,
    };
    let first = canonical_request_digest(&request);
    let mut reordered = request.clone();
    reordered.messages.reverse();
    assert_ne!(first, canonical_request_digest(&reordered));

    let mut role_changed = request;
    role_changed.messages[0].role = MessageRole::User;
    assert_ne!(first, canonical_request_digest(&role_changed));
}
