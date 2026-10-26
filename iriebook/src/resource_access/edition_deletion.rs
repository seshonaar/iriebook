//! Fail-closed protection for the existing single-book recursive delete action.
//! Bulk source-plus-edition deletion needs a separate explicit workflow, not this API.

use super::translation_store::TranslationStore;
use anyhow::{Context, Result, ensure};
use std::{fs, path::Path};

pub(super) fn validate(book_path: &Path) -> Result<()> {
    let parent = book_path.parent().context("Book has no parent folder")?;
    ensure!(
        fs::symlink_metadata(parent)?.file_type().is_dir(),
        "Cannot delete a symlinked book folder"
    );
    for folder in parent.ancestors() {
        if folder.as_os_str().is_empty() {
            break;
        }
        if let Some(edition) = TranslationStore::load_edition(folder)? {
            ensure!(
                folder == parent && book_path == folder.join(edition.manuscript),
                "Select the edition manuscript, not an auxiliary file, to delete an edition"
            );
            break;
        }
        ensure!(
            !folder
                .join(".iriebook/translation/pending.json")
                .try_exists()?,
            "Incomplete edition files must be recovered or removed explicitly, not through Delete Book"
        );
    }
    if let Some(source) = TranslationStore::load_source(parent)? {
        ensure!(
            book_path == parent.join(source.manuscript),
            "Select the original manuscript, not an auxiliary file, to delete a source"
        );
    }
    // Covers completed, interrupted, and manually moved nested editions, even when
    // a source's own manifest was removed externally. Do not trust a manifest index.
    ensure!(
        !contains_nested_editions(parent)?,
        "This book folder contains translation editions or incomplete translation work. Delete editions individually before deleting the original; no files were removed"
    );
    Ok(())
}

fn contains_nested_editions(folder: &Path) -> Result<bool> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == "translations" {
            let kind = entry.file_type()?;
            if kind.is_symlink()
                || !kind.is_dir()
                || fs::read_dir(entry.path())?.next().transpose()?.is_some()
            {
                return Ok(true);
            }
        }
        if name.to_string_lossy().starts_with('.') || name == "irie" || name == "yard" {
            continue;
        }
        if entry.file_type()?.is_dir()
            && (entry.path().join(".iriebook/translation").try_exists()?
                || contains_nested_editions(&entry.path())?)
        {
            return Ok(true);
        }
    }
    Ok(false)
}
