//! Publication attempt lifecycle. The store owns the machine-local lock/active index; this
//! manager owns planning, attempt-bound confirmation, resume, and terminal settlement.

use crate::{
    resource_access::publication_attempt_store::{
        LocalPublicationAttemptStore, PublicationAttemptLease, PublicationAttemptStore,
        PublicationAttemptStoreError,
    },
    utilities::{
        publication_attempt::{
            AttemptFailureReason, AttemptReadiness, AttemptState, ConfirmationStatus,
            EbookPublicationAttempt, EbookPublicationAttemptId, PublicationAttemptOutcome,
            ReadinessConfirmation, ReadinessOpinion, ReadinessUnavailableReason,
            confirmation_required, confirmation_status,
        },
        publication_readiness::PublicationReadiness,
        translation::EditionId,
        types::PublicationOptions,
    },
};
use chrono::Utc;
use std::{path::Path, sync::Arc};

#[derive(Debug, thiserror::Error)]
pub enum PublicationAttemptError {
    #[error("another publication attempt is active")]
    AlreadyRunning,
    #[error("publication attempt {attempt} is interrupted during {phase:?}; resume or abandon it")]
    Interrupted {
        attempt: EbookPublicationAttemptId,
        phase: AttemptState,
    },
    #[error("confirmation required before publication")]
    ConfirmationRequired,
    #[error("the confirmation does not match the current readiness")]
    Stale,
    #[error("readiness changed between prepare and confirm")]
    ReadinessChanged {
        prepared: ReadinessOpinion,
        current: ReadinessOpinion,
    },
    #[error("confirmation belongs to attempt {confirmed}, not {attempt}")]
    ConfirmationMismatch {
        confirmed: EbookPublicationAttemptId,
        attempt: EbookPublicationAttemptId,
    },
    #[error("publication attempt outcome does not match the attempt")]
    OutcomeMismatch,
    #[error("publication outcome request does not match the attempt request")]
    RequestMismatch,
    #[error("no active publication attempt exists")]
    NoActiveAttempt,
    #[error("publication attempt {0} is not resumable")]
    NotResumable(EbookPublicationAttemptId),
    #[error("publication attempt {0} does not exist for this book")]
    AttemptNotFound(EbookPublicationAttemptId),
    #[error("readiness is unavailable and no typed reason was supplied")]
    ReadinessUnavailableReasonRequired,
    #[error(transparent)]
    Store(#[from] PublicationAttemptStoreError),
}

#[derive(Debug)]
pub struct PreparedAttempt {
    lease: Option<Box<dyn PublicationAttemptLease>>,
    attempt: EbookPublicationAttempt,
}

impl PreparedAttempt {
    pub fn id(&self) -> EbookPublicationAttemptId {
        self.attempt.id
    }

    pub fn attempt(&self) -> &EbookPublicationAttempt {
        &self.attempt
    }
}

#[derive(Debug)]
pub struct PublicationAttemptSession {
    lease: Option<Box<dyn PublicationAttemptLease>>,
    attempt: EbookPublicationAttempt,
}

impl PublicationAttemptSession {
    pub fn id(&self) -> EbookPublicationAttemptId {
        self.attempt.id
    }

    pub fn attempt(&self) -> &EbookPublicationAttempt {
        &self.attempt
    }
}

pub struct PublicationAttemptManager {
    store: Arc<dyn PublicationAttemptStore>,
}

impl PublicationAttemptManager {
    pub fn new(store: Arc<dyn PublicationAttemptStore>) -> Self {
        Self { store }
    }

    pub fn local_default() -> Result<Self, PublicationAttemptError> {
        Ok(Self::new(Arc::new(LocalPublicationAttemptStore::system()?)))
    }

