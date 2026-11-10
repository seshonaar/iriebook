//! Apply or reject one immutable companion proposal.
//!
//! The manager owns the guarded transaction: source read, target read/check, write, read-back,
//! and append all happen under the same store guard. Resource errors are mapped to typed apply
//! outcomes; no raw path or I/O string reaches presentation.

use crate::{
    resource_access::{
        companion_proposal_store::{CompanionProposalStore, CompanionStoreError},
        companion_target::{
            CompanionSourceError, CompanionSourceReader, CompanionTargetError,
            CompanionTargetObservation, CompanionTargetResource,
        },
    },
    utilities::{
        companion_apply::{
            CompanionApplyFailure, CompanionApplyRequest, CompanionApplyRequestFailureCode,
        },
        companion_generation::CompanionStoreFailureKind,
        companion_proposal::{
            COMPANION_APPLICATION_FORMAT_VERSION, CompanionApplicationId,
            CompanionApplicationRecord, CompanionApplyIntent, CompanionProposalId,
            CompanionTargetBaseline, CompanionViolation, ProtectedStructure,
        },
        translation::EditionId,
    },
};
use chrono::Utc;
use std::sync::Arc;

#[derive(Debug)]
pub struct CompanionApplyManager {
    store: Arc<dyn CompanionProposalStore>,
    title_target: Arc<dyn CompanionTargetResource>,
    blurb_target: Arc<dyn CompanionTargetResource>,
    source: Arc<dyn CompanionSourceReader>,
    owner_edition: EditionId,
}

impl CompanionApplyManager {
    pub fn new(
        store: Arc<dyn CompanionProposalStore>,
        title_target: Arc<dyn CompanionTargetResource>,
        blurb_target: Arc<dyn CompanionTargetResource>,
        source: Arc<dyn CompanionSourceReader>,
        owner_edition: EditionId,
    ) -> Self {
        Self {
            store,
            title_target,
            blurb_target,
            source,
            owner_edition,
        }
    }

    pub fn apply(
        &self,
        request: CompanionApplyRequest,
    ) -> Result<CompanionApplicationRecord, CompanionApplyFailure> {
        if request.intent == CompanionApplyIntent::OverwriteTarget
            && request.confirmed_pre_apply_target.is_none()
        {
            return Err(CompanionApplyFailure::InvalidApplyRequest {
                code: CompanionApplyRequestFailureCode::MissingConfirmation,
            });
        }
        self.verify_owner_scope()?;

        let guard = self.store.acquire_application_guard().map_err(map_store)?;
        let proposal = guard
            .read_proposal(request.proposal)
            .map_err(map_store)?
            .ok_or(CompanionApplyFailure::Store {
                kind: CompanionStoreFailureKind::Missing,
            })?;
        if !guard
            .read_applications(proposal.id)
            .map_err(map_store)?
            .is_empty()
        {
            return Err(CompanionApplyFailure::AlreadyApplied);
        }

        let source_edition = self.source.source_edition();
        if source_edition != proposal.provenance.source_edition {
            return Err(CompanionApplyFailure::InvalidApplyRequest {
                code: CompanionApplyRequestFailureCode::EditionMismatch,
            });
        }
        let current_source = self
            .source
            .read_snapshot(proposal.target)
            .map_err(map_source)?;
        if current_source.sha256 != proposal.provenance.source.sha256 {
            return Err(CompanionApplyFailure::StaleSource);
        }

        let target = match proposal.target {
            crate::utilities::companion_proposal::CompanionTarget::Title => &self.title_target,
            crate::utilities::companion_proposal::CompanionTarget::Blurb => &self.blurb_target,
        };
        if target.target() != proposal.target {
            return Err(CompanionApplyFailure::InvalidApplyRequest {
                code: CompanionApplyRequestFailureCode::EditionMismatch,
            });
        }
        let current = match target.observe().map_err(map_target)? {
            CompanionTargetObservation::Present(baseline) => baseline,
            CompanionTargetObservation::MissingBlurb => {
                CompanionTargetBaseline::from_text(proposal.target, "")
            }
        };
        if current.target() != proposal.target {
            return Err(CompanionApplyFailure::InvalidProposal {
                code: CompanionViolation::TargetBaselineMismatch,
            });
        }

        let baseline = proposal.provenance.target_baseline.clone();
        let suggestion = proposal.proposed_target();
        let current_equals_baseline = current == baseline;
        let current_equals_suggestion = current == suggestion;

        let (write_target, record_intent, pre_apply_target) = match request.intent {
            CompanionApplyIntent::Normal => {
                if current_equals_baseline {
                    (true, CompanionApplyIntent::Normal, baseline.clone())
                } else if current_equals_suggestion {
                    (
                        false,
                        CompanionApplyIntent::RecoverLostAppend,
                        baseline.clone(),
                    )
                } else {
                    return Err(CompanionApplyFailure::StaleTarget);
                }
            }
            CompanionApplyIntent::RecoverLostAppend => {
                if current_equals_baseline {
                    return Err(CompanionApplyFailure::InvalidApplyRequest {
                        code: CompanionApplyRequestFailureCode::IntentNotApplicable,
                    });
                }
                if current_equals_suggestion {
                    (
                        false,
                        CompanionApplyIntent::RecoverLostAppend,
                        baseline.clone(),
                    )
                } else {
                    return Err(CompanionApplyFailure::StaleTarget);
                }
            }
            CompanionApplyIntent::OverwriteTarget => {
                let confirmed = request.confirmed_pre_apply_target.clone().ok_or(
                    CompanionApplyFailure::InvalidApplyRequest {
                        code: CompanionApplyRequestFailureCode::MissingConfirmation,
                    },
                )?;
                if confirmed.target() != proposal.target || confirmed != current {
                    return Err(CompanionApplyFailure::StaleTarget);
                }
                if current_equals_baseline || current_equals_suggestion {
                    return Err(CompanionApplyFailure::InvalidApplyRequest {
                        code: CompanionApplyRequestFailureCode::IntentNotApplicable,
                    });
                }
                (true, CompanionApplyIntent::OverwriteTarget, confirmed)
            }
        };

        if write_target {
            target.write(&current, &suggestion).map_err(map_target)?;
        }
        let applied = match target.observe().map_err(map_target)? {
            CompanionTargetObservation::Present(applied) => applied,
            CompanionTargetObservation::MissingBlurb => {
                return Err(CompanionApplyFailure::StaleTarget);
            }
        };
        if applied != suggestion {
            return Err(CompanionApplyFailure::StaleTarget);
        }

        let record = CompanionApplicationRecord {
            format_version: COMPANION_APPLICATION_FORMAT_VERSION,
            id: CompanionApplicationId::new(),
            proposal: proposal.id,
            intent: record_intent,
            pre_apply_target,
            applied_target: applied.clone(),
            applied_structure: ProtectedStructure::extract(&applied.text()),
            owner_edition: self.owner_edition,
            source: proposal.provenance.source.clone(),
            applied_at: Utc::now(),
        };
        guard
            .append_application(&proposal, &record)
            .map_err(map_store)?;
        Ok(record)
    }

