//! Preview-only publication path.
//!
//! The service dependency graph deliberately contains no attempt manager, store, prepared lease,
//! confirmation value or attempt id. Preview therefore cannot write or consume publication consent
//! state by construction.

use crate::{
    publication_run::{
        outputs_view, produced_formats, publication_limitation_views, run_publication,
    },
    publication_views::{
        AttemptFailureReasonView, PublicationContextView, PublicationFailureCodeView,
        PublicationFailureView, PublicationPreviewView, PublicationRunView, edition_context_view,
        format_view, language_view, series_view,
    },
};
use iriebook::{
    managers::ebook_publication::{EbookPublicationManager, PublicationResult},
    resource_access::publication_context,
    utilities::{publication_attempt::requested_formats, types::PublicationOptions},
};
use std::{path::Path, sync::Arc};

pub struct PublicationPreviewService {
    publication: Arc<EbookPublicationManager>,
}

impl PublicationPreviewService {
    pub fn new(publication: Arc<EbookPublicationManager>) -> Self {
        Self { publication }
    }

    pub fn preview(
        &self,
        book_path: &str,
        library_path: &str,
        options: PublicationOptions,
    ) -> PublicationPreviewView {
        let context = match publication_context::for_book(Path::new(book_path), options) {
            Ok(context) => context,
            Err(error) => {
                return PublicationPreviewView {
                    context: PublicationContextView::Unavailable {
                        code: PublicationFailureCodeView::ContextUnavailable,
                        message: Some(error.to_string()),
                    },
                    run: None,
                    failure: Some(PublicationFailureView {
                        code: PublicationFailureCodeView::ContextUnavailable,
                        message: Some(error.to_string()),
                    }),
                };
            }
        };
        let Some(context_view) = edition_context_view(&context) else {
            return PublicationPreviewView {
                context: PublicationContextView::Unavailable {
                    code: PublicationFailureCodeView::EditionRequired,
                    message: Some("Publication preview is edition-scoped".into()),
                },
                run: None,
                failure: Some(PublicationFailureView {
                    code: PublicationFailureCodeView::EditionRequired,
                    message: Some("Publication preview is edition-scoped".into()),
                }),
            };
        };
        if !options.generates_ebook_files() {
            return PublicationPreviewView {
                context: context_view,
                run: None,
                failure: Some(PublicationFailureView {
                    code: PublicationFailureCodeView::NoFormatsSelected,
                    message: None,
                }),
            };
        }
        match run_publication(&self.publication, context, library_path) {
            Ok(result) => PublicationPreviewView {
                context: context_view,
                run: Some(preview_run(options, &result)),
                failure: None,
            },
            Err(error) => PublicationPreviewView {
                context: context_view,
                run: None,
                failure: Some(PublicationFailureView {
                    code: PublicationFailureCodeView::PreviewFailed,
                    message: Some(error.to_string()),
                }),
            },
        }
    }
}

fn preview_run(options: PublicationOptions, result: &PublicationResult) -> PublicationRunView {
    let requested = options.normalized();
    let expected = requested_formats(&requested);
    let produced = produced_formats(result);
    let missing = expected
        .iter()
        .copied()
        .filter(|format| !produced.contains(format))
        .collect::<Vec<_>>();
    let unexpected = produced
        .iter()
        .copied()
        .filter(|format| !expected.contains(format))
        .collect::<Vec<_>>();
    let validation_error = result.validation_error.clone();
    let failure = if validation_error.is_some() {
        Some(AttemptFailureReasonView::ExecutionFailed)
    } else if !missing.is_empty() || !unexpected.is_empty() || expected.is_empty() {
        Some(AttemptFailureReasonView::PartialArtifacts)
    } else {
        None
    };
    let complete = failure.is_none();
    PublicationRunView {
        attempt_id: None,
        requested,
        produced: produced.iter().copied().map(format_view).collect(),
        missing: missing.iter().copied().map(format_view).collect(),
        unexpected: unexpected.iter().copied().map(format_view).collect(),
        failure,
        complete,
        terminal: false,
        validation_error,
        structural_failure: result.validation_error.is_some(),
        readiness_unavailable: None,
        language: result.language.as_ref().map(language_view),
        limitations: Vec::new(),
        publication_limitations: publication_limitation_views(result),
        series: result.series.as_ref().map(series_view),
        outputs: outputs_view(result),
    }
}
