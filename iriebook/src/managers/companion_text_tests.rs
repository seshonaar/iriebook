use super::*;
use crate::{
    resource_access::{
        companion_book_context::{CompanionTextContext, LocalCompanionBookContext},
        companion_proposal_store::{
            CompanionApplicationGuard, CompanionProposalStore, CompanionStoreError,
        },
        companion_target::{
            CompanionSourceReader, CompanionTargetObservation, CompanionTargetResource, blurb_path,
            metadata_path,
        },
        source_locator::WorkspaceSourceFolderLocator,
        translation_provider::{
            FinishReason, ModelDescriptor, ProviderCapabilities, TranslationProvider,
            TranslationRequest, TranslationResponse,
        },
        translation_store::TranslationStore,
    },
    utilities::{
        companion_proposal::{
            CompanionApplyIntent, CompanionModelIdentity, CompanionPromptIdentity,
            CompanionProposal, CompanionProposalId, CompanionProvenance, CompanionSourceIdentity,
            CompanionSourceSnapshot, CompanionTarget, CompanionTargetBaseline,
        },
        companion_text::CompanionTargetReadingState,
        translation::{EditionId, EditionManifest, LanguageTag, SourceId},
    },
};
use async_trait::async_trait;
use chrono::Utc;
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};
use tempfile::TempDir;

#[derive(Debug)]
struct EmptyStore {
    edition: EditionId,
}

impl CompanionProposalStore for EmptyStore {
    fn publish_proposal(&self, _proposal: &CompanionProposal) -> Result<(), CompanionStoreError> {
        Ok(())
    }

    fn read_proposal(
        &self,
        _id: CompanionProposalId,
    ) -> Result<Option<CompanionProposal>, CompanionStoreError> {
        Ok(None)
    }

    fn list_proposals(&self) -> Result<Vec<CompanionProposal>, CompanionStoreError> {
        Ok(Vec::new())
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

    fn owner_edition(&self) -> Result<EditionId, CompanionStoreError> {
        Ok(self.edition)
    }

    fn acquire_application_guard(
        &self,
    ) -> Result<Box<dyn CompanionApplicationGuard + '_>, CompanionStoreError> {
        Err(CompanionStoreError::Io("not used by the port test".into()))
    }
}

#[derive(Debug)]
struct FixedTarget {
    target: CompanionTarget,
    edition: EditionId,
    baseline: CompanionTargetBaseline,
}

impl CompanionTargetResource for FixedTarget {
    fn target(&self) -> CompanionTarget {
        self.target
    }

    fn edition_id(&self) -> Result<EditionId, CompanionTargetError> {
        Ok(self.edition)
    }

    fn observe(&self) -> Result<CompanionTargetObservation, CompanionTargetError> {
        Ok(CompanionTargetObservation::Present(self.baseline.clone()))
    }

    fn write(
        &self,
        _expected: &CompanionTargetBaseline,
        _replacement: &CompanionTargetBaseline,
    ) -> Result<(), CompanionTargetError> {
        Err(CompanionTargetError::Stale)
    }
}

#[derive(Debug)]
struct FixedSource {
    identity: CompanionSourceIdentity,
    text: String,
}

impl CompanionSourceReader for FixedSource {
    fn source_identity(&self) -> CompanionSourceIdentity {
        self.identity
    }

    fn read_snapshot(
        &self,
        _target: CompanionTarget,
    ) -> Result<CompanionSourceSnapshot, CompanionSourceError> {
        Ok(CompanionSourceSnapshot::new(self.text.clone()))
    }
}

#[test]
fn manager_consumes_narrow_ports_without_a_local_workspace() {
    let edition = EditionId::new();
    let identity = CompanionSourceIdentity::Original {
        source_id: SourceId::new(),
    };
    let manager = CompanionTextManager::new(CompanionTextContext {
        owner_edition: edition,
        source_identity: identity,
        source_language: LanguageTag::parse("ro").unwrap(),
        target_language: LanguageTag::parse("en").unwrap(),
        store: Arc::new(EmptyStore { edition }),
        title_target: Arc::new(FixedTarget {
            target: CompanionTarget::Title,
            edition,
            baseline: CompanionTargetBaseline::from_text(CompanionTarget::Title, "Port title"),
        }),
        blurb_target: Arc::new(FixedTarget {
            target: CompanionTarget::Blurb,
            edition,
            baseline: CompanionTargetBaseline::from_text(CompanionTarget::Blurb, ""),
        }),
        source: Arc::new(FixedSource {
            identity,
            text: "Source title".into(),
        }),
    });

    let view = manager.view().unwrap();
    assert_eq!(view.owner_edition, edition);
    assert_eq!(view.source_identity, identity);
    assert!(matches!(
        view.title.state,
        CompanionTargetReadingState::Present { .. }
    ));
    assert!(view.proposals.is_empty());
    assert!(manager.store().list_proposals().unwrap().is_empty());
}

