//! Durable ebook-publication attempt and readiness-confirmation policy.
//!
//! This is workflow state for ebook generation, separate from editorial acceptance
//! (`publication_transition` / `adopt_published`).

use crate::utilities::{
    publication_language::PublicationLanguageSummary,
    publication_readiness::{
        PublicationReadiness, ReadinessFactCode, ReadinessFingerprint, ReadinessLimitation,
    },
    translation::EditionId,
    types::PublicationOptions,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EbookPublicationAttemptId(Uuid);

impl EbookPublicationAttemptId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn from_uuid(uuid: Uuid) -> Self {
        Self(uuid)
    }

    pub fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl Default for EbookPublicationAttemptId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for EbookPublicationAttemptId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttemptFailureReason {
    PartialArtifacts,
    Cancelled,
    ExecutionFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AttemptState {
    Planned,
    Running,
    Failed { reason: AttemptFailureReason },
    Succeeded,
    Abandoned,
}

impl AttemptState {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Planned | Self::Running)
    }

    pub fn is_terminal_success(self) -> bool {
        matches!(self, Self::Succeeded)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadinessConfirmation {
    pub attempt: EbookPublicationAttemptId,
    pub fingerprint: ReadinessFingerprint,
    pub confirmed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EbookPublicationAttempt {
    pub id: EbookPublicationAttemptId,
    pub edition_id: EditionId,
    /// Canonical local book instance key: path + edition id, not Git identity.
    pub instance_key: String,
    pub request: PublicationOptions,
    pub state: AttemptState,
    pub confirmation: Option<ReadinessConfirmation>,
    /// Present when the run is allowed to proceed without readiness.
    pub readiness_unavailable: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConfirmationStatus {
    NotRequired,
    Missing,
    Matches,
    Stale {
        confirmed: ReadinessFingerprint,
        current: ReadinessFingerprint,
    },
    Terminal,
    ReadinessUnavailable,
    Abandoned,
}

/// Warning facts are core policy; information-only facts never require confirmation.
pub fn fact_requires_confirmation(fact: ReadinessFactCode) -> bool {
    match fact {
        ReadinessFactCode::ChapterNotAccepted
        | ReadinessFactCode::EditedSinceAcceptance
        | ReadinessFactCode::UnresolvedSourceChange
        | ReadinessFactCode::StaleSourceCoverage
        | ReadinessFactCode::UnknownSourceCoverage
        | ReadinessFactCode::EmptyPublicationContent
        | ReadinessFactCode::GenericLanguageProfile
        | ReadinessFactCode::RetainedPendingDecision => true,
        ReadinessFactCode::AssessmentInfo => false,
    }
}

pub fn confirmation_required(readiness: &PublicationReadiness) -> bool {
    readiness
        .facts
        .iter()
        .copied()
        .any(fact_requires_confirmation)
}

/// Precedence: Terminal > Abandoned > ReadinessUnavailable > NotRequired/Missing/Stale/Matches.
pub fn confirmation_status(
    confirmation: Option<&ReadinessConfirmation>,
    readiness: Option<&PublicationReadiness>,
    attempt: &EbookPublicationAttempt,
) -> ConfirmationStatus {
    if attempt.state.is_terminal_success() {
        return ConfirmationStatus::Terminal;
    }
    if attempt.state == AttemptState::Abandoned {
        return ConfirmationStatus::Abandoned;
    }
    let Some(readiness) = readiness else {
        return ConfirmationStatus::ReadinessUnavailable;
    };
    if !confirmation_required(readiness) {
        return ConfirmationStatus::NotRequired;
    }
    let Some(confirmation) = confirmation else {
        return ConfirmationStatus::Missing;
    };
    if confirmation.fingerprint != readiness.fingerprint {
        return ConfirmationStatus::Stale {
            confirmed: confirmation.fingerprint.clone(),
            current: readiness.fingerprint.clone(),
        };
    }
    ConfirmationStatus::Matches
}

/// A typed publication outcome used to settle an attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicationAttemptOutcome {
    pub attempt: EbookPublicationAttemptId,
    pub requested: PublicationOptions,
    pub produced: Vec<String>,
    pub failure: Option<AttemptFailureReason>,
    pub language: Option<PublicationLanguageSummary>,
    pub limitations: Vec<ReadinessLimitation>,
}

impl PublicationAttemptOutcome {
    pub fn is_complete(&self) -> bool {
        self.failure.is_none()
    }

    pub fn requested_count(&self) -> usize {
        [self.requested.epub, self.requested.pdf, self.requested.azw3]
            .into_iter()
            .filter(|requested| *requested)
            .count()
    }
}

#[cfg(test)]
#[path = "publication_attempt_tests.rs"]
mod tests;
