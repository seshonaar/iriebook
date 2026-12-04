//! Page counts from generated interior PDFs.
//!
//! This is deliberately best-effort: a missing or unreadable PDF simply means
//! the operator keeps the page count they typed.

use std::path::Path;

/// Number of pages in `path`, or `None` if it cannot be read as a PDF.
pub fn page_count(path: &Path) -> Option<u32> {
    if !path.is_file() {
        return None;
    }
    let document = lopdf::Document::load(path).ok()?;
    let pages = document.get_pages().len();
    (pages > 0).then_some(pages as u32)
}

#[cfg(test)]
#[path = "pdf_pages_tests.rs"]
mod tests;