struct Fixture {
    _workspace: TempDir,
    owner: PathBuf,
    source: PathBuf,
    source_id: crate::utilities::translation::SourceId,
    manager: CompanionTextManager,
}

fn fixture(owner_title: Option<&str>, owner_blurb: Option<&str>, source_blurb: &str) -> Fixture {
    let workspace = TempDir::new().unwrap();
    let source = workspace.path().join("original");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("manuscript.md"), "# Original\n").unwrap();
    fs::write(metadata_path(&source), "title: Source title\n").unwrap();
    if !source_blurb.is_empty() {
        fs::write(blurb_path(&source), source_blurb).unwrap();
    }
    let project = TranslationStore::initialize_source(&source.join("manuscript.md")).unwrap();

    let owner = workspace.path().join("edition");
    fs::create_dir_all(&owner).unwrap();
    fs::write(owner.join("manuscript.md"), "# Edition\n").unwrap();
    let manifest = EditionManifest::new(project.source_id, "Edition", "ro", "en").unwrap();
    TranslationStore::create_edition(&owner, &manifest).unwrap();
    if let Some(title) = owner_title {
        fs::write(
            metadata_path(&owner),
            format!("title: {title}\nother: keep\n"),
        )
        .unwrap();
    }
    if let Some(blurb) = owner_blurb {
        fs::write(blurb_path(&owner), blurb).unwrap();
    }

    let context =
        LocalCompanionBookContext::open(&owner, workspace.path(), &WorkspaceSourceFolderLocator)
            .unwrap();
    Fixture {
        _workspace: workspace,
        owner,
        source,
        source_id: project.source_id,
        manager: CompanionTextManager::new(context),
    }
}

fn proposal(
    _fixture: &Fixture,
    target: CompanionTarget,
    source_identity: CompanionSourceIdentity,
    source_text: &str,
    target_text: &str,
    proposed: &str,
) -> CompanionProposal {
    let prompt = CompanionPromptIdentity {
        policy_version: 1,
        prompt_digest: "digest".into(),
        target,
        source_language: "ro".into(),
        target_language: "en".into(),
        review_language: "en".into(),
    };
    let provenance = CompanionProvenance {
        source_identity,
        source_language: "ro".into(),
        target_language: "en".into(),
        review_language: "en".into(),
        source: CompanionSourceSnapshot::new(source_text),
        target_baseline: CompanionTargetBaseline::from_text(target, target_text),
        prompt,
        model: CompanionModelIdentity {
            provider: "stub".into(),
            model: "local".into(),
        },
        reserved_output_tokens: 1024,
        reasoning_effort: None,
        created_at: Utc::now(),
    };
    CompanionProposal::new(CompanionProposalId::new(), target, provenance, proposed).unwrap()
}

fn publish(fixture: &Fixture, proposal: &CompanionProposal) {
    fixture.manager.store().publish_proposal(proposal).unwrap();
}

#[derive(Debug)]
struct CannedProvider {
    name: &'static str,
    response: String,
    calls: AtomicUsize,
}

