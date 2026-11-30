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
    translation::EditionId,
};
use serde::{Deserialize, Serialize};

/// The one owner-scope rule for companion apply and companion book-context composition.
///
/// The owner edition, the proposal/application store, and both target resources must name the
/// same non-nil edition. Reading the live edition ids stays with the resource adapters; this
/// value only decides whether the already-read ids agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompanionOwnerScope {
    pub owner: EditionId,
    pub store: EditionId,
    pub title_target: EditionId,
    pub blurb_target: EditionId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CompanionOwnerScopeError {
    #[error("companion owner, store and target editions do not agree")]
    EditionMismatch,
}

impl CompanionOwnerScope {
    pub fn verify(self) -> Result<(), CompanionOwnerScopeError> {
        if self.owner.is_nil()
            || self.store != self.owner
            || self.title_target != self.owner
            || self.blurb_target != self.owner
        {
            return Err(CompanionOwnerScopeError::EditionMismatch);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompanionApplyRequestFailureCode {
    MissingConfirmation,
    IntentNotApplicable,
    EditionMismatch,
    SourceIdentityMismatch,
}

/// Target-resource preconditions only. I/O and edition wiring are separate variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionTargetIneligibleCode {
    MetadataFileMissing,
    MetadataFileNotRegular,
    MetadataTitleMissing,
    MetadataTitleDuplicate,
    MetadataTitleUnsupported,
    BlurbNotRegular,
}

/// Why a core source read could not produce the proposal's source snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionSourceFailureCode {
    SourceIdentityMissing,
    SourceIdentityAmbiguous,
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