    /// Two-phase start, phase one: mint/persist `Planned` and keep the lock. The caller can now
    /// show the warnings and create a confirmation bound to this exact attempt id.
    pub fn prepare(
        &self,
        book_path: &Path,
        edition_id: EditionId,
        request: PublicationOptions,
        readiness: Option<&PublicationReadiness>,
        unavailable_reason: Option<ReadinessUnavailableReason>,
    ) -> Result<PreparedAttempt, PublicationAttemptError> {
        self.store.ensure_outside_book(book_path)?;
        let instance_key = self.store.instance_key(book_path, edition_id)?;
        let lease = self.acquire(&instance_key)?;
        if let Some(active) = self.reconcile_active(&instance_key)? {
            return Err(match active.state {
                AttemptState::Planned | AttemptState::Running => {
                    PublicationAttemptError::Interrupted {
                        attempt: active.id,
                        phase: active.state,
                    }
                }
                _ => PublicationAttemptError::AlreadyRunning,
            });
        }

        let (readiness, unavailable_reason) =
            self.readiness_snapshot(readiness, unavailable_reason)?;
        let now = Utc::now();
        let attempt = EbookPublicationAttempt {
            id: EbookPublicationAttemptId::new(),
            edition_id,
            instance_key,
            request: request.normalized(),
            state: AttemptState::Planned,
            confirmation: None,
            readiness,
            readiness_unavailable: unavailable_reason,
            created_at: now,
            updated_at: now,
        };
        self.store.save(&attempt)?;
        self.store.set_active(&attempt)?;
        Ok(PreparedAttempt {
            lease: Some(lease),
            attempt,
        })
    }

    /// Two-phase start, phase two: verify the confirmation is bound to this prepared attempt,
    /// then transition to `Running`. A refusal closes the planned record and releases the slot.
    pub fn confirm(
        &self,
        mut prepared: PreparedAttempt,
        confirmation: Option<&ReadinessConfirmation>,
        readiness: Option<&PublicationReadiness>,
        unavailable_reason: Option<ReadinessUnavailableReason>,
    ) -> Result<PublicationAttemptSession, PublicationAttemptError> {
        let (readiness, unavailable_reason) =
            self.readiness_snapshot(readiness, unavailable_reason)?;
        let mut candidate = prepared.attempt.clone();
        candidate.readiness = readiness;
        candidate.readiness_unavailable = unavailable_reason;
        let prepared_opinion = prepared.attempt.readiness_opinion();
        let current_opinion = candidate.readiness_opinion();
        if prepared_opinion != current_opinion {
            self.close_prepared(&mut prepared, AttemptState::Abandoned)?;
            return Err(PublicationAttemptError::ReadinessChanged {
                prepared: prepared_opinion,
                current: current_opinion,
            });
        }
        let status = confirmation_status(confirmation, &candidate);
        match status {
            ConfirmationStatus::NotRequired
            | ConfirmationStatus::Matches
            | ConfirmationStatus::ReadinessUnavailable => {}
            ConfirmationStatus::Missing => {
                self.close_prepared(&mut prepared, AttemptState::Abandoned)?;
                return Err(PublicationAttemptError::ConfirmationRequired);
            }
            ConfirmationStatus::Stale { .. } => {
                self.close_prepared(&mut prepared, AttemptState::Abandoned)?;
                return Err(PublicationAttemptError::Stale);
            }
            ConfirmationStatus::WrongAttempt { confirmed, attempt } => {
                self.close_prepared(&mut prepared, AttemptState::Abandoned)?;
                return Err(PublicationAttemptError::ConfirmationMismatch { confirmed, attempt });
            }
            ConfirmationStatus::Terminal | ConfirmationStatus::Abandoned => {
                return Err(PublicationAttemptError::NotResumable(prepared.attempt.id));
            }
        }
        prepared.attempt = candidate;
        prepared.attempt.confirmation = confirmation.cloned();
        prepared.attempt.state = AttemptState::Running;
        prepared.attempt.updated_at = Utc::now();
        self.store.save(&prepared.attempt)?;
        Ok(PublicationAttemptSession {
            lease: prepared.lease.take(),
            attempt: prepared.attempt,
        })
    }

    /// One-phase convenience for warning-free/readiness-unavailable starts. Warning starts must
    /// use `prepare` + `confirm` so the confirmation can be bound to the minted attempt id.
    pub fn begin(
        &self,
        book_path: &Path,
        edition_id: EditionId,
        request: PublicationOptions,
        confirmation: Option<&ReadinessConfirmation>,
        readiness: Option<&PublicationReadiness>,
        unavailable_reason: Option<ReadinessUnavailableReason>,
    ) -> Result<PublicationAttemptSession, PublicationAttemptError> {
        let prepared = self.prepare(
            book_path,
            edition_id,
            request,
            readiness,
            unavailable_reason.clone(),
        )?;
        self.confirm(prepared, confirmation, readiness, unavailable_reason)
    }

