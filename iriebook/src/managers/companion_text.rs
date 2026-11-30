//! Companion-text use-case orchestration: one fresh view, one explicit generation, and
//! delegation of apply/reject to the existing guarded manager.
//!
//! This manager composes resources; it does not select equivalence, derive a second staleness
//! rule, write a target, or decide prompt prose.

use crate::{
    engines::translation::companion_prompt::COMPANION_PROMPT_POLICY_VERSION,
    managers::companion_apply::CompanionApplyManager,
    managers::companion_proposal::CompanionProposalGenerator,
    resource_access::{
        companion_book_context::CompanionTextContext,
        companion_proposal_store::CompanionStoreError,
        companion_target::{
            CompanionSourceError, CompanionTargetError, CompanionTargetObservation,
            CompanionTargetResource,
        },
        translation_provider::{CancellationSignal, TranslationProvider},
    },
    utilities::{
        chapter_operations::ReasoningEffort,
        companion_apply::{CompanionApplyFailure, CompanionApplyRequest},
        companion_generation::{
            COMPANION_RESERVED_OUTPUT_TOKENS, CompanionFailure, CompanionGenerationContext,
        },
        companion_proposal::{
            CompanionApplicationRecord, CompanionModelIdentity, CompanionProposal,
            CompanionProposalId, CompanionProposalView, CompanionTarget, CompanionTargetBaseline,
        },
        companion_text::{
            CompanionProposalEntry, CompanionSourceViewError, CompanionStoreViewError,
            CompanionTargetReading, CompanionTargetReadingState, CompanionTargetViewError,
            CompanionTextView,
        },
        hash::sha256_hex_bytes,
    },
};
use serde::Serialize;
use std::sync::Arc;

