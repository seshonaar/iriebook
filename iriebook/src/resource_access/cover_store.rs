//! Durable book-local cover configuration and template copy.

use crate::resource_access::file;
use crate::utilities::cover_storage::{
    COVER_CONFIG_PATH, COVER_TEMPLATE_PATH, CoverConfig, CoverTemplateRef,
};
use crate::utilities::error::IrieBookError;
use crate::utilities::hash::sha256_hex_bytes;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn cover_root(book_path: &Path) -> PathBuf {
    file::get_book_folder(book_path).join(".iriebook/covers")
}

pub fn config_path(book_path: &Path) -> PathBuf {
    file::get_book_folder(book_path).join(COVER_CONFIG_PATH)
}

pub fn template_path(book_path: &Path) -> PathBuf {
    file::get_book_folder(book_path).join(COVER_TEMPLATE_PATH)
}

pub fn load_cover_config(book_path: &Path) -> Result<Option<CoverConfig>, IrieBookError> {
    let path = config_path(book_path);
    if !path.is_file() {
        return Ok(None);
    }
    let bytes = fs::read(&path).map_err(|source| IrieBookError::FileRead {
        path: path.display().to_string(),
        source,
    })?;
    let config: CoverConfig = serde_json::from_slice(&bytes).map_err(|error| {
        IrieBookError::CoverStorage(format!(
            "{} is not a valid cover config: {error}",
            path.display()
        ))
    })?;
    config.validate().map_err(IrieBookError::CoverStorage)?;
    Ok(Some(config))
}

pub fn save_cover_config(book_path: &Path, config: &CoverConfig) -> Result<PathBuf, IrieBookError> {
    config.validate().map_err(IrieBookError::CoverStorage)?;
    let path = config_path(book_path);
    let bytes = serde_json::to_vec_pretty(config)
        .map_err(|error| IrieBookError::CoverStorage(error.to_string()))?;
    write_atomic(&path, &bytes)?;
    Ok(path)
}

/// Copy a template into book-local storage and return its content identity.
pub fn store_template_copy(
    book_path: &Path,
    source: &Path,
) -> Result<CoverTemplateRef, IrieBookError> {
    if !source.is_file() {
        return Err(IrieBookError::FileRead {
            path: source.display().to_string(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "template not found"),
        });
    }
    let bytes = fs::read(source).map_err(|source_error| IrieBookError::FileRead {
        path: source.display().to_string(),
        source: source_error,
    })?;
    let sha256 = sha256_hex_bytes(&bytes);
    let destination = template_path(book_path);
    write_atomic(&destination, &bytes)?;
    Ok(CoverTemplateRef {
        path: COVER_TEMPLATE_PATH.to_string(),
        sha256,
    })
}

/// Resolve and verify a configured template, refusing symlink/path escapes.
pub fn verified_template(
    book_path: &Path,
    template: &CoverTemplateRef,
) -> Result<PathBuf, IrieBookError> {
    let book_root = file::get_book_folder(book_path);
    let canonical_root = book_root.canonicalize().map_err(|error| {
        IrieBookError::CoverStorage(format!(
            "book root {} cannot be resolved: {error}",
            book_root.display()
        ))
    })?;
    let candidate = book_root.join(&template.path);
    let metadata = fs::symlink_metadata(&candidate).map_err(|error| IrieBookError::FileRead {
        path: candidate.display().to_string(),
        source: error,
    })?;
    if metadata.file_type().is_symlink() {
        return Err(IrieBookError::CoverStorage(format!(
            "cover template {} must be a regular file, not a symlink",
            template.path
        )));
    }
    let canonical = candidate
        .canonicalize()
        .map_err(|error| IrieBookError::FileRead {
            path: candidate.display().to_string(),
            source: error,
        })?;
    if !canonical.starts_with(&canonical_root) {
        return Err(IrieBookError::CoverStorage(format!(
            "cover template {} resolves outside the book root",
            template.path
        )));
    }
    let bytes = fs::read(&canonical).map_err(|source| IrieBookError::FileRead {
        path: canonical.display().to_string(),
        source,
    })?;
    let actual = sha256_hex_bytes(&bytes);
    if actual != template.sha256 {
        return Err(IrieBookError::CoverStorage(format!(
            "cover template {} has changed (expected {}, found {})",
            template.path, template.sha256, actual
        )));
    }
    Ok(canonical)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), IrieBookError> {
    let parent = path.parent().ok_or_else(|| {
        IrieBookError::CoverStorage(format!("{} has no parent folder", path.display()))
    })?;
    fs::create_dir_all(parent).map_err(|source| IrieBookError::FileWrite {
        path: parent.display().to_string(),
        source,
    })?;
    let temporary = parent.join(format!(
        ".{}.tmp-{}",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("cover"),
        std::process::id()
    ));
    {
        let mut file = fs::File::create(&temporary).map_err(|source| IrieBookError::FileWrite {
            path: temporary.display().to_string(),
            source,
        })?;
        file.write_all(bytes)
            .map_err(|source| IrieBookError::FileWrite {
                path: temporary.display().to_string(),
                source,
            })?;
        file.sync_all().map_err(|source| IrieBookError::FileWrite {
            path: temporary.display().to_string(),
            source,
        })?;
    }
    fs::rename(&temporary, path).map_err(|source| {
        let _ = fs::remove_file(&temporary);
        IrieBookError::FileWrite {
            path: path.display().to_string(),
            source,
        }
    })
}

#[cfg(test)]
#[path = "cover_store_tests.rs"]
mod tests;
