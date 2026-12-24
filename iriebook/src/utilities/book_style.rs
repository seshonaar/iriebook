//! Per-book publication style options.
//!
//! These are book-level reader-facing choices stored in `metadata.yaml`. The
//! core owns their defaults, validation, and persistence mapping; UI adapters
//! only render the resolved options and pass explicit user choices back.

use crate::utilities::publication_language::PublicationLanguageProfile;
use crate::utilities::types::BookMetadata;
use serde::{Deserialize, Serialize};
use specta::Type;

/// The ornament repeated on the title page to show a book's series position.
pub const DEFAULT_TITLE_PAGE_SERIES_STAR: &str = "✦";

/// The default scene-break ornament when the manuscript does not name one.
pub const DEFAULT_SCENE_BREAK_ORNAMENT: &str = "❦";

const MAX_ORNAMENT_CHARS: usize = 16;
const MAX_HEADING_CHARS: usize = 120;

/// Resolved style options shown to the operator and returned by the style tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct BookStyleOptions {
    pub title_page_series_star: String,
    pub scene_break: String,
    pub previous_books_enabled: bool,
    pub previous_books_heading: String,
}

impl BookStyleOptions {
    /// Build the effective options for a book, filling defaults for absent values.
    pub fn from_metadata(metadata: &BookMetadata) -> Self {
        Self {
            title_page_series_star: title_page_series_star(metadata).to_owned(),
            scene_break: scene_break_ornament(metadata)
                .unwrap_or(DEFAULT_SCENE_BREAK_ORNAMENT)
                .to_owned(),
            previous_books_enabled: previous_books_enabled(metadata),
            previous_books_heading: previous_books_heading(metadata).unwrap_or_default(),
        }
    }

    /// Validate and write these choices into metadata. Values equal to the
    /// effective defaults clear the stored override so language changes keep
    /// working naturally.
    pub fn apply_to_metadata(&self, metadata: &mut BookMetadata) -> Result<(), String> {
        let star = validate_ornament("Title-page series star", &self.title_page_series_star)?;
        metadata.title_page_series_star = match star.as_deref() {
            None | Some(DEFAULT_TITLE_PAGE_SERIES_STAR) => None,
            Some(value) => Some(value.to_owned()),
        };

        let scene_break = validate_ornament("Default scene break", &self.scene_break)?;
        metadata.scene_break = match scene_break.as_deref() {
            None | Some(DEFAULT_SCENE_BREAK_ORNAMENT) => None,
            Some(value) => Some(value.to_owned()),
        };

        metadata.previous_books_enabled = if self.previous_books_enabled {
            None
        } else {
            Some(false)
        };

        let heading = validate_heading(&self.previous_books_heading)?;
        let default_heading = default_previous_books_heading(metadata);
        metadata.previous_books_heading = match heading {
            None => None,
            Some(value) if default_heading.as_deref() == Some(value.as_str()) => None,
            Some(value) => Some(value),
        };

        Ok(())
    }
}

/// The ornament repeated on the title page for the series counter.
pub fn title_page_series_star(metadata: &BookMetadata) -> &str {
    metadata
        .title_page_series_star
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEFAULT_TITLE_PAGE_SERIES_STAR)
}

/// The explicit scene-break override, or `None` to use the built-in ornament.
pub fn scene_break_ornament(metadata: &BookMetadata) -> Option<&str> {
    metadata
        .scene_break
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// Whether the auto-generated previous-books section should be produced.
pub fn previous_books_enabled(metadata: &BookMetadata) -> bool {
    metadata.previous_books_enabled.unwrap_or(true)
}

/// The explicit previous-books heading override, if the book has one.
pub fn previous_books_heading_override(metadata: &BookMetadata) -> Option<&str> {
    metadata
        .previous_books_heading
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// The publication-language default heading for the previous-books section.
pub fn default_previous_books_heading(metadata: &BookMetadata) -> Option<String> {
    let selection = PublicationLanguageProfile::resolve(None, metadata.language.as_deref());
    selection
        .profile
        .previous_books()
        .map(|labels| labels.plural.to_owned())
}

/// The effective previous-books heading, preferring an explicit book override.
pub fn previous_books_heading(metadata: &BookMetadata) -> Option<String> {
    previous_books_heading_override(metadata)
        .map(ToOwned::to_owned)
        .or_else(|| default_previous_books_heading(metadata))
}

fn validate_ornament(label: &str, value: &str) -> Result<Option<String>, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    ensure_single_line(label, trimmed)?;
    if trimmed.chars().count() > MAX_ORNAMENT_CHARS {
        return Err(format!(
            "{label} must be at most {MAX_ORNAMENT_CHARS} characters"
        ));
    }
    Ok(Some(trimmed.to_owned()))
}

fn validate_heading(value: &str) -> Result<Option<String>, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    ensure_single_line("Previous-books heading", trimmed)?;
    if trimmed.chars().count() > MAX_HEADING_CHARS {
        return Err(format!(
            "Previous-books heading must be at most {MAX_HEADING_CHARS} characters"
        ));
    }
    Ok(Some(trimmed.to_owned()))
}

fn ensure_single_line(label: &str, value: &str) -> Result<(), String> {
    if value.chars().any(char::is_control) {
        return Err(format!(
            "{label} must be a single line without control characters"
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "book_style_tests.rs"]
mod tests;
