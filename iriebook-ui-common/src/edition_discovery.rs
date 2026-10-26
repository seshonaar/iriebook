//! Manifest-aware manuscript selection without changing legacy unregistered books.

use anyhow::{Context, Result};
use iriebook::resource_access::translation_store::TranslationStore;
use std::path::Path;

pub(crate) fn is_manuscript(path: &Path, library: &Path) -> Result<bool> {
    let parent = path.parent().context("Book has no folder")?;
    for folder in parent.ancestors() {
        if !folder.starts_with(library) {
            break;
        }
        if let Some(edition) = TranslationStore::load_edition(folder)? {
            // Also suppress auxiliary Markdown in an edition's asset subdirectories.
            return Ok(path == folder.join(edition.manuscript));
        }
        if folder
            .join(".iriebook/translation/pending.json")
            .try_exists()?
        {
            return Ok(false);
        }
        if folder == library {
            break;
        }
    }
    if let Some(source) = TranslationStore::load_source(parent)? {
        return Ok(path == parent.join(source.manuscript));
    }
    Ok(true)
}
