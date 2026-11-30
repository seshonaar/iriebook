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

use crate::utilities::book_language::resolve_book_language;
pub use crate::utilities::book_language::{
    BookLanguageSelection, LanguageMismatch, LanguageSelection,
};

/// The typography an engine applies to straight source quotes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuoteStyle {
    pub opening: char,
    pub closing: char,
    pub single_opening: char,
    pub single_closing: char,
    pub apostrophe: char,
}

/// Explicit quote policy. `Preserve` is not a missing default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteConversion {
    LanguageSpecific(QuoteStyle),
    Preserve,
}

/// The narrow validation input derived from the output conversion policy. The validator
/// never sees output glyphs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteValidationPolicy {
    /// Leave single quotes untouched; do not require them to be paired.
    Preserve,
    /// Accept apostrophes and paired single-quoted dialogue; reject unmatched dialogue.
    BalanceSingleDialogue,
}

impl QuoteConversion {
    pub fn validation_policy(self) -> QuoteValidationPolicy {
        match self {
            Self::LanguageSpecific(_) => QuoteValidationPolicy::BalanceSingleDialogue,
            Self::Preserve => QuoteValidationPolicy::Preserve,
        }
    }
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

/// The resolved profile plus the one shared selection fact it derives from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicationLanguageSelection {
    pub facts: BookLanguageSelection,
    pub profile: PublicationLanguageProfile,
}

impl std::ops::Deref for PublicationLanguageSelection {
    type Target = BookLanguageSelection;

    fn deref(&self) -> &Self::Target {
        &self.facts
    }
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
                .facts
                .selected_tag
                .as_ref()
                .map(LanguageTag::as_str)
                .unwrap_or("und")
                .to_owned(),
            support: self.profile.support,
            selection: self.facts.selection,
            mismatch: self.facts.mismatch.clone(),
            invalid_metadata_language: self.facts.invalid_metadata_language.clone(),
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
        Self::from_facts(resolve_book_language(
            edition_target_language,
            metadata_language,
        ))
    }

    /// Derive the publication profile from the one shared selection fact.
    pub fn from_facts(facts: BookLanguageSelection) -> PublicationLanguageSelection {
        let profile = facts
            .selected_tag
            .as_ref()
            .map(profile_for)
            .unwrap_or_else(|| generic_profile("und"));
        PublicationLanguageSelection { facts, profile }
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
                single_opening: '\u{2018}',
                single_closing: '\u{2019}',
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
                single_opening: '\u{2018}',
                single_closing: '\u{2019}',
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
                single_opening: '\u{201A}',
                single_closing: '\u{2018}',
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
