//! Index authored content-image references and format Google Docs directives.
//!
//! The index is pure and does not touch the filesystem: it expands the Google Docs
//! directive convention and reads canonical Markdown image targets so the content-image
//! catalog can report which files a book's manuscript and satellites actually use.

use crate::engines::text_processing::google_docs_images::GoogleDocsImageDirectiveExpander;
use crate::engines::text_processing::image_references::referenced_local_targets;
use crate::engines::traits::{ContentImageReferenceEngine, GoogleDocsImageDirectiveEngine};
use crate::utilities::content_image_layout::{
    CONTENT_IMAGE_FULL_PAGE_CLASS, CONTENT_IMAGE_FULL_PAGE_FIT_CLASS,
    CONTENT_IMAGE_PAGE_BREAK_CLASS, CONTENT_IMAGE_PRINTABLE_AREA_CLASS, ContentImageAnchor,
    ContentImageLayoutSettings, ContentImagePageContainer, ContentImagePageFill,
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

fn layout_attributes(layout: &ContentImageLayoutSettings) -> Vec<String> {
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
        if layout.page_container == ContentImagePageContainer::PrintableArea
            && let Some(anchor) = layout
                .anchor
                .filter(|anchor| *anchor != ContentImageAnchor::Center)
        {
            attributes.push(format!("anchor={}", anchor.as_str()));
        }
        attributes.push(format!(".{CONTENT_IMAGE_PAGE_BREAK_CLASS}"));
        if layout.page_container == ContentImagePageContainer::FullPage {
            attributes.push(format!(".{CONTENT_IMAGE_FULL_PAGE_CLASS}"));
            if layout.page_fill == Some(ContentImagePageFill::Fit) {
                attributes.push(format!(".{CONTENT_IMAGE_FULL_PAGE_FIT_CLASS}"));
            }
        } else {
            attributes.push(format!(".{CONTENT_IMAGE_PRINTABLE_AREA_CLASS}"));
        }
    }
    attributes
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

    let attributes = layout_attributes(layout);
    if !attributes.is_empty() {
        directive.push('{');
        directive.push_str(&attributes.join(" "));
        directive.push('}');
    }
    directive
}

/// Canonical Markdown image syntax used when publication injects a manifest-placed
/// image without a manuscript directive.
pub(crate) fn format_content_image_markdown(
    relative_path: &str,
    layout: &ContentImageLayoutSettings,
) -> String {
    let description = layout
        .description
        .as_deref()
        .map(str::trim)
        .filter(|description| !description.is_empty())
        .unwrap_or_default()
        .replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]");
    let destination = if relative_path.chars().any(|character| {
        character.is_ascii_whitespace() || matches!(character, '(' | ')' | '<' | '>')
    }) {
        format!("<{relative_path}>")
    } else {
        relative_path.to_string()
    };
    let attributes = layout_attributes(layout);
    if attributes.is_empty() {
        format!("![{description}]({destination})")
    } else {
        format!(
            "![{description}]({destination}){{{}}}",
            attributes.join(" ")
        )
    }
}

#[cfg(test)]
#[path = "content_image_references_tests.rs"]
mod tests;
