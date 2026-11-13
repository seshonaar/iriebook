//! Serializable view types for the edition publication surface.
//!
//! These types only shape accepted core facts. Warning classification, fingerprints, readiness,
//! attempt state and confirmation precedence stay in `iriebook`.

use iriebook::utilities::{
    assessment::Verdict,
    editorial::AcceptanceState,
    publication_attempt::{
        AttemptFailureReason, AttemptState, ConfirmationStatus, EbookPublicationAttempt,
        PublicationFormat, ReadinessUnavailableReason,
    },
    publication_context::{PublicationContext, PublicationIdentity},
    publication_language::{
        LanguageMismatch, LanguageSelection, LanguageSupport, PublicationLanguageSummary,
    },
    publication_readiness::{
        AssessmentInfo, ChapterReadiness, PublicationReadiness, ReadinessError, ReadinessFactCode,
        ReadinessLimitation,
    },
    series::{SeriesDiscoveryIssue, SeriesFact, SeriesSelection, SeriesStatus},
    source_coverage::SourceCoverageStatus,
    types::PublicationOptions,
};
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum PublicationFailureCodeView {
    InvalidBookPath,
    EditionRequired,
    ContextUnavailable,
    NoFormatsSelected,
    AttemptStoreUnavailable,
    PreparedAttemptPending {
        attempt_id: String,
        edition_id: String,
    },
    PreparedAttemptMissing {
        attempt_id: String,
    },
    ReadinessUnavailableAcknowledgementRequired,
    ReadinessChanged,
    ConfirmationRequired,
    ConfirmationStale,
    ConfirmationMismatch {
        confirmed: String,
        attempt: String,
    },
    AlreadyRunning,
    Interrupted {
        attempt: String,
        phase: PublicationAttemptStateView,
    },
    AttemptNotFound {
        attempt_id: String,
    },
    NotResumable {
        attempt_id: String,
    },
    NoActiveAttempt,
    InvalidAttemptId {
        value: String,
    },
    StoreBusy,
    StoreMissing,
    StoreCorrupt,
    StoreIo,
    PublicationFailed,
    PreviewFailed,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PublicationFailureView {
    pub code: PublicationFailureCodeView,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LanguageSupportView {
    Tested,
    Generic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LanguageSelectionView {
    Edition,
    Metadata,
    Absent,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LanguageMismatchView {
    pub edition_target: String,
    pub metadata_language: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PublicationLanguageView {
    pub language: String,
    pub support: LanguageSupportView,
    pub selection: LanguageSelectionView,
    pub mismatch: Option<LanguageMismatchView>,
    pub invalid_metadata_language: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PublicationContextView {
    Ready {
        edition_id: String,
        source_id: String,
        title: String,
        language: PublicationLanguageView,
        options: PublicationOptions,
    },
    Unavailable {
        code: PublicationFailureCodeView,
        message: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ReadinessFactView {
    ChapterNotAccepted,
    EditedSinceAcceptance,
    UnresolvedSourceChange,
    StaleSourceCoverage,
    UnknownSourceCoverage,
    EmptyPublicationContent,
    GenericLanguageProfile,
    RetainedPendingDecision,
    AssessmentInfo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ReadinessLimitationView {
    ReadinessExcludesMarkdownStructure,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum AcceptanceStateView {
    NotAccepted,
    Current,
    Edited,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SourceCoverageStatusView {
    Unknown,
    Current,
    Stale,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum ReadinessUnavailableReasonView {
    ContextMismatch,
    MissingManuscript { manuscript: String },
    MissingChapterSnapshot { chapter: String, snapshot: String },
    MissingCoverage { chapter: String },
    ExtraCoverage { chapter: String },
    DuplicateCoverage { chapter: String },
    MissingSnapshot { snapshot: String },
    Evidence { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum VerdictView {
    Acceptable,
    NeedsAttention,
    SeriousIssues,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AssessmentInfoView {
    pub verdict: Option<VerdictView>,
    pub stale: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ChapterReadinessView {
    pub chapter: String,
    pub published: bool,
    pub excluded: bool,
    pub retained: bool,
    pub acceptance: Option<AcceptanceStateView>,
    pub source_status: Option<SourceCoverageStatusView>,
    pub affected: bool,
    pub unresolved_change_ids: Vec<String>,
    pub facts: Vec<ReadinessFactView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PublicationReadinessStateView {
    Ready {
        fingerprint: String,
        facts: Vec<ReadinessFactView>,
        chapters: Vec<ChapterReadinessView>,
        retained_pending_decision: Vec<String>,
        empty_publication_content: bool,
        published_chapter_count: u32,
        assessment: Option<AssessmentInfoView>,
        limitations: Vec<ReadinessLimitationView>,
        confirmation_required: bool,
    },
    Unavailable {
        reason: ReadinessUnavailableReasonView,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum AttemptFailureReasonView {
    PartialArtifacts,
    Cancelled,
    ExecutionFailed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PublicationAttemptStateView {
    Planned,
    Running,
    Failed { reason: AttemptFailureReasonView },
    Succeeded,
    Abandoned,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PublicationConfirmationStatusView {
    NotRequired,
    Missing,
    Matches,
    Stale { confirmed: String, current: String },
    WrongAttempt { confirmed: String, attempt: String },
    Terminal,
    ReadinessUnavailable,
    Abandoned,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PublicationConfirmationView {
    pub attempt: String,
    pub fingerprint: String,
    pub confirmed_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PublicationAttemptView {
    pub id: String,
    pub edition_id: String,
    pub state: PublicationAttemptStateView,
    pub request: PublicationOptions,
    pub readiness_fingerprint: Option<String>,
    pub readiness_requires_confirmation: bool,
    pub readiness_unavailable: Option<ReadinessUnavailableReasonView>,
    pub confirmation: Option<PublicationConfirmationView>,
    pub confirmation_status: PublicationConfirmationStatusView,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PreparedAttemptView {
    pub id: String,
    pub edition_id: String,
    pub request: PublicationOptions,
    pub readiness_fingerprint: Option<String>,
    pub readiness_requires_confirmation: bool,
    pub readiness_unavailable: Option<ReadinessUnavailableReasonView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PublicationView {
    pub context: PublicationContextView,
    pub readiness: Option<PublicationReadinessStateView>,
    pub active_attempt: Option<PublicationAttemptView>,
    pub prepared_attempt: Option<PreparedAttemptView>,
    pub attempt_store_issue: Option<PublicationFailureView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PublicationAcknowledgementView {
    pub fingerprint: Option<String>,
    pub acknowledge_readiness_unavailable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PublicationFormatView {
    Epub,
    Pdf,
    Azw3,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PublicationLimitationView {
    PdfLanguageHyphenation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PublicationOutputsView {
    pub markdown: Option<String>,
    pub summary: Option<String>,
    pub epub: Option<String>,
    pub pdf: Option<String>,
    pub azw3: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SeriesStatusView {
    NotInSeries,
    Unregistered,
    NoPreviousBooks,
    MissingEquivalent { target_language: String },
    Selected,
    Incomplete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "fact", rename_all = "snake_case")]
pub enum SeriesFactView {
    UnregisteredCandidatesSkipped { count: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SeriesIssueKindView {
    UnreadableMetadata,
    UnparseableMetadata,
    UnreadableManifest,
    UnparseableManifest,
    ConflictingManifests,
    DuplicateIdentityConflict,
    TraversalFailure,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SeriesSelectedBookView {
    pub title: String,
    pub position: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SeriesDisclosureView {
    pub status: SeriesStatusView,
    pub selected: Vec<SeriesSelectedBookView>,
    pub issues: Vec<SeriesIssueKindView>,
    pub facts: Vec<SeriesFactView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PublicationRunView {
    pub attempt_id: Option<String>,
    pub requested: PublicationOptions,
    pub produced: Vec<PublicationFormatView>,
    pub missing: Vec<PublicationFormatView>,
    pub unexpected: Vec<PublicationFormatView>,
    pub failure: Option<AttemptFailureReasonView>,
    pub complete: bool,
    pub terminal: bool,
    pub validation_error: Option<String>,
    pub structural_failure: bool,
    pub readiness_unavailable: Option<ReadinessUnavailableReasonView>,
    pub language: Option<PublicationLanguageView>,
    pub limitations: Vec<ReadinessLimitationView>,
    pub publication_limitations: Vec<PublicationLimitationView>,
    pub series: Option<SeriesDisclosureView>,
    pub outputs: PublicationOutputsView,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PublicationActionView {
    pub view: PublicationView,
    pub prepared: Option<PreparedAttemptView>,
    pub run: Option<PublicationRunView>,
    pub failure: Option<PublicationFailureView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PublicationPreviewView {
    pub context: PublicationContextView,
    pub run: Option<PublicationRunView>,
    pub failure: Option<PublicationFailureView>,
}

pub(crate) fn language_view(summary: &PublicationLanguageSummary) -> PublicationLanguageView {
    PublicationLanguageView {
        language: summary.language.clone(),
        support: support_view(summary.support),
        selection: selection_view(summary.selection),
        mismatch: summary.mismatch.as_ref().map(mismatch_view),
        invalid_metadata_language: summary.invalid_metadata_language.clone(),
    }
}

fn support_view(support: LanguageSupport) -> LanguageSupportView {
    match support {
        LanguageSupport::Tested => LanguageSupportView::Tested,
        LanguageSupport::Generic => LanguageSupportView::Generic,
    }
}

fn selection_view(selection: LanguageSelection) -> LanguageSelectionView {
    match selection {
        LanguageSelection::Edition => LanguageSelectionView::Edition,
        LanguageSelection::Metadata => LanguageSelectionView::Metadata,
        LanguageSelection::Absent => LanguageSelectionView::Absent,
        LanguageSelection::Invalid => LanguageSelectionView::Invalid,
    }
}

fn mismatch_view(mismatch: &LanguageMismatch) -> LanguageMismatchView {
    LanguageMismatchView {
        edition_target: mismatch.edition_target.clone(),
        metadata_language: mismatch.metadata_language.clone(),
    }
}

pub(crate) fn edition_context_view(context: &PublicationContext) -> Option<PublicationContextView> {
    let PublicationIdentity::Edition {
        edition_id,
        source_id,
        ..
    } = &context.identity
    else {
        return None;
    };
    Some(PublicationContextView::Ready {
        edition_id: edition_id.to_string(),
        source_id: source_id.to_string(),
        title: context.metadata.title.clone(),
        language: language_view(&context.language_summary()),
        options: context.publication_options,
    })
}

pub(crate) fn readiness_view(readiness: &PublicationReadiness) -> PublicationReadinessStateView {
    PublicationReadinessStateView::Ready {
        fingerprint: readiness.fingerprint.as_str().to_owned(),
        facts: readiness.facts.iter().copied().map(fact_view).collect(),
        chapters: readiness.chapters.iter().map(chapter_view).collect(),
        retained_pending_decision: readiness
            .retained_pending_decision
            .iter()
            .map(ToString::to_string)
            .collect(),
        empty_publication_content: readiness.empty_publication_content,
        published_chapter_count: readiness
            .chapters
            .iter()
            .filter(|chapter| chapter.published)
            .count() as u32,
        assessment: readiness.assessment.as_ref().map(assessment_view),
        limitations: readiness
            .limitations
            .iter()
            .copied()
            .map(limitation_view)
            .collect(),
        confirmation_required: iriebook::utilities::publication_attempt::confirmation_required(
            readiness,
        ),
    }
}

pub(crate) fn readiness_unavailable_view(error: &ReadinessError) -> PublicationReadinessStateView {
    PublicationReadinessStateView::Unavailable {
        reason: unavailable_reason_view(&ReadinessUnavailableReason::from(error)),
    }
}

fn fact_view(fact: ReadinessFactCode) -> ReadinessFactView {
    match fact {
        ReadinessFactCode::ChapterNotAccepted => ReadinessFactView::ChapterNotAccepted,
        ReadinessFactCode::EditedSinceAcceptance => ReadinessFactView::EditedSinceAcceptance,
        ReadinessFactCode::UnresolvedSourceChange => ReadinessFactView::UnresolvedSourceChange,
        ReadinessFactCode::StaleSourceCoverage => ReadinessFactView::StaleSourceCoverage,
        ReadinessFactCode::UnknownSourceCoverage => ReadinessFactView::UnknownSourceCoverage,
        ReadinessFactCode::EmptyPublicationContent => ReadinessFactView::EmptyPublicationContent,
        ReadinessFactCode::GenericLanguageProfile => ReadinessFactView::GenericLanguageProfile,
        ReadinessFactCode::RetainedPendingDecision => ReadinessFactView::RetainedPendingDecision,
        ReadinessFactCode::AssessmentInfo => ReadinessFactView::AssessmentInfo,
    }
}

pub(crate) fn limitation_view(limitation: ReadinessLimitation) -> ReadinessLimitationView {
    match limitation {
        ReadinessLimitation::ReadinessExcludesMarkdownStructure => {
            ReadinessLimitationView::ReadinessExcludesMarkdownStructure
        }
    }
}

fn chapter_view(chapter: &ChapterReadiness) -> ChapterReadinessView {
    ChapterReadinessView {
        chapter: chapter.chapter.to_string(),
        published: chapter.published,
        excluded: chapter.excluded,
        retained: chapter.retained,
        acceptance: chapter.acceptance.map(acceptance_view),
        source_status: chapter.source_status.map(coverage_view),
        affected: chapter.affected,
        unresolved_change_ids: chapter.unresolved_change_ids.clone(),
        facts: chapter.facts.iter().copied().map(fact_view).collect(),
    }
}

fn acceptance_view(state: AcceptanceState) -> AcceptanceStateView {
    match state {
        AcceptanceState::NotAccepted => AcceptanceStateView::NotAccepted,
        AcceptanceState::Current => AcceptanceStateView::Current,
        AcceptanceState::Edited => AcceptanceStateView::Edited,
    }
}

fn coverage_view(status: SourceCoverageStatus) -> SourceCoverageStatusView {
    match status {
        SourceCoverageStatus::Unknown => SourceCoverageStatusView::Unknown,
        SourceCoverageStatus::Current => SourceCoverageStatusView::Current,
        SourceCoverageStatus::Stale => SourceCoverageStatusView::Stale,
    }
}

fn assessment_view(assessment: &AssessmentInfo) -> AssessmentInfoView {
    AssessmentInfoView {
        verdict: assessment.verdict.map(|verdict| match verdict {
            Verdict::Acceptable => VerdictView::Acceptable,
            Verdict::NeedsAttention => VerdictView::NeedsAttention,
            Verdict::SeriousIssues => VerdictView::SeriousIssues,
        }),
        stale: assessment.stale,
    }
}

pub(crate) fn unavailable_reason_view(
    reason: &ReadinessUnavailableReason,
) -> ReadinessUnavailableReasonView {
    match reason {
        ReadinessUnavailableReason::ContextMismatch => {
            ReadinessUnavailableReasonView::ContextMismatch
        }
        ReadinessUnavailableReason::MissingManuscript(manuscript) => {
            ReadinessUnavailableReasonView::MissingManuscript {
                manuscript: manuscript.clone(),
            }
        }
        ReadinessUnavailableReason::MissingChapterSnapshot { chapter, snapshot } => {
            ReadinessUnavailableReasonView::MissingChapterSnapshot {
                chapter: chapter.clone(),
                snapshot: snapshot.clone(),
            }
        }
        ReadinessUnavailableReason::MissingCoverage(chapter) => {
            ReadinessUnavailableReasonView::MissingCoverage {
                chapter: chapter.clone(),
            }
        }
        ReadinessUnavailableReason::ExtraCoverage(chapter) => {
            ReadinessUnavailableReasonView::ExtraCoverage {
                chapter: chapter.clone(),
            }
        }
        ReadinessUnavailableReason::DuplicateCoverage(chapter) => {
            ReadinessUnavailableReasonView::DuplicateCoverage {
                chapter: chapter.clone(),
            }
        }
        ReadinessUnavailableReason::MissingSnapshot(snapshot) => {
            ReadinessUnavailableReasonView::MissingSnapshot {
                snapshot: snapshot.clone(),
            }
        }
        ReadinessUnavailableReason::Evidence(message) => ReadinessUnavailableReasonView::Evidence {
            message: message.clone(),
        },
    }
}

pub(crate) fn attempt_state_view(state: AttemptState) -> PublicationAttemptStateView {
    match state {
        AttemptState::Planned => PublicationAttemptStateView::Planned,
        AttemptState::Running => PublicationAttemptStateView::Running,
        AttemptState::Failed { reason } => PublicationAttemptStateView::Failed {
            reason: failure_reason_view(reason),
        },
        AttemptState::Succeeded => PublicationAttemptStateView::Succeeded,
        AttemptState::Abandoned => PublicationAttemptStateView::Abandoned,
    }
}

pub(crate) fn failure_reason_view(reason: AttemptFailureReason) -> AttemptFailureReasonView {
    match reason {
        AttemptFailureReason::PartialArtifacts => AttemptFailureReasonView::PartialArtifacts,
        AttemptFailureReason::Cancelled => AttemptFailureReasonView::Cancelled,
        AttemptFailureReason::ExecutionFailed => AttemptFailureReasonView::ExecutionFailed,
    }
}

pub(crate) fn confirmation_status_view(
    status: &ConfirmationStatus,
) -> PublicationConfirmationStatusView {
    match status {
        ConfirmationStatus::NotRequired => PublicationConfirmationStatusView::NotRequired,
        ConfirmationStatus::Missing => PublicationConfirmationStatusView::Missing,
        ConfirmationStatus::Matches => PublicationConfirmationStatusView::Matches,
        ConfirmationStatus::Stale { confirmed, current } => {
            PublicationConfirmationStatusView::Stale {
                confirmed: confirmed.as_str().to_owned(),
                current: current.as_str().to_owned(),
            }
        }
        ConfirmationStatus::WrongAttempt { confirmed, attempt } => {
            PublicationConfirmationStatusView::WrongAttempt {
                confirmed: confirmed.to_string(),
                attempt: attempt.to_string(),
            }
        }
        ConfirmationStatus::Terminal => PublicationConfirmationStatusView::Terminal,
        ConfirmationStatus::ReadinessUnavailable => {
            PublicationConfirmationStatusView::ReadinessUnavailable
        }
        ConfirmationStatus::Abandoned => PublicationConfirmationStatusView::Abandoned,
    }
}

pub(crate) fn attempt_view(
    attempt: &EbookPublicationAttempt,
    status: ConfirmationStatus,
) -> PublicationAttemptView {
    PublicationAttemptView {
        id: attempt.id.to_string(),
        edition_id: attempt.edition_id.to_string(),
        state: attempt_state_view(attempt.state),
        request: attempt.request,
        readiness_fingerprint: attempt
            .readiness
            .as_ref()
            .map(|readiness| readiness.fingerprint.as_str().to_owned()),
        readiness_requires_confirmation: attempt
            .readiness
            .as_ref()
            .is_some_and(|readiness| readiness.requires_confirmation),
        readiness_unavailable: attempt
            .readiness_unavailable
            .as_ref()
            .map(unavailable_reason_view),
        confirmation: attempt.confirmation.as_ref().map(|confirmation| {
            PublicationConfirmationView {
                attempt: confirmation.attempt.to_string(),
                fingerprint: confirmation.fingerprint.as_str().to_owned(),
                confirmed_at: confirmation.confirmed_at.to_rfc3339(),
            }
        }),
        confirmation_status: confirmation_status_view(&status),
        created_at: attempt.created_at.to_rfc3339(),
        updated_at: attempt.updated_at.to_rfc3339(),
    }
}

pub(crate) fn format_view(format: PublicationFormat) -> PublicationFormatView {
    match format {
        PublicationFormat::Epub => PublicationFormatView::Epub,
        PublicationFormat::Pdf => PublicationFormatView::Pdf,
        PublicationFormat::Azw3 => PublicationFormatView::Azw3,
    }
}

pub(crate) fn publication_limitation_view(
    limitation: iriebook::managers::ebook_publication::PublicationLimitation,
) -> PublicationLimitationView {
    match limitation {
        iriebook::managers::ebook_publication::PublicationLimitation::PdfLanguageHyphenation => {
            PublicationLimitationView::PdfLanguageHyphenation
        }
    }
}

pub(crate) fn series_view(selection: &SeriesSelection) -> SeriesDisclosureView {
    SeriesDisclosureView {
        status: series_status_view(&selection.status),
        selected: selection
            .selected
            .iter()
            .map(|candidate| SeriesSelectedBookView {
                title: candidate.title.clone(),
                position: candidate.position,
            })
            .collect(),
        issues: selection.issues.iter().map(series_issue_view).collect(),
        facts: selection.facts.iter().map(series_fact_view).collect(),
    }
}

fn series_status_view(status: &SeriesStatus) -> SeriesStatusView {
    match status {
        SeriesStatus::NotInSeries => SeriesStatusView::NotInSeries,
        SeriesStatus::Unregistered => SeriesStatusView::Unregistered,
        SeriesStatus::NoPreviousBooks => SeriesStatusView::NoPreviousBooks,
        SeriesStatus::MissingEquivalent { target_language } => {
            SeriesStatusView::MissingEquivalent {
                target_language: target_language.as_str().to_owned(),
            }
        }
        SeriesStatus::Selected => SeriesStatusView::Selected,
        SeriesStatus::Incomplete => SeriesStatusView::Incomplete,
    }
}

fn series_fact_view(fact: &SeriesFact) -> SeriesFactView {
    match fact {
        SeriesFact::UnregisteredCandidatesSkipped { count } => {
            SeriesFactView::UnregisteredCandidatesSkipped {
                count: *count as u32,
            }
        }
    }
}

fn series_issue_view(issue: &SeriesDiscoveryIssue) -> SeriesIssueKindView {
    match issue {
        SeriesDiscoveryIssue::UnreadableMetadata { .. } => SeriesIssueKindView::UnreadableMetadata,
        SeriesDiscoveryIssue::UnparseableMetadata { .. } => {
            SeriesIssueKindView::UnparseableMetadata
        }
        SeriesDiscoveryIssue::UnreadableManifest { .. } => SeriesIssueKindView::UnreadableManifest,
        SeriesDiscoveryIssue::UnparseableManifest { .. } => {
            SeriesIssueKindView::UnparseableManifest
        }
        SeriesDiscoveryIssue::ConflictingManifests { .. } => {
            SeriesIssueKindView::ConflictingManifests
        }
        SeriesDiscoveryIssue::DuplicateIdentityConflict { .. } => {
            SeriesIssueKindView::DuplicateIdentityConflict
        }
        SeriesDiscoveryIssue::TraversalFailure { .. } => SeriesIssueKindView::TraversalFailure,
    }
}

#[cfg(test)]
#[path = "publication_views_tests.rs"]
mod tests;
