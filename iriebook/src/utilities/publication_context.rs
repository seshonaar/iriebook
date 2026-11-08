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
    /// The one selected valid tag, if any. Used for publication metadata.
    pub selected_language_tag: Option<LanguageTag>,
}

impl PublicationContext {
    pub fn from_selection(
        book_path: PathBuf,
        identity: PublicationIdentity,
        metadata: BookMetadata,
        publication_options: PublicationOptions,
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
            selected_language_tag: selection.selected_tag,
        }
    }

    pub fn language_summary(&self) -> PublicationLanguageSummary {
        PublicationLanguageSummary {
            language: self.publication_language().to_owned(),
            support: self.language.support(),
            selection: self.language_selection,
            mismatch: self.language_mismatch.clone(),
            invalid_metadata_language: self.invalid_metadata_language.clone(),
        }
    }

    /// The single publication metadata language key Pandoc honors.
    ///
    /// Tested and generic-with-valid-tag use the selected tag. Absent or invalid metadata
    /// uses the explicit BCP 47 undetermined tag rather than silently inheriting English.
    pub fn publication_language(&self) -> &str {
        self.selected_language_tag
            .as_ref()
            .map(LanguageTag::as_str)
            .unwrap_or("und")
    }
}
