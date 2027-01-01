//! Engine layer - Business logic implementations
//!
//! Engines implement the "how to do it" - the actual algorithms and processing logic.
//! Organized by volatility domains:
//! - text_processing: Quote fixing, whitespace trimming, markdown transformation (high volatility, change together)
//! - analysis: Word frequency analysis (different volatility domain)
//! - validation: Quote validation logic (separate volatility domain)
//! - comparison: Diff computation for comparing text sources (separate volatility domain)
//!
//! Following the Righting Software Method, Engines:
//! - Are stateless and reusable
//! - Implement Strategy pattern via traits
//! - Encapsulate volatility in the ACTIVITY/algorithm
//! - Can be shared between multiple Managers

pub mod traits;

mod content_image_optimization;
pub use content_image_optimization::{
    CONTENT_IMAGE_JPEG_QUALITY, ContentImageFormat, OptimizedContentImage, optimize_content_image,
};

mod git_recovery;
pub use git_recovery::rebase_conflict_instructions;

pub mod help;

use crate::utilities::content_image_layout::ContentImageLayoutSettings;
use std::sync::Arc;
use traits::{
    ContentImageReferenceEngine, GoogleDocsImageDirectiveEngine, ImageReferenceValidationEngine,
};

/// Build the default publication image-reference validator without exposing its concrete
/// implementation outside the engine layer.
pub fn default_image_reference_validator() -> Arc<dyn ImageReferenceValidationEngine> {
    Arc::new(text_processing::image_references::ImageReferenceValidator)
}

/// Build the default Google Docs image-directive expander without exposing its concrete
/// implementation outside the engine layer.
pub fn default_google_docs_image_expander() -> Arc<dyn GoogleDocsImageDirectiveEngine> {
    Arc::new(text_processing::google_docs_images::GoogleDocsImageDirectiveExpander)
}

/// Build the default content-image reference index without exposing its concrete
/// implementation outside the engine layer.
pub fn default_content_image_reference_engine() -> Arc<dyn ContentImageReferenceEngine> {
    Arc::new(text_processing::content_image_references::ContentImageReferenceIndex)
}

/// Rewrite local content-image references after one or more stored image paths move.
pub fn rewrite_content_image_references(
    content: &str,
    replacements: &std::collections::BTreeMap<String, String>,
) -> String {
    text_processing::content_image_references::rewrite_references(content, replacements)
}

/// Format the base Google Docs directive for a book-relative content image path.
pub fn format_content_image_directive(relative_path: &str) -> String {
    text_processing::content_image_references::format_image_directive(relative_path)
}

/// Format the Google Docs directive configured with stored content-image layout choices.
pub fn format_content_image_directive_with_layout(
    relative_path: &str,
    layout: &ContentImageLayoutSettings,
) -> String {
    text_processing::content_image_references::format_configured_image_directive(
        relative_path,
        layout,
    )
}

pub mod text_processing {
    pub(crate) mod content_image_references;
    pub(crate) mod google_docs_images;
    pub(crate) mod image_references;
    pub mod markdown_transform;
    pub mod quote_fixer;
    pub mod whitespace_trimmer;
    pub mod word_replacement;
}

pub mod analysis {
    pub mod analysis_config;
    pub mod word_analyzer;
}
pub mod epub_markdown;
pub(crate) mod epub_markdown_style;
pub mod epub_metadata;
pub(crate) mod epub_styles;
pub mod quote_scan;

pub mod validation {
    pub mod pdf_profile;
    pub mod quote_diagnostics;
    pub mod validator;
}

pub mod barcode;
pub mod cover_measurements;
pub mod print_cover;
pub mod printed_edges;

pub mod comparison {
    pub mod differ;
}

pub mod translation {
    pub mod application;
    pub mod assessment;
    pub mod assessment_prompt;
    pub mod assessment_verification;
    pub mod auto_targeting;
    pub mod chapters;
    pub mod context_budget;
    pub mod contracts;
    pub mod editorial_adoption;
    pub mod editorial_state;
    pub mod editorial_validation;
    pub mod generation_assembly;
    pub mod generation_validation;
    pub mod guidance;
    pub mod packing;
    pub mod prompt_assembly;
    pub mod protocol;
    pub mod series_selection;
    pub mod source_coverage;
    pub mod source_evolution;
    pub mod source_structure;
    pub mod source_update_planning;
    pub mod source_update_prompt;
    pub mod virtual_book;
}