    /// Retry the same attempt after an OS-lock release (crash or explicit interruption).
    /// Reuses the attempt id/request/confirmation and revalidates the attempt-bound confirmation.
    pub fn resume(
        &self,
        book_path: &Path,
        edition_id: EditionId,
        attempt_id: EbookPublicationAttemptId,
        readiness: Option<&PublicationReadiness>,
        unavailable_reason: Option<ReadinessUnavailableReason>,
    ) -> Result<PublicationAttemptSession, PublicationAttemptError> {
        self.store.ensure_outside_book(book_path)?;
        let instance_key = self.store.instance_key(book_path, edition_id)?;
        let lease = self.acquire(&instance_key)?;
        let attempt = self.load_attempt(&instance_key, attempt_id)?;
        if attempt.instance_key != instance_key || attempt.edition_id != edition_id {
            return Err(PublicationAttemptError::AttemptNotFound(attempt_id));
        }
        if self
            .store
            .load_active(&instance_key)?
            .is_some_and(|active| active.id != attempt_id)
        {
            return Err(PublicationAttemptError::AlreadyRunning);
        }
        if !matches!(
            attempt.state,
            AttemptState::Planned | AttemptState::Running | AttemptState::Failed { .. }
        ) {
            return Err(PublicationAttemptError::NotResumable(attempt_id));
        }
        let (readiness, unavailable_reason) =
            self.readiness_snapshot(readiness, unavailable_reason)?;
        let mut candidate = attempt;
        candidate.readiness = readiness;
        candidate.readiness_unavailable = unavailable_reason;
        match confirmation_status(candidate.confirmation.as_ref(), &candidate) {
            ConfirmationStatus::NotRequired
            | ConfirmationStatus::Matches
            | ConfirmationStatus::ReadinessUnavailable => {}
            ConfirmationStatus::Missing => {
                return Err(PublicationAttemptError::ConfirmationRequired);
            }
            ConfirmationStatus::Stale { .. } => return Err(PublicationAttemptError::Stale),
            ConfirmationStatus::WrongAttempt { confirmed, attempt } => {
                return Err(PublicationAttemptError::ConfirmationMismatch { confirmed, attempt });
            }
            ConfirmationStatus::Terminal | ConfirmationStatus::Abandoned => {
                return Err(PublicationAttemptError::NotResumable(attempt_id));
            }
        }
        candidate.state = AttemptState::Running;
        candidate.updated_at = Utc::now();
        self.store.save(&candidate)?;
        self.store.set_active(&candidate)?;
        Ok(PublicationAttemptSession {
            lease: Some(lease),
            attempt: candidate,
        })
    }

    pub fn finish(
        &self,
        mut session: PublicationAttemptSession,
        outcome: PublicationAttemptOutcome,
    ) -> Result<PublicationAttemptOutcome, PublicationAttemptError> {
        if outcome.attempt != session.attempt.id {
            return Err(PublicationAttemptError::OutcomeMismatch);
        }
        if outcome.requested.normalized() != session.attempt.request {
            return Err(PublicationAttemptError::RequestMismatch);
        }
        let failure = outcome
            .failure
            .or_else(|| (!outcome.is_complete()).then_some(AttemptFailureReason::PartialArtifacts));
        session.attempt.state = match failure {
            Some(reason) => AttemptState::Failed { reason },
            None if outcome.is_complete() => AttemptState::Succeeded,
            None => AttemptState::Failed {
                reason: AttemptFailureReason::PartialArtifacts,
            },
        };
        session.attempt.updated_at = Utc::now();
        self.store.save(&session.attempt)?;
        self.store
            .clear_active(&session.attempt.instance_key, session.attempt.id)?;
        session.lease.take();
        Ok(outcome)
    }

    /// Abandon an attempt by id, without needing a live session. Releases the active index and
    /// lock; the id remains terminal and cannot be resumed.
    pub fn abandon(
        &self,
        book_path: &Path,
        edition_id: EditionId,
        attempt_id: EbookPublicationAttemptId,
    ) -> Result<EbookPublicationAttempt, PublicationAttemptError> {
        self.store.ensure_outside_book(book_path)?;
        let instance_key = self.store.instance_key(book_path, edition_id)?;
        let lease = self.acquire(&instance_key)?;
        let mut attempt = self.load_attempt(&instance_key, attempt_id)?;
        if attempt.instance_key != instance_key || attempt.edition_id != edition_id {
            return Err(PublicationAttemptError::AttemptNotFound(attempt_id));
        }
        if !matches!(attempt.state, AttemptState::Planned | AttemptState::Running) {
            return Err(PublicationAttemptError::NotResumable(attempt_id));
        }
        if self
            .store
            .load_active(&instance_key)?
            .is_some_and(|active| active.id != attempt_id)
        {
            return Err(PublicationAttemptError::AlreadyRunning);
        }
        attempt.state = AttemptState::Abandoned;
        attempt.updated_at = Utc::now();
        self.store.save(&attempt)?;
        self.store.clear_active(&instance_key, attempt.id)?;
        drop(lease);
        Ok(attempt)
    }

