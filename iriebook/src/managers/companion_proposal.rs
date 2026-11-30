//! Companion proposal generation at the provider/store boundary.
//!
//! One dispatch, one prompt policy, one immutable proposal. The manager never writes a
//! target file and never retries or falls back to another model. Provider and store errors
//! are mapped into the domain-safe `CompanionFailure` vocabulary.

use crate::{
    engines::translation::companion_prompt::CompanionPromptPolicy,
    resource_access::{
        companion_proposal_store::{CompanionProposalStore, CompanionStoreError},
        translation_provider::{
            CancellationSignal, FinishReason, ProviderError, ProviderErrorKind, TranslationProvider,
        },
    },
    utilities::{
        companion_generation::{
            CompanionCancellationStage, CompanionContextFailureCode, CompanionFailure,
            CompanionGenerationContext, CompanionProviderFailureKind, CompanionStoreFailureKind,
        },
        companion_proposal::{
            CompanionProposal, CompanionProposalId, CompanionProvenance, CompanionViolation,
        },
    },
};
use chrono::Utc;
use std::sync::Arc;

pub struct CompanionProposalGenerator {
    provider: Arc<dyn TranslationProvider>,
    store: Arc<dyn CompanionProposalStore>,
}

impl CompanionProposalGenerator {
    pub fn new(
        provider: Arc<dyn TranslationProvider>,
        store: Arc<dyn CompanionProposalStore>,
    ) -> Self {
        Self { provider, store }
    }

    /// Generate and publish exactly one immutable companion proposal.
    pub async fn generate(
        &self,
        context: CompanionGenerationContext,
        cancellation: CancellationSignal,
    ) -> Result<CompanionProposal, CompanionFailure> {
        if cancellation.is_cancelled() {
            return Err(CompanionFailure::Cancelled {
                stage: CompanionCancellationStage::BeforeDispatch,
            });
        }

        // The prompt engine owns context validation, so the manager cannot drift from it.
        let prompt = CompanionPromptPolicy::assemble(&context)?;
        if context.model.provider != self.provider.provider_name() {
            return Err(CompanionFailure::InvalidContext {
                code: CompanionContextFailureCode::ProviderMismatch,
            });
        }
        let response = self
            .provider
            .translate(prompt.request, cancellation)
            .await
            .map_err(map_provider_error)?;

        if response.finish == FinishReason::Truncated {
            return Err(CompanionFailure::Truncated);
        }
        if response.finish != FinishReason::Complete {
            return Err(CompanionFailure::Incomplete);
        }
        if response.text.trim().is_empty() {
            return Err(CompanionFailure::Incomplete);
        }

        let provenance = CompanionProvenance {
            source_identity: context.source_identity,
            source_language: context.source_language,
            target_language: context.target_language,
            review_language: context.review_language,
            source: context.source,
            target_baseline: context.target_baseline,
            prompt: prompt.identity,
            model: context.model,
            reserved_output_tokens: context.reserved_output_tokens,
            reasoning_effort: context.reasoning_effort,
            created_at: Utc::now(),
        };
        let proposal = match CompanionProposal::new(
            CompanionProposalId::new(),
            context.target,
            provenance,
            response.text,
        ) {
            Ok(proposal) => proposal,
            Err(CompanionViolation::StructureViolation) => {
                return Err(CompanionFailure::StructureViolation);
            }
            Err(code) => return Err(CompanionFailure::InvalidProposal { code }),
        };
        self.store
            .publish_proposal(&proposal)
            .map_err(map_store_error)?;
        Ok(proposal)
    }
}

fn map_provider_error(error: ProviderError) -> CompanionFailure {
    let ProviderError { kind, detail } = error;
    match kind {
        ProviderErrorKind::Timeout => CompanionFailure::Timeout,
        ProviderErrorKind::Cancelled => CompanionFailure::Cancelled {
            stage: CompanionCancellationStage::DuringProvider,
        },
        ProviderErrorKind::Unauthorized => CompanionFailure::Provider {
            kind: CompanionProviderFailureKind::Unauthorized,
            detail,
        },
        ProviderErrorKind::RateLimited => CompanionFailure::Provider {
            kind: CompanionProviderFailureKind::RateLimited,
            detail,
        },
        ProviderErrorKind::Transport => CompanionFailure::Provider {
            kind: CompanionProviderFailureKind::Transport,
            detail,
        },
        ProviderErrorKind::InvalidResponse => CompanionFailure::Provider {
            kind: CompanionProviderFailureKind::InvalidResponse,
            detail,
        },
        ProviderErrorKind::Unsupported => CompanionFailure::Provider {
            kind: CompanionProviderFailureKind::Unsupported,
            detail,
        },
        ProviderErrorKind::Unknown => CompanionFailure::Provider {
            kind: CompanionProviderFailureKind::Unknown,
            detail,
        },
    }
}

fn map_store_error(error: CompanionStoreError) -> CompanionFailure {
    match error {
        CompanionStoreError::Busy => CompanionFailure::Store {
            kind: CompanionStoreFailureKind::Busy,
        },
        CompanionStoreError::Missing => CompanionFailure::Store {
            kind: CompanionStoreFailureKind::Missing,
        },
        CompanionStoreError::Corrupt(_) => CompanionFailure::Store {
            kind: CompanionStoreFailureKind::Corrupt,
        },
        CompanionStoreError::Immutable => CompanionFailure::Store {
            kind: CompanionStoreFailureKind::Immutable,
        },
        CompanionStoreError::AlreadyApplied => CompanionFailure::Store {
            kind: CompanionStoreFailureKind::AlreadyApplied,
        },
        CompanionStoreError::OwnerEditionMismatch => CompanionFailure::Store {
            kind: CompanionStoreFailureKind::OwnerEditionMismatch,
        },
        CompanionStoreError::Io(_) => CompanionFailure::Store {
            kind: CompanionStoreFailureKind::Io,
        },
        CompanionStoreError::Invalid(_) => CompanionFailure::Store {
            kind: CompanionStoreFailureKind::Invalid,
        },
        CompanionStoreError::UnsupportedFormat(version) => CompanionFailure::InvalidProposal {
            code: crate::utilities::companion_proposal::CompanionViolation::UnsupportedFormat(
                version,
            ),
        },
    }
}

#[cfg(test)]
#[path = "companion_proposal_tests.rs"]
mod tests;