impl CannedProvider {
    fn new(response: impl Into<String>) -> Self {
        Self {
            name: "stub",
            response: response.into(),
            calls: AtomicUsize::new(0),
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl TranslationProvider for CannedProvider {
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

    async fn list_models(
        &self,
    ) -> Result<Vec<ModelDescriptor>, crate::resource_access::translation_provider::ProviderError>
    {
        Ok(Vec::new())
    }

    async fn translate(
        &self,
        _request: TranslationRequest,
        _cancellation: crate::resource_access::translation_provider::CancellationSignal,
    ) -> Result<TranslationResponse, crate::resource_access::translation_provider::ProviderError>
    {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(TranslationResponse {
            text: self.response.clone(),
            usage: None,
            finish: FinishReason::Complete,
        })
    }
}

#[test]
fn view_presents_current_title_and_blurb_without_writes() {
    let fixture = fixture(Some("Edition title"), Some("Edition blurb"), "Source blurb");
    let before = fs::read(metadata_path(&fixture.owner)).unwrap();
    let view = fixture.manager.view().unwrap();

    match &view.title.state {
        CompanionTargetReadingState::Present { text, .. } => {
            assert_eq!(text.as_deref(), Some("Edition title"));
        }
        other => panic!("unexpected title state: {other:?}"),
    }
    match &view.blurb.state {
        CompanionTargetReadingState::Present { text, .. } => {
            assert_eq!(text.as_deref(), Some("Edition blurb"));
        }
        other => panic!("unexpected blurb state: {other:?}"),
    }
    assert_eq!(view.source_language, "ro");
    assert_eq!(view.target_language, "en");
    assert_eq!(
        view.source_identity,
        CompanionSourceIdentity::Original {
            source_id: fixture.source_id
        }
    );
    assert!(view.proposals.is_empty());
    assert_eq!(fs::read(metadata_path(&fixture.owner)).unwrap(), before);
    assert_eq!(fixture.manager.view().unwrap().revision, view.revision);
}

#[test]
fn view_distinguishes_missing_and_whitespace_target_blurbs() {
    let fixture = fixture(Some("Edition title"), None, "Source blurb");
    assert!(matches!(
        fixture.manager.view().unwrap().blurb.state,
        CompanionTargetReadingState::MissingBlurb
    ));

    fs::write(blurb_path(&fixture.owner), "  \n").unwrap();
    let view = fixture.manager.view().unwrap();
    match view.blurb.state {
        CompanionTargetReadingState::Present {
            text,
            is_utf8,
            byte_len,
            ..
        } => {
            assert_eq!(text.as_deref(), Some("  \n"));
            assert!(is_utf8);
            assert_eq!(byte_len, 3);
        }
        other => panic!("unexpected blurb state: {other:?}"),
    }
}

#[tokio::test]
async fn generation_is_one_explicit_dispatch_without_target_write() {
    let fixture = fixture(Some("Old"), None, "Source blurb");
    let before = fs::read(metadata_path(&fixture.owner)).unwrap();
    let provider = Arc::new(CannedProvider::new("Titlu"));
    let proposal = fixture
        .manager
        .generate(
            CompanionTarget::Title,
            provider.clone(),
            CompanionGenerationOptions {
                model: "local".into(),
                reasoning_effort: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(provider.calls(), 1);
    assert_eq!(fs::read(metadata_path(&fixture.owner)).unwrap(), before);
    assert_eq!(
        proposal.provenance.source_identity,
        CompanionSourceIdentity::Original {
            source_id: fixture.source_id
        }
    );
    assert_eq!(proposal.target, CompanionTarget::Title);
    assert_eq!(proposal.proposed_text, "Titlu");
    assert_eq!(proposal.provenance.model.provider, "stub");
    assert_eq!(proposal.provenance.model.model, "local");
    assert_eq!(proposal.provenance.reserved_output_tokens, 2048);
    assert_eq!(proposal.provenance.review_language, "en");

    let view = fixture.manager.view().unwrap();
    assert_eq!(view.proposals.len(), 1);
    assert!(view.proposals[0].available());
    assert_eq!(view.proposals[0].proposal.id, proposal.id);
    assert_eq!(
        view.proposals[0]
            .view
            .as_ref()
            .unwrap()
            .proposal
            .proposed_text,
        "Titlu"
    );
    assert!(view.proposals[0].application.is_none());
}

#[tokio::test]
async fn missing_title_and_empty_source_refuse_before_provider() {
    let missing_title = fixture(None, Some("Edition blurb"), "Source blurb");
    fs::write(metadata_path(&missing_title.owner), "other: keep\n").unwrap();
    let provider = Arc::new(CannedProvider::new("Titlu"));
    let error = missing_title
        .manager
        .generate(
            CompanionTarget::Title,
            provider.clone(),
            CompanionGenerationOptions {
                model: "local".into(),
                reasoning_effort: None,
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        CompanionTextError::Target(CompanionTargetError::Ineligible(
            crate::utilities::companion_apply::CompanionTargetIneligibleCode::MetadataTitleMissing
        ))
    ));
    assert_eq!(provider.calls(), 0);

    let empty_source = fixture(Some("Old"), None, " \n");
    let provider = Arc::new(CannedProvider::new("# Blurb\n\nTranslated"));
    let error = empty_source
        .manager
        .generate(
            CompanionTarget::Blurb,
            provider.clone(),
            CompanionGenerationOptions {
                model: "local".into(),
                reasoning_effort: None,
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        CompanionTextError::Source(CompanionSourceError::Unavailable(
            crate::utilities::companion_apply::CompanionSourceFailureCode::SourceBlurbEmpty
        ))
    ));
    assert_eq!(provider.calls(), 0);
}

#[tokio::test]
async fn first_blurb_generation_uses_empty_baseline_and_does_not_create_target() {
    let fixture = fixture(Some("Old"), None, "# Blurb\n\nSource text");
    let provider = Arc::new(CannedProvider::new("# Blurb\n\nTranslated text"));
    let proposal = fixture
        .manager
        .generate(
            CompanionTarget::Blurb,
            provider,
            CompanionGenerationOptions {
                model: "local".into(),
                reasoning_effort: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        proposal.provenance.target_baseline,
        CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "")
    );
    assert!(!blurb_path(&fixture.owner).exists());
    assert!(matches!(
        fixture.manager.view().unwrap().blurb.state,
        CompanionTargetReadingState::MissingBlurb
    ));
}

#[tokio::test]
async fn missing_source_blurb_is_a_named_refusal() {
    let fixture = fixture(Some("Old"), None, "");
    let provider = Arc::new(CannedProvider::new("# Blurb\n\nTranslated text"));
    let error = fixture
        .manager
        .generate(
            CompanionTarget::Blurb,
            provider.clone(),
            CompanionGenerationOptions {
                model: "local".into(),
                reasoning_effort: None,
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        CompanionTextError::Source(CompanionSourceError::Unavailable(
            crate::utilities::companion_apply::CompanionSourceFailureCode::SourceBlurbMissing
        ))
    ));
    assert_eq!(provider.calls(), 0);
}

#[test]
fn source_identity_mismatch_is_an_unavailable_card_fact() {
    let fixture = fixture(Some("Old"), Some("Edition blurb"), "Source blurb");
    let fixture_source = fixture.source.clone();
    let source_text = fs::read_to_string(metadata_path(&fixture_source)).unwrap();
    let source_text = source_text.strip_prefix("title: ").unwrap().trim();
    let mismatched = proposal(
        &fixture,
        CompanionTarget::Title,
        CompanionSourceIdentity::Edition {
            edition_id: crate::utilities::translation::EditionId::new(),
        },
        source_text,
        "Old",
        "Titlu",
    );
    publish(&fixture, &mismatched);

    let view = fixture.manager.view().unwrap();
    let entry = &view.proposals[0];
    assert!(!entry.source_identity_matches);
    assert!(!entry.available());
    assert!(entry.view.is_none());
    assert_eq!(
        entry.source_error,
        Some(CompanionSourceViewError::IdentityMismatch)
    );
    assert!(entry.key.len() > 1);
    assert_eq!(
        fixture
            .manager
            .apply(CompanionApplyRequest {
                proposal: mismatched.id,
                intent: CompanionApplyIntent::Normal,
                confirmed_pre_apply_target: None,
            })
            .unwrap_err(),
        CompanionApplyFailure::InvalidApplyRequest {
            code: crate::utilities::companion_apply::CompanionApplyRequestFailureCode::SourceIdentityMismatch,
        }
    );
}

#[tokio::test]
async fn applied_and_target_edited_states_are_derived_on_read() {
    let fixture = fixture(Some("Old"), None, "Source blurb");
    let provider = Arc::new(CannedProvider::new("Titlu"));
    let proposal = fixture
        .manager
        .generate(
            CompanionTarget::Title,
            provider,
            CompanionGenerationOptions {
                model: "local".into(),
                reasoning_effort: None,
            },
        )
        .await
        .unwrap();
    fixture
        .manager
        .apply(CompanionApplyRequest {
            proposal: proposal.id,
            intent: CompanionApplyIntent::Normal,
            confirmed_pre_apply_target: None,
        })
        .unwrap();

    let view = fixture.manager.view().unwrap();
    let entry = &view.proposals[0];
    assert!(entry.available());
    assert!(entry.application.is_some());
    assert!(!entry.view.as_ref().unwrap().staleness.target);

    fs::write(
        metadata_path(&fixture.owner),
        "title: Edited\nother: keep\n",
    )
    .unwrap();
    let view = fixture.manager.view().unwrap();
    let entry = &view.proposals[0];
    assert!(entry.application.is_some());
    assert!(entry.view.as_ref().unwrap().staleness.target);
    assert!(!entry.view.as_ref().unwrap().target_equals_suggestion);
}

#[test]
fn source_edit_moves_card_key_and_view_revision() {
    let fixture = fixture(Some("Old"), Some("Edition blurb"), "Source blurb");
    let proposal = proposal(
        &fixture,
        CompanionTarget::Title,
        CompanionSourceIdentity::Original {
            source_id: fixture.source_id,
        },
        "Source title",
        "Old",
        "Titlu",
    );
    publish(&fixture, &proposal);
    let before = fixture.manager.view().unwrap();
    assert!(!before.proposals[0].view.as_ref().unwrap().staleness.source);

    fs::write(metadata_path(&fixture.source), "title: Changed source\n").unwrap();
    let after = fixture.manager.view().unwrap();
    assert!(after.proposals[0].view.as_ref().unwrap().staleness.source);
    assert_ne!(after.proposals[0].key, before.proposals[0].key);
    assert_ne!(after.revision, before.revision);
}

#[test]
fn revision_changes_with_observed_facts_and_proposal_keys() {
    let fixture = fixture(Some("Old"), Some("Edition blurb"), "Source blurb");
    let first = fixture.manager.view().unwrap().revision;
    assert_eq!(fixture.manager.view().unwrap().revision, first);

    fs::write(
        metadata_path(&fixture.owner),
        "title: Changed\nother: keep\n",
    )
    .unwrap();
    let changed = fixture.manager.view().unwrap().revision;
    assert_ne!(changed, first);

    let proposal = proposal(
        &fixture,
        CompanionTarget::Title,
        CompanionSourceIdentity::Original {
            source_id: fixture.source_id,
        },
        "Source title",
        "Changed",
        "Titlu",
    );
    publish(&fixture, &proposal);
    assert_ne!(fixture.manager.view().unwrap().revision, changed);
}

#[test]
fn store_issue_keeps_current_texts_and_hides_the_list() {
    let fixture = fixture(Some("Edition title"), Some("Edition blurb"), "Source blurb");
    let proposals = fixture
        .owner
        .join(".iriebook/translation/companion/proposals");
    fs::create_dir_all(&proposals).unwrap();
    fs::write(proposals.join("bad.json"), "not json").unwrap();

    let view = fixture.manager.view().unwrap();
    assert_eq!(view.store_issue, Some(CompanionStoreViewError::Corrupt));
    assert!(view.proposals.is_empty());
    assert!(matches!(
        view.title.state,
        CompanionTargetReadingState::Present { .. }
    ));
    assert!(matches!(
        view.blurb.state,
        CompanionTargetReadingState::Present { .. }
    ));
}

#[test]
fn reject_is_view_local_and_leaves_the_proposal_listed() {
    let fixture = fixture(Some("Old"), Some("Edition blurb"), "Source blurb");
    let proposal = proposal(
        &fixture,
        CompanionTarget::Title,
        CompanionSourceIdentity::Original {
            source_id: fixture.source_id,
        },
        "Source title",
        "Old",
        "Titlu",
    );
    publish(&fixture, &proposal);
    let before = fs::read(metadata_path(&fixture.owner)).unwrap();
    fixture.manager.reject(proposal.id).unwrap();
    assert_eq!(fs::read(metadata_path(&fixture.owner)).unwrap(), before);
    assert_eq!(fixture.manager.view().unwrap().proposals.len(), 1);
}
