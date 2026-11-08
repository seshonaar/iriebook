//! Shared publication facts. Composition lives in resource access so this value stays pure.

use crate::utilities::{
    publication_language::{
        LanguageMismatch, LanguageSelection, PublicationLanguageProfile,
        PublicationLanguageSelection, PublicationLanguageSummary,
    },
    translation::{EditionId, LanguageTag, SourceId},
    types::{BookMetadata, PublicationOptions},
};
use std::path::PathBuf;

/// Stable identity forms publication may need without importing UI types.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PublicationIdentity {
    pub source_id: Option<SourceId>,
    pub edition_id: Option<EditionId>,
}

/// Everything one publication or readiness read needs about the active book.
#[derive(Debug, Clone, PartialEq)]
pub struct PublicationContext {
    pub book_path: PathBuf,
    pub identity: PublicationIdentity,
    pub metadata: BookMetadata,
    pub publication_options: PublicationOptions,
    pub language: PublicationLanguageProfile,
    pub language_selection: LanguageSelection,
    pub language_mismatch: Option<LanguageMismatch>,
    pub invalid_metadata_language: Option<String>,
    /// The selected valid tag, if any. Used only for publication metadata (`lang`).
    pub selected_language_tag: Option<LanguageTag>,
}

impl PublicationContext {
    pub fn from_selection(
        book_path: PathBuf,
        identity: PublicationIdentity,
        metadata: BookMetadata,
        publication_options: PublicationOptions,
        selected_language_tag: Option<LanguageTag>,
        selection: PublicationLanguageSelection,
    ) -> Self {
        Self {
            book_path,
            identity,
            metadata,
            publication_options,
            language: selection.profile,
            language_selection: selection.selection,
            language_mismatch: selection.mismatch,
            invalid_metadata_language: selection.invalid_metadata_language,
            selected_language_tag,
        }
    }

    pub fn language_summary(&self) -> PublicationLanguageSummary {
        PublicationLanguageSummary {
            language: self.language.language().to_owned(),
            support: self.language.support(),
            selection: self.language_selection,
        }
    }

    /// Generic, absent and invalid selections omit Pandoc `lang`; tested ones emit the
    /// selected valid tag.
    pub fn pandoc_language(&self) -> Option<&str> {
        self.language
            .is_tested()
            .then(|| self.selected_language_tag.as_ref().map(LanguageTag::as_str))
            .flatten()
    }
}
