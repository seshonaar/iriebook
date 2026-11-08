//! Machine-local, atomic store for ebook-publication attempts.
//!
//! The store is deliberately outside the book/workspace folder: a copy/clone must not copy
//! publication consent. One OS lock per canonical book path + edition is the active-attempt
//! authority. The manager depends on the [`PublicationAttemptStore`] resource trait so tests and
//! alternate local adapters can replace the file implementation.

use crate::utilities::{
    hash::sha256_hex,
    publication_attempt::{EbookPublicationAttempt, EbookPublicationAttemptId},
    translation::EditionId,
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub trait PublicationAttemptLease: Send + Sync + std::fmt::Debug {}

pub trait PublicationAttemptStore: Send + Sync + std::fmt::Debug {
    fn instance_key(
        &self,
        book_path: &Path,
        edition_id: EditionId,
    ) -> Result<String, PublicationAttemptStoreError>;

    fn ensure_outside_book(&self, _book_path: &Path) -> Result<(), PublicationAttemptStoreError> {
        Ok(())
    }

    fn acquire(
        &self,
        instance_key: &str,
    ) -> Result<Box<dyn PublicationAttemptLease>, PublicationAttemptStoreError>;

    fn load_active(
        &self,
        instance_key: &str,
    ) -> Result<Option<EbookPublicationAttempt>, PublicationAttemptStoreError>;

    fn load_attempt(
        &self,
        instance_key: &str,
        attempt: EbookPublicationAttemptId,
    ) -> Result<EbookPublicationAttempt, PublicationAttemptStoreError>;

    fn save(&self, attempt: &EbookPublicationAttempt) -> Result<(), PublicationAttemptStoreError>;

    fn set_active(
        &self,
        attempt: &EbookPublicationAttempt,
    ) -> Result<(), PublicationAttemptStoreError>;

    fn clear_active(
        &self,
        instance_key: &str,
        attempt: EbookPublicationAttemptId,
    ) -> Result<(), PublicationAttemptStoreError>;
}

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum PublicationAttemptStoreError {
    #[error("another publication attempt owns this book")]
    Busy,
    #[error("publication attempt record is missing")]
    Missing,
    #[error("publication attempt record is corrupt: {0}")]
    Corrupt(String),
    #[error("active publication attempt index does not match")]
    ActiveMismatch,
    #[error("unsupported publication attempt location: {0}")]
    UnsupportedLocation(String),
    #[error("publication attempt store I/O: {0}")]
    Io(String),
}

impl From<std::io::Error> for PublicationAttemptStoreError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

#[derive(Debug)]
pub struct LocalPublicationAttemptStore {
    root: PathBuf,
}

#[derive(Debug)]
pub struct LocalPublicationAttemptLease {
    file: File,
}

impl PublicationAttemptLease for LocalPublicationAttemptLease {}

impl LocalPublicationAttemptStore {
    /// Only an absolute, local application-state path is accepted. A missing local data directory
    /// must fail typed rather than silently falling back to the workspace.
    pub fn new(root: PathBuf) -> Result<Self, PublicationAttemptStoreError> {
        if !root.is_absolute() {
            return Err(PublicationAttemptStoreError::UnsupportedLocation(format!(
                "{} is not absolute",
                root.display()
            )));
        }
        if is_network_filesystem(&root)? {
            return Err(PublicationAttemptStoreError::UnsupportedLocation(format!(
                "{} is on a network filesystem",
                root.display()
            )));
        }
        Ok(Self { root })
    }

    pub fn system() -> Result<Self, PublicationAttemptStoreError> {
        let root = dirs::data_local_dir()
            .ok_or_else(|| {
                PublicationAttemptStoreError::UnsupportedLocation(
                    "no local application data directory".into(),
                )
            })?
            .join("iriebook")
            .join("publication-attempts");
        Self::new(root)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn instance_folder(&self, instance_key: &str) -> PathBuf {
        self.root.join(sha256_hex(instance_key))
    }

    fn load(
        &self,
        folder: &Path,
        attempt: EbookPublicationAttemptId,
    ) -> Result<EbookPublicationAttempt, PublicationAttemptStoreError> {
        let path = folder.join("attempts").join(format!("{attempt}.json"));
        read_json(&path)
    }
}

impl PublicationAttemptStore for LocalPublicationAttemptStore {
    fn ensure_outside_book(&self, book_path: &Path) -> Result<(), PublicationAttemptStoreError> {
        let book_folder = book_path.parent().unwrap_or(book_path);
        let canonical_folder = resolve_allow_missing(book_folder)?;
        let root = resolve_allow_missing(&self.root)?;
        if root.starts_with(&canonical_folder) || canonical_folder.starts_with(&root) {
            return Err(PublicationAttemptStoreError::UnsupportedLocation(format!(
                "{} overlaps the book folder {}",
                self.root.display(),
                book_folder.display()
            )));
        }
        Ok(())
    }

    fn instance_key(
        &self,
        book_path: &Path,
        edition_id: EditionId,
    ) -> Result<String, PublicationAttemptStoreError> {
        let canonical = book_path.canonicalize().map_err(|error| {
            PublicationAttemptStoreError::Io(format!(
                "cannot canonicalize book path {}: {error}",
                book_path.display()
            ))
        })?;
        Ok(format!("{}#{edition_id}", canonical.display()))
    }

    fn acquire(
        &self,
        instance_key: &str,
    ) -> Result<Box<dyn PublicationAttemptLease>, PublicationAttemptStoreError> {
        let folder = self.instance_folder(instance_key);
        fs::create_dir_all(&folder)?;
        let lock_path = folder.join("owner.lock");
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&lock_path)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err(PublicationAttemptStoreError::Busy);
            }
            Err(std::fs::TryLockError::Error(error)) => {
                return Err(PublicationAttemptStoreError::Io(error.to_string()));
            }
        }
        Ok(Box::new(LocalPublicationAttemptLease { file }))
    }

    fn load_active(
        &self,
        instance_key: &str,
    ) -> Result<Option<EbookPublicationAttempt>, PublicationAttemptStoreError> {
        let folder = self.instance_folder(instance_key);
        let active_path = folder.join("active.json");
        let active: Option<ActiveRecord> = read_json_optional(&active_path)?;
        let Some(active) = active else {
            return Ok(None);
        };
        match self.load(&folder, active.attempt) {
            Ok(attempt) => Ok(Some(attempt)),
            Err(PublicationAttemptStoreError::Missing) => {
                // A dangling active index (record lost/copy interrupted) must not wedge the
                // edition forever. Clear it and treat the edition as having no active attempt.
                let _ = fs::remove_file(active_path);
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    fn load_attempt(
        &self,
        instance_key: &str,
        attempt: EbookPublicationAttemptId,
    ) -> Result<EbookPublicationAttempt, PublicationAttemptStoreError> {
        let folder = self.instance_folder(instance_key);
        self.load(&folder, attempt)
    }

    fn save(&self, attempt: &EbookPublicationAttempt) -> Result<(), PublicationAttemptStoreError> {
        let folder = self.instance_folder(&attempt.instance_key);
        let attempts = folder.join("attempts");
        fs::create_dir_all(&attempts)?;
        let path = attempts.join(format!("{}.json", attempt.id));
        write_json_atomic(&path, attempt)
    }

    fn set_active(
        &self,
        attempt: &EbookPublicationAttempt,
    ) -> Result<(), PublicationAttemptStoreError> {
        let folder = self.instance_folder(&attempt.instance_key);
        fs::create_dir_all(&folder)?;
        let active = ActiveRecord {
            attempt: attempt.id,
        };
        write_json_atomic(&folder.join("active.json"), &active)
    }

    fn clear_active(
        &self,
        instance_key: &str,
        attempt: EbookPublicationAttemptId,
    ) -> Result<(), PublicationAttemptStoreError> {
        let folder = self.instance_folder(instance_key);
        let active_path = folder.join("active.json");
        let active: Option<ActiveRecord> = read_json_optional(&active_path)?;
        match active {
            Some(active) if active.attempt == attempt => {
                fs::remove_file(active_path)?;
                Ok(())
            }
            Some(_) => Err(PublicationAttemptStoreError::ActiveMismatch),
            None => Ok(()),
        }
    }
}

impl Drop for LocalPublicationAttemptLease {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct ActiveRecord {
    attempt: EbookPublicationAttemptId,
}

fn read_json<T: serde::de::DeserializeOwned>(
    path: &Path,
) -> Result<T, PublicationAttemptStoreError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(PublicationAttemptStoreError::Missing);
        }
        Err(error) => return Err(error.into()),
    };
    serde_json::from_str(&text)
        .map_err(|error| PublicationAttemptStoreError::Corrupt(error.to_string()))
}

