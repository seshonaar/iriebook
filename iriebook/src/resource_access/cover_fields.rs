//! Book-local custom cover variables stored in `cover.yaml`.
//!
//! The file is a flat YAML mapping of DesignCraft merge-field names to text.
//! This adapter owns reading and replacing it; the parser and serializer live
//! in `utilities::cover_metadata` so the CLI, panel, and write path share one
//! vocabulary. Values may span lines and are always returned as strings.

use crate::resource_access::atomic_write;
use crate::resource_access::cover_store;
use crate::resource_access::file;
use crate::utilities::cover_metadata::{self, COVER_FIELDS_FILE};
use crate::utilities::error::IrieBookError;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub fn path(book_path: &Path) -> PathBuf {
    file::get_book_folder(book_path).join(COVER_FIELDS_FILE)
}

/// Read the book's custom variables. A missing file is an empty bag.
pub fn load(book_path: &Path) -> Result<BTreeMap<String, String>, IrieBookError> {
    let path = path(book_path);
    cover_store::ensure_safe_under_book(book_path, &path)?;
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_file() => {
            let text = fs::read_to_string(&path).map_err(|source| IrieBookError::FileRead {
                path: path.display().to_string(),
                source,
            })?;
            cover_metadata::parse_cover_extras(&text).map_err(IrieBookError::CoverStorage)
        }
        Ok(_) => Err(IrieBookError::CoverStorage(format!(
            "{COVER_FIELDS_FILE} must be a regular file: {}",
            path.display()
        ))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(source) => Err(IrieBookError::FileRead {
            path: path.display().to_string(),
            source,
        }),
    }
}

/// Replace the book's custom variables atomically as validated YAML.
pub fn save(book_path: &Path, fields: &BTreeMap<String, String>) -> Result<(), IrieBookError> {
    let text = cover_metadata::format_cover_extras(fields).map_err(IrieBookError::CoverStorage)?;
    let path = path(book_path);
    let guard = |candidate: &Path| cover_store::ensure_safe_under_book(book_path, candidate);
    atomic_write::write(&path, text.as_bytes(), Some(&guard))
}

#[cfg(test)]
#[path = "cover_fields_tests.rs"]
mod tests;
