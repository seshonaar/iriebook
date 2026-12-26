//! Index authored content-image references and format the base Google Docs directive.
//!
//! The index is pure and does not touch the filesystem: it expands the Google Docs
//! directive convention and reads canonical Markdown image targets so the content-image
//! catalog can report which files a book's manuscript and satellites actually use.

use crate::engines::text_processing::google_docs_images::GoogleDocsImageDirectiveExpander;
use crate::engines::text_processing::image_references::referenced_local_targets;
use crate::engines::traits::{ContentImageReferenceEngine, GoogleDocsImageDirectiveEngine};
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
    format!("[IMAGE: {relative_path}]")
}

#[cfg(test)]
#[path = "content_image_references_tests.rs"]
mod tests;
