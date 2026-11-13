//! One loader for the book-folder facts publication and analysis both need.
//!
//! Publication derives identity from the edition/source manifests; analysis ignores those
//! identity parts but still shares the same conflict rule and language selection.

use crate::resource_access::{file, translation_store::TranslationStore};
use crate::utilities::{
    book_language::{BookLanguageSelection, resolve_book_language},
    translation::{EditionManifest, SourceProject},
    types::BookMetadata,
};
use anyhow::{Result, ensure};
use std::path::{Path, PathBuf};

/// Raw facts owned by one book folder. The language selection is derived once from the
/// edition target and metadata.
#[derive(Debug, Clone)]
pub struct BookFolderFacts {
    pub book_path: PathBuf,
    pub book_folder: PathBuf,
    pub metadata: BookMetadata,
    pub edition: Option<EditionManifest>,
    pub source: Option<SourceProject>,
    pub language: BookLanguageSelection,
}

pub fn for_book(book_path: &Path) -> Result<BookFolderFacts> {
    let book_folder = book_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let metadata = file::load_metadata(book_path)?.unwrap_or_default();
    let edition = TranslationStore::load_edition(&book_folder)?;
    let source = TranslationStore::load_source(&book_folder)?;
    ensure!(
        edition.is_none() || source.is_none(),
        "Conflicting source and edition manifests in {}; resolve the folder's role before continuing",
        book_folder.display()
    );

    let edition_target = edition
        .as_ref()
        .map(|value| value.target_language.as_str());
    let language = resolve_book_language(edition_target, metadata.language.as_deref());

    Ok(BookFolderFacts {
        book_path: book_path.to_path_buf(),
        book_folder,
        metadata,
        edition,
        source,
        language,
    })
}