fn read_json_optional<T: serde::de::DeserializeOwned>(
    path: &Path,
) -> Result<Option<T>, PublicationAttemptStoreError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(serde_json::from_str(&text).map_err(|error| {
            PublicationAttemptStoreError::Corrupt(error.to_string())
        })?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn write_json_atomic<T: Serialize>(
    path: &Path,
    value: &T,
) -> Result<(), PublicationAttemptStoreError> {
    let parent = path.parent().ok_or_else(|| {
        PublicationAttemptStoreError::Io("publication attempt record has no parent".into())
    })?;
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(
        ".{}.{}-{}.tmp",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("attempt"),
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| PublicationAttemptStoreError::Corrupt(error.to_string()))?;
    let mut file = File::create(&temporary)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    fs::rename(temporary, path)?;
    Ok(())
}

/// Resolve a path for location comparison even when its final components do not exist yet.
/// The deepest existing ancestor is canonicalized (following symlinks); the remaining components
/// are normalized lexically, including `..` through a as-yet-missing segment. Creating the store
/// directory just to make canonicalize work would mutate an invalid location, so this stays pure.
fn resolve_allow_missing(path: &Path) -> Result<PathBuf, PublicationAttemptStoreError> {
    if !path.is_absolute() {
        return Err(PublicationAttemptStoreError::UnsupportedLocation(format!(
            "{} is not absolute",
            path.display()
        )));
    }
    let existing = path
        .ancestors()
        .find(|candidate| candidate.exists())
        .ok_or_else(|| {
            PublicationAttemptStoreError::UnsupportedLocation(format!(
                "{} has no existing ancestor",
                path.display()
            ))
        })?;
    let mut resolved = existing
        .canonicalize()
        .map_err(|error| PublicationAttemptStoreError::Io(error.to_string()))?;
    let suffix = path.strip_prefix(existing).unwrap_or(Path::new(""));
    for component in suffix.components() {
        match component {
            std::path::Component::Normal(part) => resolved.push(part),
            std::path::Component::ParentDir => {
                resolved.pop();
            }
            std::path::Component::CurDir => {}
            std::path::Component::RootDir => resolved = PathBuf::from("/"),
            std::path::Component::Prefix(_) => {}
        }
    }
    Ok(resolved)
}

pub fn is_network_filesystem_type(fstype: &str) -> bool {
    matches!(
        fstype,
        "nfs"
            | "nfs4"
            | "cifs"
            | "smbfs"
            | "sshfs"
            | "fuse.sshfs"
            | "davfs"
            | "9p"
            | "afs"
            | "ceph"
            | "glusterfs"
    )
}

#[cfg(target_os = "linux")]
fn is_network_filesystem(path: &Path) -> Result<bool, PublicationAttemptStoreError> {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let mounts = fs::read_to_string("/proc/mounts")?;
    for line in mounts.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let (Some(mount_point), Some(fstype)) = (fields.get(1), fields.get(2)) else {
            continue;
        };
        if canonical.starts_with(mount_point) && is_network_filesystem_type(fstype) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(not(target_os = "linux"))]
fn is_network_filesystem(_path: &Path) -> Result<bool, PublicationAttemptStoreError> {
    Ok(false)
}

#[cfg(test)]
#[path = "publication_attempt_store_tests.rs"]
mod tests;
