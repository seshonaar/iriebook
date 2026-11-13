//! Durable ebook-publication attempt and readiness-confirmation policy.
//!
//! This is workflow state for ebook generation, separate from editorial acceptance
//! (`publication_transition` / `adopt_published`).

use crate::utilities::{
    publication_language::PublicationLanguageSummary,
    publication_readiness::{
        PublicationReadiness, ReadinessError, ReadinessFactCode, ReadinessFingerprint,
        ReadinessLimitation,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublicationFormat {
    Epub,
    Pdf,
    Azw3,
}

impl PublicationFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Epub => "epub",
            Self::Pdf => "pdf",
            Self::Azw3 => "azw3",
        }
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

/// The readiness evidence captured when the attempt was planned. Keeping this snapshot in the
/// attempt makes resume/confirmation checks independent of a fresh UI/readiness read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttemptReadiness {
    pub fingerprint: ReadinessFingerprint,
    pub requires_confirmation: bool,
}

/// A typed reason why readiness could not be projected. This is stored on the attempt so M6.6
/// can disclose the exact limitation rather than a prose placeholder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadinessUnavailableReason {
    ContextMismatch,
    MissingManuscript(String),
    MissingChapterSnapshot { chapter: String, snapshot: String },
    MissingCoverage(String),
    ExtraCoverage(String),
    DuplicateCoverage(String),
    MissingSnapshot(String),
    Evidence(String),
}

impl From<&ReadinessError> for ReadinessUnavailableReason {
    fn from(error: &ReadinessError) -> Self {
        match error {
            ReadinessError::ContextMismatch => Self::ContextMismatch,
            ReadinessError::MissingManuscript(manuscript) => {
                Self::MissingManuscript(manuscript.clone())
            }
            ReadinessError::MissingChapterSnapshot { chapter, snapshot } => {
                Self::MissingChapterSnapshot {
                    chapter: chapter.clone(),
                    snapshot: snapshot.clone(),
                }
            }
            ReadinessError::MissingCoverage(chapter) => Self::MissingCoverage(chapter.clone()),
            ReadinessError::ExtraCoverage(chapter) => Self::ExtraCoverage(chapter.clone()),
            ReadinessError::DuplicateCoverage(chapter) => Self::DuplicateCoverage(chapter.clone()),
            ReadinessError::MissingSnapshot(snapshot) => Self::MissingSnapshot(snapshot.clone()),
            ReadinessError::Evidence(message) => Self::Evidence(message.clone()),
        }
    }
}

/// The readiness opinion captured at prepare, compared with the current opinion at confirm.
/// `Legacy` is the total case for a stored attempt with neither a readiness snapshot nor a typed
/// unavailable reason; the existing `Missing` confirmation refusal still governs that record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ReadinessOpinion {
    Ready {
        fingerprint: ReadinessFingerprint,
        requires_confirmation: bool,
    },
    Unavailable {
        reason: ReadinessUnavailableReason,
    },
    Legacy,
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
    #[serde(default)]
    pub readiness: Option<AttemptReadiness>,
    /// Present when the run is allowed to proceed without readiness.
    #[serde(default)]
    pub readiness_unavailable: Option<ReadinessUnavailableReason>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl EbookPublicationAttempt {
    /// The one comparison view used by confirm. It never derives a new readiness fact.
    pub fn readiness_opinion(&self) -> ReadinessOpinion {
        match (&self.readiness, &self.readiness_unavailable) {
            (Some(readiness), None) => ReadinessOpinion::Ready {
                fingerprint: readiness.fingerprint.clone(),
                requires_confirmation: readiness.requires_confirmation,
            },
            (None, Some(reason)) => ReadinessOpinion::Unavailable {
                reason: reason.clone(),
            },
            _ => ReadinessOpinion::Legacy,
        }
    }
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
    WrongAttempt {
        confirmed: EbookPublicationAttemptId,
        attempt: EbookPublicationAttemptId,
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
/// A supplied confirmation is always bound to the exact attempt id.
pub fn confirmation_status(
    confirmation: Option<&ReadinessConfirmation>,
    attempt: &EbookPublicationAttempt,
) -> ConfirmationStatus {
    if attempt.state.is_terminal_success() {
        return ConfirmationStatus::Terminal;
    }
    if attempt.state == AttemptState::Abandoned {
        return ConfirmationStatus::Abandoned;
    }
    if let Some(confirmation) = confirmation
        && confirmation.attempt != attempt.id
    {
        return ConfirmationStatus::WrongAttempt {
            confirmed: confirmation.attempt,
            attempt: attempt.id,
        };
    }
    if attempt.readiness_unavailable.is_some() {
        return ConfirmationStatus::ReadinessUnavailable;
    }
    let Some(readiness) = attempt.readiness.as_ref() else {
        // Legacy/partial records carry neither readiness nor a typed unavailable reason. They
        // must not be runnable; a new prepare supplies the evidence.
        return ConfirmationStatus::Missing;
    };
    if !readiness.requires_confirmation {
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

pub fn requested_formats(request: &PublicationOptions) -> Vec<PublicationFormat> {
    let request = request.normalized();
    let mut formats = Vec::new();
    if request.epub {
        formats.push(PublicationFormat::Epub);
    }
    if request.pdf {
        formats.push(PublicationFormat::Pdf);
    }
    if request.azw3 {
        formats.push(PublicationFormat::Azw3);
    }
    formats
}

/// A typed publication outcome used to settle an attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicationAttemptOutcome {
    pub attempt: EbookPublicationAttemptId,
    pub requested: PublicationOptions,
    pub produced: Vec<PublicationFormat>,
    pub failure: Option<AttemptFailureReason>,
    pub language: Option<PublicationLanguageSummary>,
    pub limitations: Vec<ReadinessLimitation>,
}

impl PublicationAttemptOutcome {
    pub fn missing_formats(&self) -> Vec<PublicationFormat> {
        requested_formats(&self.requested)
            .into_iter()
            .filter(|format| !self.produced.contains(format))
            .collect()
    }

    pub fn unexpected_formats(&self) -> Vec<PublicationFormat> {
        self.produced
            .iter()
            .copied()
            .filter(|format| !requested_formats(&self.requested).contains(format))
            .collect()
    }

    /// Success requires no failure, a non-empty request, and the produced set to match exactly.
    pub fn is_complete(&self) -> bool {
        self.failure.is_none()
            && !requested_formats(&self.requested).is_empty()
            && self.produced.len() == requested_formats(&self.requested).len()
            && self.missing_formats().is_empty()
            && self.unexpected_formats().is_empty()
    }

    pub fn requested_count(&self) -> usize {
        requested_formats(&self.requested).len()
    }
}

#[cfg(test)]
#[path = "publication_attempt_tests.rs"]
mod tests;