    /// Rejection is deliberately view-local: validate that the proposal exists, then return.
    /// No target byte and no application/rejection record is written.
    pub fn reject(&self, proposal: CompanionProposalId) -> Result<(), CompanionApplyFailure> {
        self.verify_owner_scope()?;
        self.store
            .read_proposal(proposal)
            .map_err(map_store)?
            .ok_or(CompanionApplyFailure::Store {
                kind: CompanionStoreFailureKind::Missing,
            })?;
        Ok(())
    }

    fn verify_owner_scope(&self) -> Result<(), CompanionApplyFailure> {
        if self.owner_edition.is_nil() {
            return Err(CompanionApplyFailure::InvalidApplyRequest {
                code: CompanionApplyRequestFailureCode::EditionMismatch,
            });
        }
        let store_owner = self.store.owner_edition().map_err(map_store)?;
        if store_owner != self.owner_edition {
            return Err(CompanionApplyFailure::InvalidApplyRequest {
                code: CompanionApplyRequestFailureCode::EditionMismatch,
            });
        }
        for target in [&self.title_target, &self.blurb_target] {
            match target.edition_id().map_err(map_target)? {
                owner if owner == self.owner_edition => {}
                _ => {
                    return Err(CompanionApplyFailure::InvalidApplyRequest {
                        code: CompanionApplyRequestFailureCode::EditionMismatch,
                    });
                }
            }
        }
        Ok(())
    }
}

fn map_store(error: CompanionStoreError) -> CompanionApplyFailure {
    match error {
        CompanionStoreError::Busy => CompanionApplyFailure::Store {
            kind: CompanionStoreFailureKind::Busy,
        },
        CompanionStoreError::Missing => CompanionApplyFailure::Store {
            kind: CompanionStoreFailureKind::Missing,
        },
        CompanionStoreError::Corrupt(_) => CompanionApplyFailure::Store {
            kind: CompanionStoreFailureKind::Corrupt,
        },
        CompanionStoreError::UnsupportedFormat(version) => CompanionApplyFailure::InvalidProposal {
            code: CompanionViolation::UnsupportedFormat(version),
        },
        CompanionStoreError::Immutable => CompanionApplyFailure::Store {
            kind: CompanionStoreFailureKind::Immutable,
        },
        CompanionStoreError::AlreadyApplied => CompanionApplyFailure::AlreadyApplied,
        CompanionStoreError::OwnerEditionMismatch => CompanionApplyFailure::InvalidApplyRequest {
            code: CompanionApplyRequestFailureCode::EditionMismatch,
        },
        CompanionStoreError::Io(_) => CompanionApplyFailure::Store {
            kind: CompanionStoreFailureKind::Io,
        },
        CompanionStoreError::Invalid(_) => CompanionApplyFailure::Store {
            kind: CompanionStoreFailureKind::Invalid,
        },
    }
}

fn map_target(error: CompanionTargetError) -> CompanionApplyFailure {
    match error {
        CompanionTargetError::Ineligible(code) => CompanionApplyFailure::TargetIneligible { code },
        CompanionTargetError::EditionMismatch => CompanionApplyFailure::InvalidApplyRequest {
            code: CompanionApplyRequestFailureCode::EditionMismatch,
        },
        CompanionTargetError::Stale => CompanionApplyFailure::StaleTarget,
        CompanionTargetError::Io(_) => CompanionApplyFailure::TargetIo,
        CompanionTargetError::Write(_) => CompanionApplyFailure::TargetWrite,
    }
}

fn map_source(error: CompanionSourceError) -> CompanionApplyFailure {
    match error {
        CompanionSourceError::Unavailable(code) => {
            CompanionApplyFailure::SourceUnavailable { code }
        }
        CompanionSourceError::Io => CompanionApplyFailure::SourceIo,
    }
}

#[allow(dead_code)]
fn _assert_send_sync() {
    fn assert<T: Send + Sync>() {}
    assert::<CompanionApplyManager>();
}

#[cfg(test)]
#[path = "companion_apply_tests.rs"]
mod tests;
