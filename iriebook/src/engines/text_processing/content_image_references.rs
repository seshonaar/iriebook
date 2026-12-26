//! Index authored content-image references and format Google Docs directives.
//!
//! The index is pure and does not touch the filesystem: it expands the Google Docs
//! directive convention and reads canonical Markdown image targets so the content-image
//! catalog can report which files a book's manuscript and satellites actually use.

use crate::engines::text_processing::google_docs_images::GoogleDocsImageDirectiveExpander;
use crate::engines::text_processing::image_references::referenced_local_targets;
use crate::engines::traits::{ContentImageReferenceEngine, GoogleDocsImageDirectiveEngine};
use crate::utilities::content_image_layout::{
    CONTENT_IMAGE_PAGE_BREAK_CLASS, ContentImageAnchor, ContentImageLayoutSettings,
};
use crate::utilities::error::IrieBookError;

/// Concrete reference index over authored text.
pub(crate) struct ContentImageReferenceIndex;

impl ContentImageReferenceEngine for ContentImageReferenceIndex {
    fn referenced_targets(&self, content: &str) -> Result<Vec<String>, IrieBookError> {
        let expanded = GoogleDocsImageDirectiveExpander.expand(content)?;
        Ok(referenced_local_targets(&expanded))
    }
}

/// Base Google Docs syntax for a content image path relative to the book folder.
pub(crate) fn format_image_directive(relative_path: &str) -> String {
    format_configured_image_directive(relative_path, &ContentImageLayoutSettings::default())
}

/// Google Docs syntax configured with the image's stored description and layout attributes.
pub(crate) fn format_configured_image_directive(
    relative_path: &str,
    layout: &ContentImageLayoutSettings,
) -> String {
    let mut directive = match layout
        .description
        .as_deref()
        .map(str::trim)
        .filter(|description| !description.is_empty())
    {
        Some(description) => format!("[IMAGE: {relative_path} | {description}]"),
        None => format!("[IMAGE: {relative_path}]"),
    };

    let mut attributes = Vec::new();
    if let Some(width) = layout
        .width
        .as_deref()
        .map(str::trim)
        .filter(|width| !width.is_empty())
    {
        attributes.push(format!("width={width}"));
    }
    if let Some(height) = layout
        .height
        .as_deref()
        .map(str::trim)
        .filter(|height| !height.is_empty())
    {
        attributes.push(format!("height={height}"));
    }
    if layout.page_break {
        if let Some(anchor) = layout
            .anchor
            .filter(|anchor| *anchor != ContentImageAnchor::Center)
        {
            attributes.push(format!("anchor={}", anchor.as_str()));
        }
        attributes.push(format!(".{CONTENT_IMAGE_PAGE_BREAK_CLASS}"));
    }
    if !attributes.is_empty() {
        directive.push('{');
        directive.push_str(&attributes.join(" "));
        directive.push('}');
    }
    directive
}

#[cfg(test)]
#[path = "content_image_references_tests.rs"]
mod tests;
