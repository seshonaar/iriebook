//! Compose the one shared publication context from metadata and edition/source manifests.

use crate::resource_access::{file, translation_store::TranslationStore};
use crate::utilities::{
    publication_context::{PublicationContext, PublicationIdentity},
    publication_language::PublicationLanguageProfile,
    types::PublicationOptions,
};
use anyhow::{Result, ensure};
use std::path::Path;

pub fn for_book(
    book_path: &Path,
    publication_options: PublicationOptions,
) -> Result<PublicationContext> {
    let book_folder = book_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let metadata = file::load_metadata(book_path)?.unwrap_or_default();
    let edition = TranslationStore::load_edition(book_folder)?;
    let source = TranslationStore::load_source(book_folder)?;
    ensure!(
        edition.is_none() || source.is_none(),
        "Conflicting source and edition manifests in {}; resolve the folder's role before continuing",
        book_folder.display()
    );

    let edition_target = edition
        .as_ref()
        .map(|value| value.target_language.as_str().to_owned());
    let selection = PublicationLanguageProfile::resolve(
        edition_target.as_deref(),
        metadata.language.as_deref(),
    );

    let identity = match (&edition, &source) {
        (Some(edition), None) => PublicationIdentity::Edition {
            edition_id: edition.edition_id,
            source_id: edition.source_id,
            target_language: edition.target_language.clone(),
        },
        (None, Some(source)) => PublicationIdentity::Original {
            source_id: source.source_id,
        },
        (None, None) => PublicationIdentity::Unregistered,
        (Some(_), Some(_)) => unreachable!("conflicting manifests were rejected above"),
    };

    Ok(PublicationContext::from_selection(
        book_path.to_path_buf(),
        identity,
        metadata,
        publication_options,
        selection,
    ))
}

#[cfg(test)]
#[path = "publication_context_tests.rs"]
mod tests;
