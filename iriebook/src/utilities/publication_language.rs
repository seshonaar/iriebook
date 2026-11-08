//! Declarative publication language facts.
//!
//! The profile is a derived projection of the edition target language and the metadata
//! language. It is not durable state and it never renders prose. Engines receive only the
//! narrow typography/label facts they consume.

use crate::utilities::translation::LanguageTag;
use serde::{Deserialize, Serialize};
use specta::Type;

const PREVIOUS_BOOKS_SINGULAR_RO: &str =
    include_str!("../../assets/i18n/ro-RO/previous-books-heading-singular.txt");
const PREVIOUS_BOOKS_PLURAL_RO: &str =
    include_str!("../../assets/i18n/ro-RO/previous-books-heading-plural.txt");
const PREVIOUS_BOOKS_SINGULAR_EN: &str =
    include_str!("../../assets/i18n/en-US/previous-books-heading-singular.txt");
const PREVIOUS_BOOKS_PLURAL_EN: &str =
    include_str!("../../assets/i18n/en-US/previous-books-heading-plural.txt");
const PREVIOUS_BOOKS_SINGULAR_DE: &str =
    include_str!("../../assets/i18n/de-DE/previous-books-heading-singular.txt");
const PREVIOUS_BOOKS_PLURAL_DE: &str =
    include_str!("../../assets/i18n/de-DE/previous-books-heading-plural.txt");

/// Whether the profile is covered by deterministic publication fixtures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LanguageSupport {
    Tested,
    Generic,
}

impl LanguageSupport {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tested => "tested",
            Self::Generic => "generic",
        }
    }
}

/// Why the profile was selected.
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

/// The typography an engine applies to straight source quotes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuoteStyle {
    pub opening: char,
    pub closing: char,
    pub apostrophe: char,
}

/// Explicit quote policy. `Preserve` is not a missing default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteConversion {
    LanguageSpecific(QuoteStyle),
    Preserve,
}

/// Language-dependent front-matter labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviousBooksLabels {
    pub singular: &'static str,
    pub plural: &'static str,
}

/// The narrow label facts the Markdown transformer consumes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublicationLabels {
    pub previous_books: Option<PreviousBooksLabels>,
}

impl PublicationLabels {
    pub fn from_profile(profile: &PublicationLanguageProfile) -> Self {
        Self {
            previous_books: profile.previous_books,
        }
    }
}

/// A typed disagreement between the edition manifest and metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LanguageMismatch {
    pub edition_target: String,
    pub metadata_language: String,
}

/// The resolved profile plus its provenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicationLanguageSelection {
    pub profile: PublicationLanguageProfile,
    pub selection: LanguageSelection,
    /// The one selected valid tag, or `None` for absent/invalid metadata.
    pub selected_tag: Option<LanguageTag>,
    pub mismatch: Option<LanguageMismatch>,
    /// Present when metadata carried a language that is not a valid tag, even if an
    /// edition target supplied the profile.
    pub invalid_metadata_language: Option<String>,
}

/// The typed language fact carried out of publication.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PublicationLanguageSummary {
    pub language: String,
    pub support: LanguageSupport,
    pub selection: LanguageSelection,
    pub mismatch: Option<LanguageMismatch>,
    pub invalid_metadata_language: Option<String>,
}

impl PublicationLanguageSelection {
    pub fn summary(&self) -> PublicationLanguageSummary {
        PublicationLanguageSummary {
            language: self
                .selected_tag
                .as_ref()
                .map(LanguageTag::as_str)
                .unwrap_or("und")
                .to_owned(),
            support: self.profile.support,
            selection: self.selection,
            mismatch: self.mismatch.clone(),
            invalid_metadata_language: self.invalid_metadata_language.clone(),
        }
    }
}

/// The derived, pure language profile. It carries facts only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicationLanguageProfile {
    language: String,
    support: LanguageSupport,
    quote_conversion: QuoteConversion,
    previous_books: Option<PreviousBooksLabels>,
}

