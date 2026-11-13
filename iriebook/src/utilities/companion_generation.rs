//! Domain-safe companion generation inputs and failures.
//!
//! The prompt engine builds a request from typed values in `CompanionGenerationContext`.
//! The manager maps the resource-layer provider/store outcomes into `CompanionFailure`; no
//! wire/vendor/provider error type crosses into the prompt or proposal domain.

use crate::utilities::{
    chapter_operations::ReasoningEffort,
    companion_proposal::{
        CompanionModelIdentity, CompanionSourceIdentity, CompanionSourceSnapshot, CompanionTarget,
        CompanionTargetBaseline, CompanionViolation,
    },
};

/// One policy budget for both companion targets. The value is recorded in provenance; a
/// connection/model change never changes prompt identity.
pub const COMPANION_RESERVED_OUTPUT_TOKENS: u32 = 2048;

/// Everything needed to assemble one companion request and its durable provenance.
///
/// The manager supplies proposal identity and timestamps; this context deliberately does not
/// invent either. It also contains no endpoint, credential, or wire configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanionGenerationContext {
    pub source_identity: CompanionSourceIdentity,
    pub target: CompanionTarget,
    pub target_baseline: CompanionTargetBaseline,
    pub source: CompanionSourceSnapshot,
    pub source_language: String,
    pub target_language: String,
    pub review_language: String,
    pub policy_version: u32,
    pub model: CompanionModelIdentity,
    pub reserved_output_tokens: u32,
    pub reasoning_effort: Option<ReasoningEffort>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompanionContextFailureCode {
    InvalidSourceIdentity,
    EmptySource,
    InvalidSourceSnapshot,
    EmptyLanguage,
    UnsupportedPolicyVersion,
    InvalidProvider,
    InvalidModel,
    InvalidTargetBaseline,
    ZeroOutputBudget,
    ProviderMismatch,
}

impl CompanionGenerationContext {
    /// Validate everything the prompt layer is allowed to know. No provider is consulted.
    pub fn validate(&self) -> Result<(), CompanionContextFailureCode> {
        if self.source_identity.is_nil() {
            return Err(CompanionContextFailureCode::InvalidSourceIdentity);
        }
        if self.source.text.trim().is_empty() {
            return Err(CompanionContextFailureCode::EmptySource);
        }
        if self.source.validate().is_err() {
            return Err(CompanionContextFailureCode::InvalidSourceSnapshot);
        }
        if self.source_language.trim().is_empty()
            || self.target_language.trim().is_empty()
            || self.review_language.trim().is_empty()
        {
            return Err(CompanionContextFailureCode::EmptyLanguage);
        }
        if self.policy_version == 0 {
            return Err(CompanionContextFailureCode::UnsupportedPolicyVersion);
        }
        if !safe_label(&self.model.provider) {
            return Err(CompanionContextFailureCode::InvalidProvider);
        }
        if !safe_label(&self.model.model) {
            return Err(CompanionContextFailureCode::InvalidModel);
        }
        if self.target_baseline.target() != self.target || self.target_baseline.validate().is_err()
        {
            return Err(CompanionContextFailureCode::InvalidTargetBaseline);
        }
        if self.reserved_output_tokens == 0 {
            return Err(CompanionContextFailureCode::ZeroOutputBudget);
        }
        Ok(())
    }
}

fn safe_label(value: &str) -> bool {
    !value.trim().is_empty()
        && !value.contains("://")
        && value.len() <= 200
        && !value.chars().any(char::is_control)
}

/// Provider kinds safe to surface in the domain. Deliberately independent of the resource
/// layer's `ProviderErrorKind`; the manager performs the one-way mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompanionProviderFailureKind {
    Unauthorized,
    RateLimited,
    Transport,
    InvalidResponse,
    Unsupported,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompanionCancellationStage {
    BeforeDispatch,
    DuringProvider,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompanionStoreFailureKind {
    Busy,
    Missing,
    Corrupt,
    Immutable,
    AlreadyApplied,
    OwnerEditionMismatch,
    UnsupportedFormat,
    Io,
    Invalid,
}

/// Why a companion proposal could not be generated or published.
///
/// Every failure is distinct enough for M6.5 to choose an explicit affordance. No failure
/// publishes a proposal or writes a target.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CompanionFailure {
    #[error("companion provider failed ({kind:?}): {detail}")]
    Provider {
        kind: CompanionProviderFailureKind,
        /// Provider-contract-safe text. Presentation must keep it out of wire/credential paths.
        detail: String,
    },
    #[error("companion generation timed out")]
    Timeout,
    #[error("companion generation was cancelled at {stage:?}")]
    Cancelled { stage: CompanionCancellationStage },
    #[error("companion generation was truncated")]
    Truncated,
    #[error("companion generation was incomplete")]
    Incomplete,
    #[error("companion structure was not preserved")]
    StructureViolation,
    #[error("companion generation context is invalid: {code:?}")]
    InvalidContext { code: CompanionContextFailureCode },
    #[error("companion proposal is invalid: {code}")]
    InvalidProposal { code: CompanionViolation },
    #[error("companion proposal store failed: {kind:?}")]
    Store { kind: CompanionStoreFailureKind },
}

#[cfg(test)]
#[path = "companion_generation_tests.rs"]
mod tests;
