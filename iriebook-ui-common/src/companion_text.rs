//! Companion title/blurb presentation adapter.
//!
//! The service resolves the owner folder, opens one core companion context, composes the
//! translator-role provider only for an explicit generation, and maps typed core facts to the
//! desktop bindings. It never reads a target/source file or derives staleness itself.

use crate::edition_lineage::edition_folder;
use iriebook::{
    managers::companion_text::{
        CompanionGenerationOptions, CompanionTextError, CompanionTextManager,
    },
    resource_access::{
        companion_book_context::{CompanionContextError, LocalCompanionBookContext},
        companion_proposal_store::CompanionStoreError,
        companion_target::{CompanionSourceError, CompanionTargetError},
        source_locator::{SourceFolderLocator, SourceLocatorError, WorkspaceSourceFolderLocator},
        translation_connections::TranslationConnections,
        translation_providers::build,
    },
    utilities::{
        companion_apply::{
            CompanionApplyFailure, CompanionApplyRequest, CompanionApplyRequestFailureCode,
            CompanionSourceFailureCode, CompanionTargetIneligibleCode,
        },
        companion_generation::{
            CompanionFailure, CompanionProviderFailureKind, CompanionStoreFailureKind,
        },
        companion_proposal::{
            CompanionApplyIntent, CompanionProposalId, CompanionSourceIdentity,
            CompanionTarget as CoreCompanionTarget, CompanionTargetBaseline,
        },
        companion_text as core,
    },
};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{path::Path, sync::Arc};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CompanionTargetView {
    Title,
    Blurb,
}

impl From<CoreCompanionTarget> for CompanionTargetView {
    fn from(target: CoreCompanionTarget) -> Self {
        match target {
            CoreCompanionTarget::Title => Self::Title,
            CoreCompanionTarget::Blurb => Self::Blurb,
        }
    }
}

