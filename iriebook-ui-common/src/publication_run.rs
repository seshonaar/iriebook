//! The one publication pipeline invocation shared by preview and real attempts.
//!
//! This module knows nothing about attempts, confirmations, locks or readiness. It only
//! composes the accepted publication context with the existing ebook manager.

use crate::publication_views::{
    PublicationLimitationView, PublicationOutputsView, publication_limitation_view,
};
use iriebook::{
    managers::ebook_publication::{EbookPublicationManager, PublicationResult, PublishArgs},
    utilities::{
        publication_attempt::{PublicationFormat, requested_formats as core_requested_formats},
        publication_context::PublicationContext,
        types::PublicationOptions,
    },
};
use std::path::Path;

pub(crate) fn run_publication(
    publication: &EbookPublicationManager,
    context: PublicationContext,
    library_path: &str,
) -> anyhow::Result<PublicationResult> {
    let replace_pairs = crate::load_book_config(&context.book_path)
        .ok()
        .flatten()
        .and_then(|config| config.replace_pairs);
    let config_root = if library_path.trim().is_empty() {
        None
    } else {
        Some(Path::new(library_path))
    };
    publication.publish(PublishArgs {
        context,
        output_path: None,
        enable_word_stats: false,
        enable_publishing: true,
        config_root,
        replace_pairs: replace_pairs.as_deref(),
    })
}

pub(crate) fn requested_formats(options: PublicationOptions) -> Vec<PublicationFormat> {
    core_requested_formats(&options.normalized())
}

pub(crate) fn produced_formats(result: &PublicationResult) -> Vec<PublicationFormat> {
    let mut formats = Vec::new();
    if result.epub_output_path.is_some() {
        formats.push(PublicationFormat::Epub);
    }
    if result.pdf_output_path.is_some() {
        formats.push(PublicationFormat::Pdf);
    }
    if result.azw3_output_path.is_some() {
        formats.push(PublicationFormat::Azw3);
    }
    formats
}

pub(crate) fn outputs_view(result: &PublicationResult) -> PublicationOutputsView {
    PublicationOutputsView {
        markdown: result
            .output_path
            .as_ref()
            .map(|path| path.to_string_lossy().to_string()),
        summary: result
            .summary_path
            .as_ref()
            .map(|path| path.to_string_lossy().to_string()),
        epub: result
            .epub_output_path
            .as_ref()
            .map(|path| path.to_string_lossy().to_string()),
        pdf: result
            .pdf_output_path
            .as_ref()
            .map(|path| path.to_string_lossy().to_string()),
        azw3: result
            .azw3_output_path
            .as_ref()
            .map(|path| path.to_string_lossy().to_string()),
    }
}

pub(crate) fn publication_limitation_views(
    result: &PublicationResult,
) -> Vec<PublicationLimitationView> {
    result
        .limitations
        .iter()
        .copied()
        .map(publication_limitation_view)
        .collect()
}