    /// Close a live prepared attempt that has not reached `confirm`. This reuses the same
    /// `close_prepared` path as a refused confirm: persist `Abandoned`, clear the active index,
    /// and release the lease.
    pub fn abandon_prepared(
        &self,
        mut prepared: PreparedAttempt,
    ) -> Result<EbookPublicationAttempt, PublicationAttemptError> {
        self.close_prepared(&mut prepared, AttemptState::Abandoned)?;
        Ok(prepared.attempt)
    }

    pub fn abandon_session(
        &self,
        mut session: PublicationAttemptSession,
    ) -> Result<(), PublicationAttemptError> {
        let mut attempt = session.attempt;
        attempt.state = AttemptState::Abandoned;
        attempt.updated_at = Utc::now();
        self.store.save(&attempt)?;
        self.store.clear_active(&attempt.instance_key, attempt.id)?;
        session.lease.take();
        Ok(())
    }

    pub fn abandon_active(
        &self,
        book_path: &Path,
        edition_id: EditionId,
    ) -> Result<EbookPublicationAttempt, PublicationAttemptError> {
        let active = self
            .load_active(book_path, edition_id)?
            .ok_or(PublicationAttemptError::NoActiveAttempt)?;
        self.abandon(book_path, edition_id, active.id)
    }

    pub fn load_active(
        &self,
        book_path: &Path,
        edition_id: EditionId,
    ) -> Result<Option<EbookPublicationAttempt>, PublicationAttemptError> {
        let instance_key = self.store.instance_key(book_path, edition_id)?;
        self.store.load_active(&instance_key).map_err(Into::into)
    }

    fn readiness_snapshot(
        &self,
        readiness: Option<&PublicationReadiness>,
        unavailable_reason: Option<ReadinessUnavailableReason>,
    ) -> Result<
        (Option<AttemptReadiness>, Option<ReadinessUnavailableReason>),
        PublicationAttemptError,
    > {
        match readiness {
            Some(readiness) => Ok((
                Some(AttemptReadiness {
                    fingerprint: readiness.fingerprint.clone(),
                    requires_confirmation: confirmation_required(readiness),
                }),
                None,
            )),
            None => {
                let reason = unavailable_reason
                    .ok_or(PublicationAttemptError::ReadinessUnavailableReasonRequired)?;
                Ok((None, Some(reason)))
            }
        }
    }

    fn acquire(
        &self,
        instance_key: &str,
    ) -> Result<Box<dyn PublicationAttemptLease>, PublicationAttemptError> {
        self.store
            .acquire(instance_key)
            .map_err(|error| match error {
                PublicationAttemptStoreError::Busy => PublicationAttemptError::AlreadyRunning,
                other => PublicationAttemptError::Store(other),
            })
    }

    fn load_attempt(
        &self,
        instance_key: &str,
        attempt_id: EbookPublicationAttemptId,
    ) -> Result<EbookPublicationAttempt, PublicationAttemptError> {
        self.store
            .load_attempt(instance_key, attempt_id)
            .map_err(|error| match error {
                PublicationAttemptStoreError::Missing => {
                    PublicationAttemptError::AttemptNotFound(attempt_id)
                }
                other => PublicationAttemptError::Store(other),
            })
    }

    fn reconcile_active(
        &self,
        instance_key: &str,
    ) -> Result<Option<EbookPublicationAttempt>, PublicationAttemptError> {
        let Some(active) = self.store.load_active(instance_key)? else {
            return Ok(None);
        };
        if matches!(
            active.state,
            AttemptState::Succeeded | AttemptState::Failed { .. } | AttemptState::Abandoned
        ) {
            self.store.clear_active(instance_key, active.id)?;
            return Ok(None);
        }
        Ok(Some(active))
    }

    fn close_prepared(
        &self,
        prepared: &mut PreparedAttempt,
        state: AttemptState,
    ) -> Result<(), PublicationAttemptError> {
        prepared.attempt.state = state;
        prepared.attempt.updated_at = Utc::now();
        self.store.save(&prepared.attempt)?;
        self.store
            .clear_active(&prepared.attempt.instance_key, prepared.attempt.id)?;
        prepared.lease.take();
        Ok(())
    }
}

#[cfg(test)]
#[path = "publication_attempt_tests.rs"]
mod tests;