#[derive(Debug)]
pub struct CompanionTextManager {
    store: Arc<dyn crate::resource_access::companion_proposal_store::CompanionProposalStore>,
    title_target: Arc<dyn CompanionTargetResource>,
    blurb_target: Arc<dyn CompanionTargetResource>,
    source: Arc<dyn crate::resource_access::companion_target::CompanionSourceReader>,
    owner_edition: crate::utilities::translation::EditionId,
    source_identity: crate::utilities::companion_proposal::CompanionSourceIdentity,
    source_language: crate::utilities::translation::LanguageTag,
    target_language: crate::utilities::translation::LanguageTag,
    apply: CompanionApplyManager,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanionGenerationOptions {
    pub model: String,
    pub reasoning_effort: Option<ReasoningEffort>,
}

#[derive(Debug, thiserror::Error)]
pub enum CompanionTextError {
    #[error(transparent)]
    Source(#[from] CompanionSourceError),
    #[error(transparent)]
    Target(#[from] CompanionTargetError),
    #[error(transparent)]
    Store(#[from] CompanionStoreError),
    #[error(transparent)]
    Generation(#[from] CompanionFailure),
}

impl CompanionTextManager {
    pub fn new(context: CompanionTextContext) -> Self {
        let CompanionTextContext {
            owner_edition,
            source_identity,
            source_language,
            target_language,
            store,
            title_target,
            blurb_target,
            source,
        } = context;
        let apply = CompanionApplyManager::new(
            store.clone(),
            title_target.clone(),
            blurb_target.clone(),
            source.clone(),
            owner_edition,
        );
        Self {
            store,
            title_target,
            blurb_target,
            source,
            owner_edition,
            source_identity,
            source_language,
            target_language,
            apply,
        }
    }

    /// Narrow resource accessor for tests and handoffs; it does not expose a local context type.
    pub fn store(
        &self,
    ) -> Arc<dyn crate::resource_access::companion_proposal_store::CompanionProposalStore> {
        self.store.clone()
    }

    pub fn view(&self) -> Result<CompanionTextView, CompanionTextError> {
        let title = self.read_target(CompanionTarget::Title);
        let blurb = self.read_target(CompanionTarget::Blurb);
        let title_source = self.source.read_snapshot(CompanionTarget::Title);
        let blurb_source = self.source.read_snapshot(CompanionTarget::Blurb);

        let (proposals, mut store_issue) = match self.store.list_proposals() {
            Ok(proposals) => (proposals, None),
            Err(error) => (Vec::new(), Some(store_view_error(&error))),
        };
        let mut entries = Vec::with_capacity(proposals.len());
        for proposal in proposals {
            let mut applications = match self.store.read_applications(proposal.id) {
                Ok(applications) => applications,
                Err(error) => {
                    entries.clear();
                    store_issue = Some(store_view_error(&error));
                    break;
                }
            };
            if applications.len() > 1 {
                entries.clear();
                store_issue = Some(CompanionStoreViewError::Corrupt);
                break;
            }
            let application = applications.pop();
            let source_identity_matches =
                proposal.provenance.source_identity == self.source_identity;
            let source = match proposal.target {
                CompanionTarget::Title => &title_source,
                CompanionTarget::Blurb => &blurb_source,
            };
            let source_error = if !source_identity_matches {
                Some(CompanionSourceViewError::IdentityMismatch)
            } else {
                source.as_ref().err().map(source_view_error)
            };
            let target = match proposal.target {
                CompanionTarget::Title => &title,
                CompanionTarget::Blurb => &blurb,
            };
            let target_error = match &target.state {
                CompanionTargetReadingState::Unavailable { error } => Some(error.clone()),
                _ => None,
            };
            let view = match (source_identity_matches, source, target.apply_baseline()) {
                (true, Ok(source), Some(current_target)) => Some(CompanionProposalView::derive(
                    proposal.clone(),
                    &source.text,
                    &current_target,
                    application.clone(),
                )),
                _ => None,
            };
            let key = entry_key(
                &proposal,
                application.as_ref(),
                source_identity_matches,
                &source_error,
                &target_error,
                target.apply_baseline().as_ref(),
                source.as_ref().ok(),
            );
            entries.push(CompanionProposalEntry {
                proposal,
                application,
                view,
                source_identity_matches,
                source_error,
                target_error,
                key,
            });
        }

        let revision = revision(
            &title,
            &blurb,
            title_source
                .as_ref()
                .ok()
                .map(|source| source.sha256.as_str()),
            blurb_source
                .as_ref()
                .ok()
                .map(|source| source.sha256.as_str()),
            &entries,
        );
        Ok(CompanionTextView {
            owner_edition: self.owner_edition,
            source_identity: self.source_identity,
            source_language: self.source_language.as_str().into(),
            target_language: self.target_language.as_str().into(),
            title,
            blurb,
            proposals: entries,
            store_issue,
            revision,
        })
    }

    /// Build one generation context from fresh source/target reads and dispatch exactly once.
    pub async fn generate(
        &self,
        target: CompanionTarget,
        provider: Arc<dyn TranslationProvider>,
        options: CompanionGenerationOptions,
    ) -> Result<CompanionProposal, CompanionTextError> {
        let source = self.source.read_snapshot(target)?;
        let target_baseline = match self.target_resource(target).observe()? {
            CompanionTargetObservation::Present(baseline) => baseline,
            CompanionTargetObservation::MissingBlurb => {
                CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "")
            }
        };
        let model = CompanionModelIdentity {
            provider: provider.provider_name().into(),
            model: options.model,
        };
        let context = CompanionGenerationContext {
            source_identity: self.source_identity,
            target,
            target_baseline,
            source,
            source_language: self.source_language.as_str().into(),
            target_language: self.target_language.as_str().into(),
            review_language: self.target_language.as_str().into(),
            policy_version: COMPANION_PROMPT_POLICY_VERSION,
            model,
            reserved_output_tokens: COMPANION_RESERVED_OUTPUT_TOKENS,
            reasoning_effort: options.reasoning_effort,
        };
        let generator = CompanionProposalGenerator::new(provider, self.store.clone());
        Ok(generator
            .generate(context, CancellationSignal::new())
            .await?)
    }

    pub fn apply(
        &self,
        request: CompanionApplyRequest,
    ) -> Result<CompanionApplicationRecord, CompanionApplyFailure> {
        self.apply.apply(request)
    }

    pub fn reject(&self, proposal: CompanionProposalId) -> Result<(), CompanionApplyFailure> {
        self.apply.reject(proposal)
    }

    fn target_resource(&self, target: CompanionTarget) -> &Arc<dyn CompanionTargetResource> {
        match target {
            CompanionTarget::Title => &self.title_target,
            CompanionTarget::Blurb => &self.blurb_target,
        }
    }

    fn read_target(&self, target: CompanionTarget) -> CompanionTargetReading {
        let state = match self.target_resource(target).observe() {
            Ok(CompanionTargetObservation::Present(baseline)) => {
                let (text, byte_len) = match &baseline {
                    CompanionTargetBaseline::Title { value } => (Some(value.clone()), value.len()),
                    CompanionTargetBaseline::Blurb { bytes, .. } => {
                        (String::from_utf8(bytes.clone()).ok(), bytes.len())
                    }
                };
                let is_utf8 = text.is_some();
                CompanionTargetReadingState::Present {
                    baseline,
                    text,
                    byte_len,
                    is_utf8,
                }
            }
            Ok(CompanionTargetObservation::MissingBlurb) => {
                CompanionTargetReadingState::MissingBlurb
            }
            Err(error) => CompanionTargetReadingState::Unavailable {
                error: target_view_error(error),
            },
        };
        CompanionTargetReading { target, state }
    }
}

fn source_view_error(error: &CompanionSourceError) -> CompanionSourceViewError {
    match error {
        CompanionSourceError::Unavailable(code) => {
            CompanionSourceViewError::Unavailable { code: *code }
        }
        CompanionSourceError::Io => CompanionSourceViewError::Io,
    }
}

fn store_view_error(error: &CompanionStoreError) -> CompanionStoreViewError {
    match error {
        CompanionStoreError::Busy => CompanionStoreViewError::Busy,
        CompanionStoreError::Missing => CompanionStoreViewError::Missing,
        CompanionStoreError::Corrupt(_) => CompanionStoreViewError::Corrupt,
        CompanionStoreError::Immutable => CompanionStoreViewError::Immutable,
        CompanionStoreError::AlreadyApplied => CompanionStoreViewError::AlreadyApplied,
        CompanionStoreError::OwnerEditionMismatch => CompanionStoreViewError::OwnerEditionMismatch,
        CompanionStoreError::UnsupportedFormat(version) => {
            CompanionStoreViewError::UnsupportedFormat(*version)
        }
        CompanionStoreError::Io(_) => CompanionStoreViewError::Io,
        CompanionStoreError::Invalid(_) => CompanionStoreViewError::Invalid,
    }
}

fn target_view_error(error: CompanionTargetError) -> CompanionTargetViewError {
    match error {
        CompanionTargetError::Ineligible(code) => CompanionTargetViewError::Ineligible { code },
        CompanionTargetError::EditionMismatch => CompanionTargetViewError::EditionMismatch,
        CompanionTargetError::Stale => CompanionTargetViewError::Stale,
        CompanionTargetError::Io(_) | CompanionTargetError::Write(_) => {
            CompanionTargetViewError::Io
        }
    }
}

fn entry_key(
    proposal: &CompanionProposal,
    application: Option<&CompanionApplicationRecord>,
    source_identity_matches: bool,
    source_error: &Option<CompanionSourceViewError>,
    target_error: &Option<CompanionTargetViewError>,
    current_target: Option<&CompanionTargetBaseline>,
    current_source: Option<&crate::utilities::companion_proposal::CompanionSourceSnapshot>,
) -> String {
    #[derive(Serialize)]
    struct Material<'a> {
        proposal: &'a CompanionProposal,
        application: Option<&'a CompanionApplicationRecord>,
        source_identity_matches: bool,
        source_error: &'a Option<CompanionSourceViewError>,
        target_error: &'a Option<CompanionTargetViewError>,
        current_target: Option<&'a CompanionTargetBaseline>,
        current_source: Option<&'a crate::utilities::companion_proposal::CompanionSourceSnapshot>,
    }
    let material = Material {
        proposal,
        application,
        source_identity_matches,
        source_error,
        target_error,
        current_target,
        current_source,
    };
    sha256_hex_bytes(&serde_json::to_vec(&material).expect("companion entry key serializes"))
}

fn revision(
    title: &CompanionTargetReading,
    blurb: &CompanionTargetReading,
    title_source_sha256: Option<&str>,
    blurb_source_sha256: Option<&str>,
    entries: &[CompanionProposalEntry],
) -> String {
    #[derive(Serialize)]
    struct Material<'a> {
        title: &'a CompanionTargetReading,
        blurb: &'a CompanionTargetReading,
        title_source_sha256: Option<&'a str>,
        blurb_source_sha256: Option<&'a str>,
        keys: Vec<&'a str>,
    }
    let material = Material {
        title,
        blurb,
        title_source_sha256,
        blurb_source_sha256,
        keys: entries.iter().map(|entry| entry.key.as_str()).collect(),
    };
    sha256_hex_bytes(&serde_json::to_vec(&material).expect("companion revision serializes"))
}

#[cfg(test)]
#[path = "companion_text_tests.rs"]
mod tests;
