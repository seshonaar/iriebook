//! Shared publication facts. Composition lives in resource access so this value stays pure.

use crate::utilities::{
    publication_language::{
        LanguageMismatch, LanguageSelection, PublicationLanguageProfile,
        PublicationLanguageSelection, PublicationLanguageSummary,
    },
    series::{SeriesIdentity, SeriesRequest},
    translation::{EditionId, LanguageTag, SourceId},
    types::{BookMetadata, PublicationOptions},
};
use std::path::PathBuf;

/// Stable identity forms publication may need without importing UI types.
///
/// This is the one canonical identity. The edition variant makes source, edition, and target
/// language indivisible; there is no edition-without-language or language-without-edition state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PublicationIdentity {
    #[default]
    Unregistered,
    Original {
        source_id: SourceId,
    },
    Edition {
        edition_id: EditionId,
        source_id: SourceId,
        target_language: LanguageTag,
    },
}

impl PublicationIdentity {
    pub fn series_identity(&self) -> Option<SeriesIdentity> {
        match self {
            Self::Unregistered => None,
            Self::Original { source_id } => Some(SeriesIdentity::Original {
                source_id: *source_id,
            }),
            Self::Edition {
                edition_id,
                source_id,
                target_language,
            } => Some(SeriesIdentity::Edition {
                edition_id: *edition_id,
                source_id: *source_id,
                target_language: target_language.clone(),
            }),
        }
    }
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
            language_selection: selection.facts.selection,
            language_mismatch: selection.facts.mismatch,
            invalid_metadata_language: selection.facts.invalid_metadata_language,
            selected_language_tag: selection.facts.selected_tag,
        }
    }

    /// Derive the one series request from the canonical identity and metadata on access, so a
    /// mutated identity can never leave a stale stored request.
    pub fn series_request(&self) -> SeriesRequest {
        let identity = self.identity.series_identity();
        SeriesRequest::from_parts(
            self.book_path.as_path(),
            self.metadata.belongs_to_collection.as_deref(),
            self.metadata.group_position,
            identity.as_ref(),
        )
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
