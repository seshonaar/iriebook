//! Compose the one shared publication context from metadata and edition/source manifests.

use crate::resource_access::book_language;
use crate::utilities::{
    publication_context::{PublicationContext, PublicationIdentity},
    publication_language::PublicationLanguageProfile,
    types::PublicationOptions,
};
use anyhow::Result;
use std::path::Path;

pub fn for_book(
    book_path: &Path,
    publication_options: PublicationOptions,
) -> Result<PublicationContext> {
    let facts = book_language::for_book(book_path)?;

    let identity = match (&facts.edition, &facts.source) {
        (Some(edition), None) => PublicationIdentity::Edition {
            edition_id: edition.edition_id,
            source_id: edition.source_id,
            target_language: edition.target_language.clone(),
        },
        (None, Some(source)) => PublicationIdentity::Original {
            source_id: source.source_id,
        },
        (None, None) => PublicationIdentity::Unregistered,
        (Some(_), Some(_)) => unreachable!("conflicting manifests were rejected by the loader"),
    };

    let selection = PublicationLanguageProfile::from_facts(facts.language);

    Ok(PublicationContext::from_selection(
        book_path.to_path_buf(),
        identity,
        facts.metadata,
        publication_options,
        selection,
    ))
}

#[cfg(test)]
#[path = "publication_context_tests.rs"]
mod tests;
