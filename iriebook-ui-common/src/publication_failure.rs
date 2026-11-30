//! Typed attempt-failure mapping for the publication service.

use crate::publication_views::{
    PublicationFailureCodeView, PublicationFailureView, attempt_state_view,
};
use iriebook::{
    managers::publication_attempt::PublicationAttemptError,
    resource_access::publication_attempt_store::PublicationAttemptStoreError,
    utilities::publication_attempt::EbookPublicationAttemptId,
};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub(crate) fn failure(
    code: PublicationFailureCodeView,
    message: Option<String>,
) -> PublicationFailureView {
    PublicationFailureView { code, message }
}

pub(crate) fn canonical_book_path(value: &str) -> Result<PathBuf, PublicationFailureView> {
    Path::new(value).canonicalize().map_err(|error| {
        failure(
            PublicationFailureCodeView::InvalidBookPath,
            Some(error.to_string()),
        )
    })
}

pub(crate) fn parse_attempt_id(
    value: &str,
) -> Result<EbookPublicationAttemptId, PublicationFailureView> {
    let uuid = Uuid::parse_str(value).map_err(|_| {
        failure(
            PublicationFailureCodeView::InvalidAttemptId {
                value: value.to_owned(),
            },
            None,
        )
    })?;
    Ok(EbookPublicationAttemptId::from_uuid(uuid))
}

pub(crate) fn attempt_failure(error: PublicationAttemptError) -> PublicationFailureView {
    let message = Some(error.to_string());
    let code = match error {
        PublicationAttemptError::AlreadyRunning => PublicationFailureCodeView::AlreadyRunning,
        PublicationAttemptError::Interrupted { attempt, phase } => {
            PublicationFailureCodeView::Interrupted {
                attempt: attempt.to_string(),
                phase: attempt_state_view(phase),
            }
        }
        PublicationAttemptError::ConfirmationRequired => {
            PublicationFailureCodeView::ConfirmationRequired
        }
        PublicationAttemptError::Stale => PublicationFailureCodeView::ConfirmationStale,
        PublicationAttemptError::ReadinessChanged { .. } => {
            PublicationFailureCodeView::ReadinessChanged
        }
        PublicationAttemptError::ConfirmationMismatch { confirmed, attempt } => {
            PublicationFailureCodeView::ConfirmationMismatch {
                confirmed: confirmed.to_string(),
                attempt: attempt.to_string(),
            }
        }
        PublicationAttemptError::OutcomeMismatch
        | PublicationAttemptError::RequestMismatch
        | PublicationAttemptError::ReadinessUnavailableReasonRequired => {
            PublicationFailureCodeView::Internal
        }
        PublicationAttemptError::NoActiveAttempt => PublicationFailureCodeView::NoActiveAttempt,
        PublicationAttemptError::NotResumable(attempt) => {
            PublicationFailureCodeView::NotResumable {
                attempt_id: attempt.to_string(),
            }
        }
        PublicationAttemptError::AttemptNotFound(attempt) => {
            PublicationFailureCodeView::AttemptNotFound {
                attempt_id: attempt.to_string(),
            }
        }
        PublicationAttemptError::Store(error) => match error {
            PublicationAttemptStoreError::Busy => PublicationFailureCodeView::StoreBusy,
            PublicationAttemptStoreError::Missing => PublicationFailureCodeView::StoreMissing,
            PublicationAttemptStoreError::Corrupt(_) => PublicationFailureCodeView::StoreCorrupt,
            PublicationAttemptStoreError::UnsupportedLocation(_) => {
                PublicationFailureCodeView::AttemptStoreUnavailable
            }
            PublicationAttemptStoreError::ActiveMismatch | PublicationAttemptStoreError::Io(_) => {
                PublicationFailureCodeView::StoreIo
            }
        },
    };
    PublicationFailureView { code, message }
}
