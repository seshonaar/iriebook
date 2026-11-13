//! The one pure book-language selection contract.
//!
//! This owns edition-target > metadata-language > generic precedence and its provenance.
//! Publication derives a typography/label profile from it; analysis only reads the selection.

use crate::utilities::translation::LanguageTag;
use serde::{Deserialize, Serialize};
use specta::Type;

/// Why the language was selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LanguageSelection {
    Edition,
    Metadata,
    Absent,
    Invalid,
}

impl LanguageSelection {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Edition => "edition",
            Self::Metadata => "metadata",
            Self::Absent => "absent",
            Self::Invalid => "invalid",
        }
    }
}

/// A typed disagreement between the edition manifest and metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LanguageMismatch {
    pub edition_target: String,
    pub metadata_language: String,
}

/// The one normalized selection fact used by publication and analysis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookLanguageSelection {
    /// The one selected valid tag, or `None` for absent/invalid metadata.
    pub selected_tag: Option<LanguageTag>,
    pub selection: LanguageSelection,
    pub mismatch: Option<LanguageMismatch>,
    /// Present when metadata carried a language that is not a valid tag, even if an
    /// edition target supplied the selection.
    pub invalid_metadata_language: Option<String>,
}

/// Pure selector: edition target > metadata language > absent/invalid generic.
pub fn resolve_book_language(
    edition_target_language: Option<&str>,
    metadata_language: Option<&str>,
) -> BookLanguageSelection {
    let edition = edition_target_language.and_then(parse_tag);
    let metadata = metadata_language.and_then(parse_tag);
    let metadata_invalid = metadata_language
        .filter(|value| !value.trim().is_empty())
        .filter(|_| metadata.is_none())
        .map(str::to_owned);

    let (selection, selected_tag) = match (&edition, &metadata) {
        (Some(edition), _) => (LanguageSelection::Edition, Some(edition.clone())),
        (None, Some(metadata)) => (LanguageSelection::Metadata, Some(metadata.clone())),
        (None, None) if metadata_invalid.is_some() => (LanguageSelection::Invalid, None),
        (None, None) => (LanguageSelection::Absent, None),
    };

    let mismatch = match (&edition, &metadata) {
        (Some(edition), Some(metadata)) if edition.primary() != metadata.primary() => {
            Some(LanguageMismatch {
                edition_target: edition.as_str().to_owned(),
                metadata_language: metadata.as_str().to_owned(),
            })
        }
        _ => None,
    };

    BookLanguageSelection {
        selected_tag,
        selection,
        mismatch,
        invalid_metadata_language: metadata_invalid,
    }
}

fn parse_tag(value: &str) -> Option<LanguageTag> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    LanguageTag::parse(value).ok()
}

#[cfg(test)]
#[path = "book_language_tests.rs"]
mod tests;