impl From<CompanionTargetView> for CoreCompanionTarget {
    fn from(target: CompanionTargetView) -> Self {
        match target {
            CompanionTargetView::Title => Self::Title,
            CompanionTargetView::Blurb => Self::Blurb,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CompanionApplyIntentView {
    Normal,
    RecoverLostAppend,
    OverwriteTarget,
}

impl From<CompanionApplyIntentView> for CompanionApplyIntent {
    fn from(intent: CompanionApplyIntentView) -> Self {
        match intent {
            CompanionApplyIntentView::Normal => Self::Normal,
            CompanionApplyIntentView::RecoverLostAppend => Self::RecoverLostAppend,
            CompanionApplyIntentView::OverwriteTarget => Self::OverwriteTarget,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompanionTargetBaselineView {
    Title { value: String },
    Blurb { bytes: Vec<u8>, sha256: String },
}

impl From<&CompanionTargetBaseline> for CompanionTargetBaselineView {
    fn from(baseline: &CompanionTargetBaseline) -> Self {
        match baseline {
            CompanionTargetBaseline::Title { value } => Self::Title {
                value: value.clone(),
            },
            CompanionTargetBaseline::Blurb { bytes, sha256 } => Self::Blurb {
                bytes: bytes.clone(),
                sha256: sha256.clone(),
            },
        }
    }
}

impl From<CompanionTargetBaselineView> for CompanionTargetBaseline {
    fn from(baseline: CompanionTargetBaselineView) -> Self {
        match baseline {
            CompanionTargetBaselineView::Title { value } => Self::Title { value },
            CompanionTargetBaselineView::Blurb { bytes, sha256 } => Self::Blurb { bytes, sha256 },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompanionSourceIdentityView {
    Original { source_id: String },
    Edition { edition_id: String },
}

impl From<CompanionSourceIdentity> for CompanionSourceIdentityView {
    fn from(identity: CompanionSourceIdentity) -> Self {
        match identity {
            CompanionSourceIdentity::Original { source_id } => Self::Original {
                source_id: source_id.to_string(),
            },
            CompanionSourceIdentity::Edition { edition_id } => Self::Edition {
                edition_id: edition_id.to_string(),
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CompanionFailureCodeView {
    InvalidBookPath,
    OwnerEditionMissing,
    OwnerManifestUnreadable,
    SourceIdentityMissing,
    SourceIdentityAmbiguous,
    SourceManifestConflict,
    SourceManifestUnreadable,
    SourceManifestUnparseable,
    SourceTraversalFailure,
    SourceMetadataMissing,
    SourceMetadataNotRegular,
    SourceTitleMissing,
    SourceTitleUnsupported,
    SourceBlurbMissing,
    SourceBlurbEmpty,
    SourceBlurbNotRegular,
    SourceIo,
    MetadataFileMissing,
    MetadataFileNotRegular,
    MetadataTitleMissing,
    MetadataTitleDuplicate,
    MetadataTitleUnsupported,
    BlurbNotRegular,
    EditionMismatch,
    SourceIdentityMismatch,
    TargetStale,
    TargetIo,
    TargetWrite,
    TranslatorConnectionMissing,
    TranslatorConnectionUnavailable,
    TranslatorConnectionInvalid,
    ProviderUnauthorized,
    ProviderRateLimited,
    ProviderTransport,
    ProviderInvalidResponse,
    ProviderUnsupported,
    ProviderUnknown,
    Timeout,
    CancelledBeforeDispatch,
    CancelledDuringProvider,
    Truncated,
    Incomplete,
    StructureViolation,
    InvalidContext,
    InvalidProposal,
    InvalidProposalId,
    InvalidTarget,
    StoreBusy,
    StoreMissing,
    StoreCorrupt,
    StoreImmutable,
    StoreAlreadyApplied,
    StoreOwnerEditionMismatch,
    StoreUnsupportedFormat,
    StoreIo,
    StoreInvalid,
    MissingConfirmation,
    IntentNotApplicable,
    AlreadyApplied,
    StaleSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct CompanionFailureView {
    pub code: CompanionFailureCodeView,
    pub target: Option<CompanionTargetView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum CompanionOwnerStateView {
    Ready { edition_id: String },
    Unavailable { code: CompanionFailureCodeView },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum CompanionTranslatorStateView {
    Ready {
        name: String,
        model: String,
        reasoning_effort: Option<String>,
    },
    Missing,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct CompanionTranslatorView {
    pub state: CompanionTranslatorStateView,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum CompanionTargetReadingStateView {
    Present {
        baseline: CompanionTargetBaselineView,
        /// UTF-8 display text. `None` means the bytes exist but are not renderable as text.
        text: Option<String>,
        byte_len: u32,
        is_utf8: bool,
    },
    MissingBlurb,
    Unavailable {
        code: CompanionFailureCodeView,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct CompanionTargetReadingView {
    pub target: CompanionTargetView,
    pub state: CompanionTargetReadingStateView,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct CompanionProposalCardView {
    pub key: String,
    pub id: String,
    pub target: CompanionTargetView,
    pub proposed_text: String,
    pub provider: String,
    pub model: String,
    pub source_language: String,
    pub target_language: String,
    pub review_language: String,
    pub created_at: String,
    pub source_stale: bool,
    pub target_stale: bool,
    pub target_equals_suggestion: bool,
    pub source_identity_matches: bool,
    pub applied: bool,
    pub application_id: Option<String>,
    pub applied_at: Option<String>,
    pub current_target: Option<CompanionTargetBaselineView>,
    /// True when the current target exists and can be shown as text. A false value still shows
    /// the proposal, but the surface must not offer an overwrite of unreadable bytes.
    pub target_is_utf8: bool,
    pub available: bool,
    pub source_error: Option<CompanionFailureCodeView>,
    pub target_error: Option<CompanionFailureCodeView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct CompanionTextView {
    pub revision: String,
    pub owner: CompanionOwnerStateView,
    pub source_identity: Option<CompanionSourceIdentityView>,
    pub source_language: Option<String>,
    pub target_language: Option<String>,
    pub title: CompanionTargetReadingView,
    pub blurb: CompanionTargetReadingView,
    pub proposals: Vec<CompanionProposalCardView>,
    pub store_issue: Option<CompanionFailureCodeView>,
    pub translator: CompanionTranslatorView,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct CompanionActionView {
    pub view: CompanionTextView,
    pub failure: Option<CompanionFailureView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CompanionApplyRequestView {
    pub proposal_id: String,
    pub intent: CompanionApplyIntentView,
    pub confirmed_target: Option<CompanionTargetBaselineView>,
}

pub struct CompanionTextService {
    connections: Arc<TranslationConnections>,
    locator: Arc<dyn SourceFolderLocator>,
}

impl CompanionTextService {
    pub fn new(
        connections: Arc<TranslationConnections>,
        locator: Arc<dyn SourceFolderLocator>,
    ) -> Self {
        Self {
            connections,
            locator,
        }
    }

    pub fn production(connections: Arc<TranslationConnections>) -> Self {
        Self::new(connections, Arc::new(WorkspaceSourceFolderLocator))
    }

    pub fn view(&self, book_path: &str, library_path: &str) -> CompanionTextView {
        let translator = self.translator_view();
        match self.open(book_path, library_path) {
            Ok(manager) => match manager.view() {
                Ok(view) => map_core_view(view, translator),
                Err(error) => unavailable_view(text_error_code(&error), translator),
            },
            Err(code) => unavailable_view(code, translator),
        }
    }

    pub async fn generate(
        &self,
        book_path: &str,
        library_path: &str,
        target: CompanionTargetView,
    ) -> CompanionActionView {
        let translator = self.translator_view();
        let manager = match self.open(book_path, library_path) {
            Ok(manager) => manager,
            Err(code) => {
                return CompanionActionView {
                    view: unavailable_view(code, translator),
                    failure: Some(failure(code, Some(target))),
                };
            }
        };

        let (provider, options) = match self.compose_provider() {
            Ok(provider) => provider,
            Err(code) => {
                return action_failure(&manager, translator, code, Some(target));
            }
        };
        match manager.generate(target.into(), provider, options).await {
            Ok(_) => CompanionActionView {
                view: refresh_view(&manager, translator),
                failure: None,
            },
            Err(error) => {
                action_failure(&manager, translator, text_error_code(&error), Some(target))
            }
        }
    }

    pub fn apply(
        &self,
        book_path: &str,
        library_path: &str,
        request: CompanionApplyRequestView,
    ) -> CompanionActionView {
        let translator = self.translator_view();
        let manager = match self.open(book_path, library_path) {
            Ok(manager) => manager,
            Err(code) => {
                return CompanionActionView {
                    view: unavailable_view(code, translator),
                    failure: Some(failure(code, None)),
                };
            }
        };
        let id = match CompanionProposalId::try_from(request.proposal_id.as_str()) {
            Ok(id) => id,
            Err(_) => {
                return action_failure(
                    &manager,
                    translator,
                    CompanionFailureCodeView::InvalidProposalId,
                    None,
                );
            }
        };
        let core_request = CompanionApplyRequest {
            proposal: id,
            intent: request.intent.into(),
            confirmed_pre_apply_target: request.confirmed_target.map(Into::into),
        };
        match manager.apply(core_request) {
            Ok(_) => CompanionActionView {
                view: refresh_view(&manager, translator),
                failure: None,
            },
            Err(error) => action_failure(&manager, translator, apply_error_code(&error), None),
        }
    }

    pub fn reject(
        &self,
        book_path: &str,
        library_path: &str,
        proposal_id: &str,
    ) -> CompanionActionView {
        let translator = self.translator_view();
        let manager = match self.open(book_path, library_path) {
            Ok(manager) => manager,
            Err(code) => {
                return CompanionActionView {
                    view: unavailable_view(code, translator),
                    failure: Some(failure(code, None)),
                };
            }
        };
        let id = match CompanionProposalId::try_from(proposal_id) {
            Ok(id) => id,
            Err(_) => {
                return action_failure(
                    &manager,
                    translator,
                    CompanionFailureCodeView::InvalidProposalId,
                    None,
                );
            }
        };
        match manager.reject(id) {
            Ok(()) => CompanionActionView {
                view: refresh_view(&manager, translator),
                failure: None,
            },
            Err(error) => action_failure(&manager, translator, apply_error_code(&error), None),
        }
    }

    fn open(
        &self,
        book_path: &str,
        library_path: &str,
    ) -> std::result::Result<CompanionTextManager, CompanionFailureCodeView> {
        let owner =
            edition_folder(book_path).map_err(|_| CompanionFailureCodeView::InvalidBookPath)?;
        let context =
            LocalCompanionBookContext::open(&owner, Path::new(library_path), self.locator.as_ref())
                .map_err(context_error_code)?;
        Ok(CompanionTextManager::new(context))
    }

    fn compose_provider(
        &self,
    ) -> std::result::Result<
        (
            Arc<dyn iriebook::resource_access::translation_provider::TranslationProvider>,
            CompanionGenerationOptions,
        ),
        CompanionFailureCodeView,
    > {
        let settings = self
            .connections
            .load()
            .map_err(|_| CompanionFailureCodeView::TranslatorConnectionUnavailable)?;
        let id = settings
            .roles
            .translator
            .ok_or(CompanionFailureCodeView::TranslatorConnectionMissing)?;
        let config = self
            .connections
            .compose(&settings, id)
            .map_err(|_| CompanionFailureCodeView::TranslatorConnectionUnavailable)?;
        let options = CompanionGenerationOptions {
            model: config.model.clone(),
            reasoning_effort: config.reasoning_effort,
        };
        let provider =
            build(config).map_err(|_| CompanionFailureCodeView::TranslatorConnectionInvalid)?;
        Ok((Arc::from(provider), options))
    }

    fn translator_view(&self) -> CompanionTranslatorView {
        let state = match self.connections.load() {
            Ok(settings) => match settings.roles.translator {
                None => CompanionTranslatorStateView::Missing,
                Some(id) => match settings.find(id) {
                    Some(connection) => CompanionTranslatorStateView::Ready {
                        name: connection.name.clone(),
                        model: connection.model.clone(),
                        reasoning_effort: connection
                            .reasoning_effort
                            .map(|effort| effort.as_str().into()),
                    },
                    None => CompanionTranslatorStateView::Unavailable,
                },
            },
            Err(_) => CompanionTranslatorStateView::Unavailable,
        };
        CompanionTranslatorView { state }
    }
}

fn refresh_view(
    manager: &CompanionTextManager,
    translator: CompanionTranslatorView,
) -> CompanionTextView {
    match manager.view() {
        Ok(view) => map_core_view(view, translator),
        Err(error) => unavailable_view(text_error_code(&error), translator),
    }
}

fn action_failure(
    manager: &CompanionTextManager,
    translator: CompanionTranslatorView,
    code: CompanionFailureCodeView,
    target: Option<CompanionTargetView>,
) -> CompanionActionView {
    CompanionActionView {
        view: refresh_view(manager, translator),
        failure: Some(failure(code, target)),
    }
}

fn failure(
    code: CompanionFailureCodeView,
    target: Option<CompanionTargetView>,
) -> CompanionFailureView {
    CompanionFailureView { code, target }
}

fn unavailable_view(
    code: CompanionFailureCodeView,
    translator: CompanionTranslatorView,
) -> CompanionTextView {
    CompanionTextView {
        revision: format!("unavailable:{code:?}"),
        owner: CompanionOwnerStateView::Unavailable { code },
        source_identity: None,
        source_language: None,
        target_language: None,
        title: CompanionTargetReadingView {
            target: CompanionTargetView::Title,
            state: CompanionTargetReadingStateView::Unavailable { code },
        },
        blurb: CompanionTargetReadingView {
            target: CompanionTargetView::Blurb,
            state: CompanionTargetReadingStateView::Unavailable { code },
        },
        proposals: Vec::new(),
        store_issue: None,
        translator,
    }
}

fn map_core_view(
    view: core::CompanionTextView,
    translator: CompanionTranslatorView,
) -> CompanionTextView {
    let title = map_reading(view.title);
    let blurb = map_reading(view.blurb);
    let proposals = view
        .proposals
        .into_iter()
        .map(|entry| map_card(entry, &title, &blurb))
        .collect();
    CompanionTextView {
        revision: view.revision,
        owner: CompanionOwnerStateView::Ready {
            edition_id: view.owner_edition.to_string(),
        },
        source_identity: Some(view.source_identity.into()),
        source_language: Some(view.source_language),
        target_language: Some(view.target_language),
        title,
        blurb,
        proposals,
        store_issue: view.store_issue.map(map_store_view_error),
        translator,
    }
}

fn map_reading(reading: core::CompanionTargetReading) -> CompanionTargetReadingView {
    let state = match reading.state {
        core::CompanionTargetReadingState::Present {
            baseline,
            text,
            byte_len,
            is_utf8,
        } => CompanionTargetReadingStateView::Present {
            baseline: (&baseline).into(),
            text,
            byte_len: u32::try_from(byte_len).unwrap_or(u32::MAX),
            is_utf8,
        },
        core::CompanionTargetReadingState::MissingBlurb => {
            CompanionTargetReadingStateView::MissingBlurb
        }
        core::CompanionTargetReadingState::Unavailable { error } => {
            CompanionTargetReadingStateView::Unavailable {
                code: target_view_error_code(error),
            }
        }
    };
    CompanionTargetReadingView {
        target: reading.target.into(),
        state,
    }
}

fn map_card(
    entry: core::CompanionProposalEntry,
    title: &CompanionTargetReadingView,
    blurb: &CompanionTargetReadingView,
) -> CompanionProposalCardView {
    let target = entry.proposal.target;
    let reading = match target {
        CoreCompanionTarget::Title => title,
        CoreCompanionTarget::Blurb => blurb,
    };
    let (current_target, target_is_utf8) = match &reading.state {
        CompanionTargetReadingStateView::Present {
            baseline, is_utf8, ..
        } => (Some(baseline.clone()), *is_utf8),
        CompanionTargetReadingStateView::MissingBlurb => (None, true),
        CompanionTargetReadingStateView::Unavailable { .. } => (None, false),
    };
    let view = entry.view;
    CompanionProposalCardView {
        key: entry.key,
        id: entry.proposal.id.to_string(),
        target: target.into(),
        proposed_text: entry.proposal.proposed_text,
        provider: entry.proposal.provenance.model.provider,
        model: entry.proposal.provenance.model.model,
        source_language: entry.proposal.provenance.source_language,
        target_language: entry.proposal.provenance.target_language,
        review_language: entry.proposal.provenance.review_language,
        created_at: entry.proposal.provenance.created_at.to_rfc3339(),
        source_stale: view.as_ref().is_some_and(|view| view.staleness.source),
        target_stale: view.as_ref().is_some_and(|view| view.staleness.target),
        target_equals_suggestion: view
            .as_ref()
            .is_some_and(|view| view.target_equals_suggestion),
        source_identity_matches: entry.source_identity_matches,
        applied: entry.application.is_some(),
        application_id: entry
            .application
            .as_ref()
            .map(|application| application.id.to_string()),
        applied_at: entry
            .application
            .as_ref()
            .map(|application| application.applied_at.to_rfc3339()),
        current_target,
        target_is_utf8,
        available: view.is_some(),
        source_error: entry.source_error.map(source_view_error_code),
        target_error: entry.target_error.map(target_view_error_code),
    }
}

fn context_error_code(error: CompanionContextError) -> CompanionFailureCodeView {
    use CompanionFailureCodeView::*;
    match error {
        CompanionContextError::OwnerEditionMissing => OwnerEditionMissing,
        CompanionContextError::OwnerManifestUnreadable { .. } => OwnerManifestUnreadable,
        CompanionContextError::Locator(error) => locator_error_code(error),
        CompanionContextError::Source(error) => source_error_code(&error),
        CompanionContextError::Target(error) => target_error_code(error),
        CompanionContextError::Store(error) => store_error_code(&error),
        CompanionContextError::OwnerScope(_) => EditionMismatch,
    }
}

fn locator_error_code(error: SourceLocatorError) -> CompanionFailureCodeView {
    use CompanionFailureCodeView::*;
    match error {
        SourceLocatorError::Missing { .. } => SourceIdentityMissing,
        SourceLocatorError::Ambiguous { .. } => SourceIdentityAmbiguous,
        SourceLocatorError::ConflictingManifests { .. } => SourceManifestConflict,
        SourceLocatorError::UnreadableManifest { .. } => SourceManifestUnreadable,
        SourceLocatorError::UnparseableManifest { .. } => SourceManifestUnparseable,
        SourceLocatorError::TraversalFailure { .. } => SourceTraversalFailure,
    }
}

fn text_error_code(error: &CompanionTextError) -> CompanionFailureCodeView {
    match error {
        CompanionTextError::Source(error) => source_error_code(error),
        CompanionTextError::Target(error) => target_error_code(error.clone()),
        CompanionTextError::Store(error) => store_error_code(error),
        CompanionTextError::Generation(error) => generation_error_code(error),
    }
}

fn source_error_code(error: &CompanionSourceError) -> CompanionFailureCodeView {
    match error {
        CompanionSourceError::Unavailable(code) => source_code(*code),
        CompanionSourceError::Io => CompanionFailureCodeView::SourceIo,
    }
}

fn source_code(code: CompanionSourceFailureCode) -> CompanionFailureCodeView {
    use CompanionFailureCodeView::*;
    match code {
        CompanionSourceFailureCode::SourceIdentityMissing => SourceIdentityMissing,
        CompanionSourceFailureCode::SourceIdentityAmbiguous => SourceIdentityAmbiguous,
        CompanionSourceFailureCode::SourceMetadataMissing => SourceMetadataMissing,
        CompanionSourceFailureCode::SourceMetadataNotRegular => SourceMetadataNotRegular,
        CompanionSourceFailureCode::SourceTitleMissing => SourceTitleMissing,
        CompanionSourceFailureCode::SourceTitleUnsupported => SourceTitleUnsupported,
        CompanionSourceFailureCode::SourceBlurbMissing => SourceBlurbMissing,
        CompanionSourceFailureCode::SourceBlurbEmpty => SourceBlurbEmpty,
        CompanionSourceFailureCode::SourceBlurbNotRegular => SourceBlurbNotRegular,
    }
}

fn target_error_code(error: CompanionTargetError) -> CompanionFailureCodeView {
    match error {
        CompanionTargetError::Ineligible(code) => target_ineligible_code(code),
        CompanionTargetError::EditionMismatch => CompanionFailureCodeView::EditionMismatch,
        CompanionTargetError::Stale => CompanionFailureCodeView::TargetStale,
        CompanionTargetError::Io(_) | CompanionTargetError::Write(_) => {
            CompanionFailureCodeView::TargetIo
        }
    }
}

fn target_ineligible_code(code: CompanionTargetIneligibleCode) -> CompanionFailureCodeView {
    use CompanionFailureCodeView::*;
    match code {
        CompanionTargetIneligibleCode::MetadataFileMissing => MetadataFileMissing,
        CompanionTargetIneligibleCode::MetadataFileNotRegular => MetadataFileNotRegular,
        CompanionTargetIneligibleCode::MetadataTitleMissing => MetadataTitleMissing,
        CompanionTargetIneligibleCode::MetadataTitleDuplicate => MetadataTitleDuplicate,
        CompanionTargetIneligibleCode::MetadataTitleUnsupported => MetadataTitleUnsupported,
        CompanionTargetIneligibleCode::BlurbNotRegular => BlurbNotRegular,
    }
}

fn target_view_error_code(error: core::CompanionTargetViewError) -> CompanionFailureCodeView {
    match error {
        core::CompanionTargetViewError::Ineligible { code } => target_ineligible_code(code),
        core::CompanionTargetViewError::EditionMismatch => {
            CompanionFailureCodeView::EditionMismatch
        }
        core::CompanionTargetViewError::Stale => CompanionFailureCodeView::TargetStale,
        core::CompanionTargetViewError::Io => CompanionFailureCodeView::TargetIo,
    }
}

fn source_view_error_code(error: core::CompanionSourceViewError) -> CompanionFailureCodeView {
    match error {
        core::CompanionSourceViewError::Unavailable { code } => source_code(code),
        core::CompanionSourceViewError::Io => CompanionFailureCodeView::SourceIo,
        core::CompanionSourceViewError::IdentityMismatch => {
            CompanionFailureCodeView::SourceIdentityMismatch
        }
    }
}

fn store_error_code(error: &CompanionStoreError) -> CompanionFailureCodeView {
    use CompanionFailureCodeView::*;
    match error {
        CompanionStoreError::Busy => StoreBusy,
        CompanionStoreError::Missing => StoreMissing,
        CompanionStoreError::Corrupt(_) => StoreCorrupt,
        CompanionStoreError::Immutable => StoreImmutable,
        CompanionStoreError::AlreadyApplied => StoreAlreadyApplied,
        CompanionStoreError::OwnerEditionMismatch => StoreOwnerEditionMismatch,
        CompanionStoreError::UnsupportedFormat(_) => StoreUnsupportedFormat,
        CompanionStoreError::Io(_) => StoreIo,
        CompanionStoreError::Invalid(_) => StoreInvalid,
    }
}

fn map_store_view_error(error: core::CompanionStoreViewError) -> CompanionFailureCodeView {
    use CompanionFailureCodeView::*;
    use core::CompanionStoreViewError as E;
    match error {
        E::Busy => StoreBusy,
        E::Missing => StoreMissing,
        E::Corrupt => StoreCorrupt,
        E::Immutable => StoreImmutable,
        E::AlreadyApplied => StoreAlreadyApplied,
        E::OwnerEditionMismatch => StoreOwnerEditionMismatch,
        E::UnsupportedFormat(_) => StoreUnsupportedFormat,
        E::Io => StoreIo,
        E::Invalid => StoreInvalid,
    }
}

fn generation_error_code(error: &CompanionFailure) -> CompanionFailureCodeView {
    use CompanionFailureCodeView::*;
    match error {
        CompanionFailure::Provider { kind, .. } => match kind {
            CompanionProviderFailureKind::Unauthorized => ProviderUnauthorized,
            CompanionProviderFailureKind::RateLimited => ProviderRateLimited,
            CompanionProviderFailureKind::Transport => ProviderTransport,
            CompanionProviderFailureKind::InvalidResponse => ProviderInvalidResponse,
            CompanionProviderFailureKind::Unsupported => ProviderUnsupported,
            CompanionProviderFailureKind::Unknown => ProviderUnknown,
        },
        CompanionFailure::Timeout => Timeout,
        CompanionFailure::Cancelled { stage } => match stage {
            iriebook::utilities::companion_generation::CompanionCancellationStage::BeforeDispatch => {
                CancelledBeforeDispatch
            }
            iriebook::utilities::companion_generation::CompanionCancellationStage::DuringProvider => {
                CancelledDuringProvider
            }
        },
        CompanionFailure::Truncated => Truncated,
        CompanionFailure::Incomplete => Incomplete,
        CompanionFailure::StructureViolation => StructureViolation,
        CompanionFailure::InvalidContext { .. } => InvalidContext,
        CompanionFailure::InvalidProposal { .. } => InvalidProposal,
        CompanionFailure::Store { kind } => store_failure_code(kind),
    }
}

fn apply_error_code(error: &CompanionApplyFailure) -> CompanionFailureCodeView {
    use CompanionFailureCodeView::*;
    match error {
        CompanionApplyFailure::StaleSource => StaleSource,
        CompanionApplyFailure::StaleTarget => TargetStale,
        CompanionApplyFailure::AlreadyApplied => AlreadyApplied,
        CompanionApplyFailure::InvalidApplyRequest { code } => match code {
            CompanionApplyRequestFailureCode::MissingConfirmation => MissingConfirmation,
            CompanionApplyRequestFailureCode::IntentNotApplicable => IntentNotApplicable,
            CompanionApplyRequestFailureCode::EditionMismatch => EditionMismatch,
            CompanionApplyRequestFailureCode::SourceIdentityMismatch => SourceIdentityMismatch,
        },
        CompanionApplyFailure::TargetIneligible { code } => target_ineligible_code(*code),
        CompanionApplyFailure::SourceUnavailable { code } => source_code(*code),
        CompanionApplyFailure::SourceIo => SourceIo,
        CompanionApplyFailure::TargetIo => TargetIo,
        CompanionApplyFailure::TargetWrite => TargetWrite,
        CompanionApplyFailure::Store { kind } => store_failure_code(kind),
        CompanionApplyFailure::InvalidProposal { .. } => InvalidProposal,
    }
}

fn store_failure_code(kind: &CompanionStoreFailureKind) -> CompanionFailureCodeView {
    use CompanionFailureCodeView::*;
    match kind {
        CompanionStoreFailureKind::Busy => StoreBusy,
        CompanionStoreFailureKind::Missing => StoreMissing,
        CompanionStoreFailureKind::Corrupt => StoreCorrupt,
        CompanionStoreFailureKind::Immutable => StoreImmutable,
        CompanionStoreFailureKind::AlreadyApplied => StoreAlreadyApplied,
        CompanionStoreFailureKind::OwnerEditionMismatch => StoreOwnerEditionMismatch,
        CompanionStoreFailureKind::UnsupportedFormat => StoreUnsupportedFormat,
        CompanionStoreFailureKind::Io => StoreIo,
        CompanionStoreFailureKind::Invalid => StoreInvalid,
    }
}

#[allow(dead_code)]
fn _assert_send_sync() {
    fn assert<T: Send + Sync>() {}
    assert::<CompanionTextService>();
}

#[cfg(test)]
#[path = "companion_text_tests.rs"]
mod tests;
