//! Durable book-local cover configuration and template copy.

use crate::resource_access::file;
use crate::utilities::cover_storage::{
    COVER_CONFIG_PATH, COVER_TEMPLATE_PATH, CoverConfig, CoverTemplateRef,
};
use crate::utilities::error::IrieBookError;
use crate::utilities::hash::sha256_hex_bytes;
use std::fs::{self, File, OpenOptions};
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

const COVER_IGNORE_RULES: &[&str] = &[
    ".write.lock",
    ".tmp-*",
    "**/.tmp-*",
    ".*.tmp-*",
    "exports/",
    "previews/",
    "stages/",
];

/// Writer ownership for durable cover state.
///
/// Config and template writes take this lock. Generated previews and exports
/// remain transient artifacts; only the durable pair is serialized here.
#[derive(Debug)]
pub struct CoverWriteLock(File);

impl Drop for CoverWriteLock {
    fn drop(&mut self) {
        // Explicitly end writer ownership before closing the descriptor.
        let _ = self.0.unlock();
    }
}

/// Acquire the book-local cover writer lock and ensure local ignore rules.
pub fn lock_cover_store(book_path: &Path) -> Result<CoverWriteLock, IrieBookError> {
    let root = cover_root(book_path);
    ensure_safe_under_book(book_path, &root)?;
    fs::create_dir_all(&root).map_err(|source| IrieBookError::FileWrite {
        path: root.display().to_string(),
        source,
    })?;
    ensure_safe_under_book(book_path, &root)?;
    let path = root.join(".write.lock");
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_file() => {}
        Ok(_) => {
            return Err(IrieBookError::CoverStorage(format!(
                "cover lock {} must be a regular file",
                path.display()
            )));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(source) => {
            return Err(IrieBookError::FileRead {
                path: path.display().to_string(),
                source,
            });
        }
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|source| IrieBookError::FileWrite {
            path: path.display().to_string(),
            source,
        })?;
    match file.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            return Err(IrieBookError::CoverStorage(format!(
                "cover state is being written by another operation; retry after it finishes: {}",
                path.display()
            )));
        }
        Err(std::fs::TryLockError::Error(source)) => {
            return Err(IrieBookError::CoverStorage(format!(
                "cover lock {} could not be acquired: {source}",
                path.display()
            )));
        }
    }
    let guard = CoverWriteLock(file);
    ensure_cover_ignore_rules(book_path, &root)?;
    Ok(guard)
}

/// Create the cover folder and its local ignore rules without a durable write.
pub fn ensure_cover_store(book_path: &Path) -> Result<(), IrieBookError> {
    let _lock = lock_cover_store(book_path)?;
    Ok(())
}

fn ensure_cover_ignore_rules(book_path: &Path, root: &Path) -> Result<(), IrieBookError> {
    let path = root.join(".gitignore");
    let existing = match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_file() => Some(fs::read_to_string(&path).map_err(
            |source| IrieBookError::FileRead {
                path: path.display().to_string(),
                source,
            },
        )?),
        Ok(_) => {
            return Err(IrieBookError::CoverStorage(format!(
                "cover ignore rules {} must be a regular file",
                path.display()
            )));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(source) => {
            return Err(IrieBookError::FileRead {
                path: path.display().to_string(),
                source,
            });
        }
    };
    let mut content = existing.clone().unwrap_or_default();
    for rule in COVER_IGNORE_RULES {
        if !content.lines().any(|line| line == *rule) {
            if !content.is_empty() && !content.ends_with('\n') {
                content.push('\n');
            }
            content.push_str(rule);
            content.push('\n');
        }
    }
    if existing.as_ref() != Some(&content) {
        write_atomic(book_path, &path, content.as_bytes())?;
    }
    Ok(())
}

pub fn load_cover_config(book_path: &Path) -> Result<Option<CoverConfig>, IrieBookError> {
    let path = config_path(book_path);
    if !path.is_file() {
        return Ok(None);
    }
    ensure_safe_under_book(book_path, &path)?;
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
    let _lock = lock_cover_store(book_path)?;
    let path = config_path(book_path);
    let bytes = serde_json::to_vec_pretty(config)
        .map_err(|error| IrieBookError::CoverStorage(error.to_string()))?;
    write_atomic(book_path, &path, &bytes)?;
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
    let _lock = lock_cover_store(book_path)?;
    let destination = template_path(book_path);
    write_atomic(book_path, &destination, &bytes)?;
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
    ensure_safe_under_book(book_path, &candidate)?;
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

fn ensure_safe_under_book(book_path: &Path, path: &Path) -> Result<(), IrieBookError> {
    let book_root = file::get_book_folder(book_path);
    let canonical_root = book_root.canonicalize().map_err(|error| {
        IrieBookError::CoverStorage(format!(
            "book root {} cannot be resolved: {error}",
            book_root.display()
        ))
    })?;
    let relative = path.strip_prefix(&book_root).map_err(|_| {
        IrieBookError::CoverStorage(format!(
            "cover path {} is outside the book root",
            path.display()
        ))
    })?;
    let mut current = book_root.clone();
    for component in relative.components() {
        current.push(component);
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(IrieBookError::CoverStorage(format!(
                    "cover path {} must not traverse a symlink",
                    path.display()
                )));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            Err(error) => {
                return Err(IrieBookError::FileRead {
                    path: current.display().to_string(),
                    source: error,
                });
            }
        }
    }
    let existing = current
        .ancestors()
        .find(|candidate| candidate.exists())
        .unwrap_or(&book_root);
    let canonical_existing = existing.canonicalize().map_err(|error| {
        IrieBookError::CoverStorage(format!(
            "cover path {} cannot be resolved: {error}",
            existing.display()
        ))
    })?;
    if !canonical_existing.starts_with(&canonical_root) {
        return Err(IrieBookError::CoverStorage(format!(
            "cover path {} resolves outside the book root",
            path.display()
        )));
    }
    Ok(())
}

fn write_atomic(book_path: &Path, path: &Path, bytes: &[u8]) -> Result<(), IrieBookError> {
    ensure_safe_under_book(book_path, path)?;
    let parent = path.parent().ok_or_else(|| {
        IrieBookError::CoverStorage(format!("{} has no parent folder", path.display()))
    })?;
    fs::create_dir_all(parent).map_err(|source| IrieBookError::FileWrite {
        path: parent.display().to_string(),
        source,
    })?;
    ensure_safe_under_book(book_path, path)?;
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
    })?;
    #[cfg(unix)]
    File::open(parent)
        .and_then(|folder| folder.sync_all())
        .map_err(|source| IrieBookError::FileWrite {
            path: parent.display().to_string(),
            source,
        })?;
    Ok(())
}

#[cfg(test)]
#[path = "cover_store_lock_tests.rs"]
mod lock_tests;

#[cfg(test)]
#[path = "cover_store_tests.rs"]
mod tests;
