//! Attempt outcome and run-result mapping for the publication service.

use crate::{
    publication_run::{outputs_view, produced_formats, publication_limitation_views},
    publication_views::{
        AttemptFailureReasonView, PublicationOutputsView, PublicationRunView,
        ReadinessUnavailableReasonView, failure_reason_view, format_view, language_view,
        limitation_view, series_view,
    },
};
use iriebook::{
    managers::{
        ebook_publication::PublicationResult, publication_attempt::PublicationAttemptSession,
    },
    utilities::{
        publication_attempt::{
            AttemptFailureReason, EbookPublicationAttemptId, PublicationAttemptOutcome,
        },
        publication_readiness::ReadinessLimitation,
        types::PublicationOptions,
    },
};

pub(crate) fn attempt_outcome(
    session: &PublicationAttemptSession,
    request: PublicationOptions,
    result: &PublicationResult,
) -> PublicationAttemptOutcome {
    PublicationAttemptOutcome {
        attempt: session.id(),
        requested: request.normalized(),
        produced: produced_formats(result),
        failure: (!result.validation_passed).then_some(AttemptFailureReason::ExecutionFailed),
        language: result.language.clone(),
        limitations: vec![ReadinessLimitation::ReadinessExcludesMarkdownStructure],
    }
}

pub(crate) fn failed_outcome(
    attempt: EbookPublicationAttemptId,
    request: PublicationOptions,
) -> PublicationAttemptOutcome {
    PublicationAttemptOutcome {
        attempt,
        requested: request.normalized(),
        produced: Vec::new(),
        failure: Some(AttemptFailureReason::ExecutionFailed),
        language: None,
        limitations: vec![ReadinessLimitation::ReadinessExcludesMarkdownStructure],
    }
}

pub(crate) fn run_view(
    attempt_id: Option<String>,
    outcome: &PublicationAttemptOutcome,
    result: Option<&PublicationResult>,
    readiness_unavailable: Option<ReadinessUnavailableReasonView>,
    terminal: bool,
) -> PublicationRunView {
    PublicationRunView {
        attempt_id,
        requested: outcome.requested,
        produced: outcome.produced.iter().copied().map(format_view).collect(),
        missing: outcome
            .missing_formats()
            .iter()
            .copied()
            .map(format_view)
            .collect(),
        unexpected: outcome
            .unexpected_formats()
            .iter()
            .copied()
            .map(format_view)
            .collect(),
        failure: outcome.failure.map(failure_reason_view).or_else(|| {
            (!outcome.is_complete()).then_some(AttemptFailureReasonView::PartialArtifacts)
        }),
        complete: outcome.is_complete(),
        terminal,
        validation_error: result.and_then(|result| result.validation_error.clone()),
        structural_failure: result.is_some_and(|result| !result.validation_passed),
        readiness_unavailable,
        language: outcome.language.as_ref().map(language_view),
        limitations: outcome
            .limitations
            .iter()
            .copied()
            .map(limitation_view)
            .collect(),
        publication_limitations: result.map(publication_limitation_views).unwrap_or_default(),
        series: result.and_then(|result| result.series.as_ref().map(series_view)),
        outputs: result.map(outputs_view).unwrap_or(PublicationOutputsView {
            markdown: None,
            summary: None,
            epub: None,
            pdf: None,
            azw3: None,
        }),
    }
}
