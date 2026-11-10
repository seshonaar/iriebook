//! Typed apply/reject outcomes for companion proposals.
//!
//! Generation failures and apply failures are deliberately separate: a provider/store failure
//! while proposing is not the same presentation branch as a stale target or an inapplicable
//! intent. The manager owns the mapping from resource errors into these domain-safe values.

use crate::utilities::{
    companion_generation::CompanionStoreFailureKind,
    companion_proposal::{
        CompanionApplyIntent, CompanionProposalId, CompanionTargetBaseline, CompanionViolation,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompanionApplyRequestFailureCode {
    MissingConfirmation,
    IntentNotApplicable,
    EditionMismatch,
}

/// Target-resource preconditions only. I/O and edition wiring are separate variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompanionTargetIneligibleCode {
    MetadataFileMissing,
    MetadataFileNotRegular,
    MetadataTitleMissing,
    MetadataTitleDuplicate,
    MetadataTitleUnsupported,
    BlurbNotRegular,
}

/// Why a core source read could not produce the proposal's source snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompanionSourceFailureCode {
    SourceEditionMissing,
    SourceMetadataMissing,
    SourceMetadataNotRegular,
    SourceTitleMissing,
    SourceTitleUnsupported,
    SourceBlurbMissing,
    SourceBlurbEmpty,
    SourceBlurbNotRegular,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanionApplyRequest {
    pub proposal: CompanionProposalId,
    pub intent: CompanionApplyIntent,
    pub confirmed_pre_apply_target: Option<CompanionTargetBaseline>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CompanionApplyFailure {
    #[error("companion source changed since the proposal was created")]
    StaleSource,
    #[error("companion target changed since the proposal was created")]
    StaleTarget,
    #[error("companion proposal already has an application record")]
    AlreadyApplied,
    #[error("companion apply request is invalid: {code:?}")]
    InvalidApplyRequest {
        code: CompanionApplyRequestFailureCode,
    },
    #[error("companion target is ineligible: {code:?}")]
    TargetIneligible { code: CompanionTargetIneligibleCode },
    #[error("companion source is unavailable: {code:?}")]
    SourceUnavailable { code: CompanionSourceFailureCode },
    #[error("companion source read failed")]
    SourceIo,
    #[error("companion target read failed")]
    TargetIo,
    #[error("companion target write failed")]
    TargetWrite,
    #[error("companion proposal store failed: {kind:?}")]
    Store { kind: CompanionStoreFailureKind },
    #[error("companion proposal is invalid: {code}")]
    InvalidProposal { code: CompanionViolation },
}

#[cfg(test)]
#[path = "companion_apply_tests.rs"]
mod tests;
