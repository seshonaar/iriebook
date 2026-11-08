//! Machine-local, atomic store for ebook-publication attempts.
//!
//! The store is deliberately outside the book/workspace folder: a copy/clone must not copy
//! publication consent. One OS lock per canonical book path + edition is the active-attempt
//! authority.

use crate::utilities::{
    hash::sha256_hex,
    publication_attempt::{EbookPublicationAttempt, EbookPublicationAttemptId},
    translation::EditionId,
};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct PublicationAttemptStore {
    root: PathBuf,
}

#[derive(Debug)]
pub struct PublicationAttemptLease {
    file: File,
}

#[derive(Debug, thiserror::Error)]
pub enum PublicationAttemptStoreError {
    #[error("another publication attempt owns this book")]
    Busy,
    #[error("publication attempt record is missing")]
    Missing,
    #[error("publication attempt record is corrupt: {0}")]
    Corrupt(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl Default for PublicationAttemptStore {
    fn default() -> Self {
        let root = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("iriebook")
            .join("publication-attempts");
        Self::new(root)
    }
}

impl PublicationAttemptStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn instance_key(book_path: &Path, edition_id: EditionId) -> Result<String> {
        let canonical = book_path
            .canonicalize()
            .with_context(|| format!("Cannot canonicalize book path {}", book_path.display()))?;
        Ok(format!("{}#{}", canonical.display(), edition_id))
    }

    pub fn acquire(&self, instance_key: &str) -> Result<PublicationAttemptLease> {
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
                return Err(PublicationAttemptStoreError::Busy.into());
            }
            Err(std::fs::TryLockError::Error(error)) => return Err(error.into()),
        }
        Ok(PublicationAttemptLease { file })
    }

    fn instance_folder(&self, instance_key: &str) -> PathBuf {
        self.root.join(sha256_hex(instance_key))
    }

    pub fn load_active(&self, instance_key: &str) -> Result<Option<EbookPublicationAttempt>> {
        let folder = self.instance_folder(instance_key);
        let active_path = folder.join("active.json");
        let active: Option<ActiveRecord> = read_json_optional(&active_path)?;
        let Some(active) = active else {
            return Ok(None);
        };
        self.load(&folder, active.attempt).map(Some)
    }

    pub fn load_attempt(
        &self,
        instance_key: &str,
        attempt: EbookPublicationAttemptId,
    ) -> Result<EbookPublicationAttempt> {
        let folder = self.instance_folder(instance_key);
        self.load(&folder, attempt)
    }

    pub fn save(&self, attempt: &EbookPublicationAttempt) -> Result<()> {
        let folder = self.instance_folder(&attempt.instance_key);
        let attempts = folder.join("attempts");
        fs::create_dir_all(&attempts)?;
        let path = attempts.join(format!("{}.json", attempt.id));
        write_json_atomic(&path, attempt)?;
        Ok(())
    }

    pub fn set_active(&self, attempt: &EbookPublicationAttempt) -> Result<()> {
        let folder = self.instance_folder(&attempt.instance_key);
        fs::create_dir_all(&folder)?;
        let active = ActiveRecord {
            attempt: attempt.id,
        };
        write_json_atomic(&folder.join("active.json"), &active)?;
        Ok(())
    }

    pub fn clear_active(
        &self,
        instance_key: &str,
        attempt: EbookPublicationAttemptId,
    ) -> Result<()> {
        let folder = self.instance_folder(instance_key);
        let active_path = folder.join("active.json");
        let active: Option<ActiveRecord> = read_json_optional(&active_path)?;
        match active {
            Some(active) if active.attempt == attempt => {
                fs::remove_file(active_path)?;
                Ok(())
            }
            Some(_) => bail!("Active publication attempt does not match"),
            None => Ok(()),
        }
    }

    fn load(
        &self,
        folder: &Path,
        attempt: EbookPublicationAttemptId,
    ) -> Result<EbookPublicationAttempt> {
        let path = folder.join("attempts").join(format!("{attempt}.json"));
        read_json(&path)
    }
}

impl Drop for PublicationAttemptLease {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct ActiveRecord {
    attempt: EbookPublicationAttemptId,
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let text = fs::read_to_string(path)
        .map_err(|error| PublicationAttemptStoreError::Corrupt(error.to_string()))?;
    serde_json::from_str(&text)
        .map_err(|error| PublicationAttemptStoreError::Corrupt(error.to_string()).into())
}

fn read_json_optional<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(serde_json::from_str(&text).map_err(|error| {
            PublicationAttemptStoreError::Corrupt(error.to_string())
        })?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let parent = path
        .parent()
        .context("Publication attempt record has no parent")?;
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(
        ".{}.tmp",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("attempt")
    ));
    let bytes = serde_json::to_vec_pretty(value)?;
    let mut file = File::create(&temporary)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    fs::rename(temporary, path)?;
    Ok(())
}

#[cfg(test)]
#[path = "publication_attempt_store_tests.rs"]
mod tests;
