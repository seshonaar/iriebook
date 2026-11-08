//! Compose the one shared publication context from metadata and edition/source manifests.

use crate::resource_access::{file, translation_store::TranslationStore};
use crate::utilities::{
    publication_context::{PublicationContext, PublicationIdentity},
    publication_language::PublicationLanguageProfile,
    translation::LanguageTag,
    types::PublicationOptions,
};
use anyhow::Result;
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
    let source = if edition.is_none() {
        TranslationStore::load_source(book_folder)?
    } else {
        None
    };

    let edition_target = edition
        .as_ref()
        .map(|value| value.target_language.as_str().to_owned());
    let selected_tag = edition
        .as_ref()
        .map(|value| value.target_language.clone())
        .or_else(|| {
            metadata
                .language
                .as_deref()
                .and_then(|value| LanguageTag::parse(value).ok())
        });

    let selection = PublicationLanguageProfile::resolve(
        edition_target.as_deref(),
        metadata.language.as_deref(),
    );

    let identity = match (&edition, &source) {
        (Some(edition), _) => PublicationIdentity {
            source_id: Some(edition.source_id),
            edition_id: Some(edition.edition_id),
        },
        (None, Some(source)) => PublicationIdentity {
            source_id: Some(source.source_id),
            edition_id: None,
        },
        _ => PublicationIdentity::default(),
    };

    Ok(PublicationContext::from_selection(
        book_path.to_path_buf(),
        identity,
        metadata,
        publication_options,
        selected_tag,
        selection,
    ))
}
