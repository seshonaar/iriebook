//! Publication attempt lifecycle. The store owns the machine-local lock/active index; this
//! manager owns minting, confirmation gating, and terminal settlement.

use crate::{
    resource_access::publication_attempt_store::{
        PublicationAttemptLease, PublicationAttemptStore, PublicationAttemptStoreError,
    },
    utilities::{
        publication_attempt::{
            AttemptFailureReason, AttemptState, ConfirmationStatus, EbookPublicationAttempt,
            EbookPublicationAttemptId, PublicationAttemptOutcome, ReadinessConfirmation,
            confirmation_status,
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
    #[error("publication attempt {0} is interrupted; resume or abandon it")]
    Interrupted(EbookPublicationAttemptId),
    #[error("confirmation required before publication")]
    ConfirmationRequired,
    #[error("the confirmation does not match the current readiness")]
    Stale,
    #[error("publication attempt outcome does not match the attempt")]
    OutcomeMismatch,
    #[error("publication attempt store: {0}")]
    Store(String),
}

#[derive(Debug)]
pub struct PublicationAttemptSession {
    lease: Option<PublicationAttemptLease>,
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
    store: Arc<PublicationAttemptStore>,
}

impl Default for PublicationAttemptManager {
    fn default() -> Self {
        Self::new(Arc::new(PublicationAttemptStore::default()))
    }
}

impl PublicationAttemptManager {
    pub fn new(store: Arc<PublicationAttemptStore>) -> Self {
        Self { store }
    }

    /// Gate and mint one attempt. Missing/Stale persist nothing. ReadinessUnavailable is allowed
    /// with typed provenance; a live lock or stored active attempt returns a typed refusal.
    pub fn begin(
        &self,
        book_path: &Path,
        edition_id: EditionId,
        request: PublicationOptions,
        confirmation: Option<&ReadinessConfirmation>,
        readiness: Option<&PublicationReadiness>,
    ) -> Result<PublicationAttemptSession, PublicationAttemptError> {
        let instance_key =
            PublicationAttemptStore::instance_key(book_path, edition_id).map_err(store_error)?;
        let lease =
            self.store
                .acquire(&instance_key)
                .map_err(
                    |error| match error.downcast_ref::<PublicationAttemptStoreError>() {
                        Some(PublicationAttemptStoreError::Busy) => {
                            PublicationAttemptError::AlreadyRunning
                        }
                        _ => store_error(error),
                    },
                )?;
        if let Some(active) = self.store.load_active(&instance_key).map_err(store_error)? {
            return Err(match active.state {
                AttemptState::Planned | AttemptState::Running => {
                    PublicationAttemptError::Interrupted(active.id)
                }
                _ => PublicationAttemptError::AlreadyRunning,
            });
        }

        let now = Utc::now();
        let mut attempt = EbookPublicationAttempt {
            id: EbookPublicationAttemptId::new(),
            edition_id,
            instance_key,
            request,
            state: AttemptState::Planned,
            confirmation: confirmation.cloned(),
            readiness_unavailable: readiness
                .is_none()
                .then(|| "readiness unavailable".to_owned()),
            created_at: now,
            updated_at: now,
        };
        let status = confirmation_status(confirmation, readiness, &attempt);
        match status {
            ConfirmationStatus::Missing => {
                return Err(PublicationAttemptError::ConfirmationRequired);
            }
            ConfirmationStatus::Stale { .. } => return Err(PublicationAttemptError::Stale),
            ConfirmationStatus::NotRequired
            | ConfirmationStatus::Matches
            | ConfirmationStatus::ReadinessUnavailable => {}
            ConfirmationStatus::Terminal | ConfirmationStatus::Abandoned => {
                return Err(PublicationAttemptError::AlreadyRunning);
            }
        }

        self.store.save(&attempt).map_err(store_error)?;
        self.store.set_active(&attempt).map_err(store_error)?;
        attempt.state = AttemptState::Running;
        attempt.updated_at = Utc::now();
        self.store.save(&attempt).map_err(store_error)?;

        Ok(PublicationAttemptSession {
            lease: Some(lease),
            attempt,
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
        session.attempt.state = if outcome.is_complete() {
            AttemptState::Succeeded
        } else {
            AttemptState::Failed {
                reason: outcome
                    .failure
                    .unwrap_or(AttemptFailureReason::ExecutionFailed),
            }
        };
        session.attempt.updated_at = Utc::now();
        self.store.save(&session.attempt).map_err(store_error)?;
        self.store
            .clear_active(&session.attempt.instance_key, session.attempt.id)
            .map_err(store_error)?;
        session.lease.take();
        Ok(outcome)
    }

    pub fn abandon(
        &self,
        mut session: PublicationAttemptSession,
    ) -> Result<(), PublicationAttemptError> {
        session.attempt.state = AttemptState::Abandoned;
        session.attempt.updated_at = Utc::now();
        self.store.save(&session.attempt).map_err(store_error)?;
        self.store
            .clear_active(&session.attempt.instance_key, session.attempt.id)
            .map_err(store_error)?;
        session.lease.take();
        Ok(())
    }

    pub fn load_active(
        &self,
        book_path: &Path,
        edition_id: EditionId,
    ) -> Result<Option<EbookPublicationAttempt>, PublicationAttemptError> {
        let instance_key =
            PublicationAttemptStore::instance_key(book_path, edition_id).map_err(store_error)?;
        self.store.load_active(&instance_key).map_err(store_error)
    }
}

fn store_error(error: impl Into<anyhow::Error>) -> PublicationAttemptError {
    PublicationAttemptError::Store(error.into().to_string())
}

#[cfg(test)]
#[path = "publication_attempt_tests.rs"]
mod tests;