impl PublicationLanguageProfile {
    /// Resolve the profile with edition target > metadata language > generic precedence.
    ///
    /// This function is pure: it performs no I/O and never persists anything.
    pub fn resolve(
        edition_target_language: Option<&str>,
        metadata_language: Option<&str>,
    ) -> PublicationLanguageSelection {
        let edition = edition_target_language.and_then(parse_tag);
        let metadata = metadata_language.and_then(parse_tag);
        let metadata_invalid = metadata_language
            .filter(|value| !value.trim().is_empty())
            .filter(|_| metadata.is_none())
            .map(str::to_owned);

        let (profile, selection, selected_tag) = match (&edition, &metadata) {
            (Some(edition), _) => (
                profile_for(edition),
                LanguageSelection::Edition,
                Some(edition.clone()),
            ),
            (None, Some(metadata)) => (
                profile_for(metadata),
                LanguageSelection::Metadata,
                Some(metadata.clone()),
            ),
            (None, None) if metadata_invalid.is_some() => {
                (generic_profile("und"), LanguageSelection::Invalid, None)
            }
            (None, None) => (generic_profile("und"), LanguageSelection::Absent, None),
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

        PublicationLanguageSelection {
            profile,
            selection,
            selected_tag,
            mismatch,
            invalid_metadata_language: metadata_invalid,
        }
    }

    pub fn language(&self) -> &str {
        &self.language
    }

    /// Stable identity for profile behavior that can change without changing support.
    pub fn identity(&self) -> &'static str {
        "publication_language_profile/v1"
    }

    pub fn support(&self) -> LanguageSupport {
        self.support
    }

    pub fn is_tested(&self) -> bool {
        self.support == LanguageSupport::Tested
    }

    pub fn quote_conversion(&self) -> QuoteConversion {
        self.quote_conversion
    }

    pub fn previous_books(&self) -> Option<PreviousBooksLabels> {
        self.previous_books
    }

    pub fn labels(&self) -> PublicationLabels {
        PublicationLabels::from_profile(self)
    }
}

fn parse_tag(value: &str) -> Option<LanguageTag> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    LanguageTag::parse(value).ok()
}

fn ro_labels() -> PreviousBooksLabels {
    PreviousBooksLabels {
        singular: PREVIOUS_BOOKS_SINGULAR_RO.trim(),
        plural: PREVIOUS_BOOKS_PLURAL_RO.trim(),
    }
}

fn en_labels() -> PreviousBooksLabels {
    PreviousBooksLabels {
        singular: PREVIOUS_BOOKS_SINGULAR_EN.trim(),
        plural: PREVIOUS_BOOKS_PLURAL_EN.trim(),
    }
}

fn de_labels() -> PreviousBooksLabels {
    PreviousBooksLabels {
        singular: PREVIOUS_BOOKS_SINGULAR_DE.trim(),
        plural: PREVIOUS_BOOKS_PLURAL_DE.trim(),
    }
}

/// The labels of every tested profile, used only to recognize legacy generated defaults.
pub fn tested_previous_books_labels() -> [PreviousBooksLabels; 3] {
    [ro_labels(), en_labels(), de_labels()]
}

fn profile_for(tag: &LanguageTag) -> PublicationLanguageProfile {
    match tag.primary() {
        "ro" => PublicationLanguageProfile {
            language: "ro".into(),
            support: LanguageSupport::Tested,
            quote_conversion: QuoteConversion::LanguageSpecific(QuoteStyle {
                opening: '\u{201E}',
                closing: '\u{201D}',
                apostrophe: '\u{2019}',
            }),
            previous_books: Some(ro_labels()),
        },
        "en" => PublicationLanguageProfile {
            language: "en".into(),
            support: LanguageSupport::Tested,
            quote_conversion: QuoteConversion::LanguageSpecific(QuoteStyle {
                opening: '\u{201C}',
                closing: '\u{201D}',
                apostrophe: '\u{2019}',
            }),
            previous_books: Some(en_labels()),
        },
        "de" => PublicationLanguageProfile {
            language: "de".into(),
            support: LanguageSupport::Tested,
            quote_conversion: QuoteConversion::LanguageSpecific(QuoteStyle {
                opening: '\u{201E}',
                closing: '\u{201C}',
                apostrophe: '\u{2019}',
            }),
            previous_books: Some(de_labels()),
        },
        _ => generic_profile(tag.primary()),
    }
}

fn generic_profile(language: &str) -> PublicationLanguageProfile {
    PublicationLanguageProfile {
        language: language.to_owned(),
        support: LanguageSupport::Generic,
        quote_conversion: QuoteConversion::Preserve,
        previous_books: None,
    }
}

#[cfg(test)]
#[path = "publication_language_tests.rs"]
mod tests;
