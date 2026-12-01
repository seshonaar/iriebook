//! Shared cooperative writer lock and local ignore rules for book-local state folders.
//!
//! The OS file lease serializes cooperating processes. Generic lock and temporary
//! patterns live here; callers supply only their own transient-artifact rules, so
//! no domain rules leak between state families.

use std::error::Error;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::Builder;

const BASE_IGNORE_RULES: &[&str] = &[".write.lock", ".tmp-*", "**/.tmp-*", ".*.tmp-*"];

#[derive(Debug)]
pub(crate) enum StateWriteError {
    Busy { path: PathBuf },
    NotRegular { path: PathBuf, what: &'static str },
    Io(std::io::Error),
}

impl fmt::Display for StateWriteError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy { path } => write!(
                formatter,
                "state folder is being written by another operation; retry after it finishes: {}",
                path.display()
            ),
            Self::NotRegular { path, what } => {
                write!(
                    formatter,
                    "{what} must be a regular file: {}",
                    path.display()
                )
            }
            Self::Io(error) => write!(formatter, "{error}"),
        }
    }
}

impl Error for StateWriteError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for StateWriteError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Debug)]
pub(crate) struct StateWriteLock(File);

impl StateWriteLock {
    /// Duplicate the descriptor for tests that prove explicit unlock ownership.
    #[cfg(test)]
    pub(crate) fn try_clone(&self) -> std::io::Result<File> {
        self.0.try_clone()
    }
}

impl Drop for StateWriteLock {
    fn drop(&mut self) {
        // fork/dup may retain the same open-file description. Closing only our
        // descriptor need not release the lock; explicitly end writer ownership.
        let _ = self.0.unlock();
    }
}

/// Acquire the folder's writer lease and append the folder's local ignore rules.
pub(crate) fn lock_state_folder(
    folder: &Path,
    transient_rules: &[&str],
) -> Result<StateWriteLock, StateWriteError> {
    fs::create_dir_all(folder)?;
    let lock_path = folder.join(".write.lock");
    match fs::symlink_metadata(&lock_path) {
        Ok(metadata) if metadata.file_type().is_file() => {}
        Ok(_) => {
            return Err(StateWriteError::NotRegular {
                path: lock_path,
                what: "state write lock",
            });
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock_path)?;
    match file.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            return Err(StateWriteError::Busy { path: lock_path });
        }
        Err(std::fs::TryLockError::Error(error)) => return Err(error.into()),
    }
    let guard = StateWriteLock(file);
    write_ignore_rules(folder, transient_rules)?;
    Ok(guard)
}

fn write_ignore_rules(folder: &Path, transient_rules: &[&str]) -> Result<(), StateWriteError> {
    let ignore = folder.join(".gitignore");
    let existing = match fs::symlink_metadata(&ignore) {
        Ok(metadata) if metadata.file_type().is_file() => Some(fs::read_to_string(&ignore)?),
        Ok(_) => {
            return Err(StateWriteError::NotRegular {
                path: ignore,
                what: "state ignore rules",
            });
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let mut content = existing.clone().unwrap_or_default();
    for rule in BASE_IGNORE_RULES.iter().chain(transient_rules) {
        if !content.lines().any(|line| line == *rule) {
            if !content.is_empty() && !content.ends_with('\n') {
                content.push('\n');
            }
            content.push_str(rule);
            content.push('\n');
        }
    }
    if existing.as_ref() == Some(&content) {
        return Ok(());
    }
    let mut temp = Builder::new().prefix(".tmp-").tempfile_in(folder)?;
    temp.write_all(content.as_bytes())?;
    temp.as_file().sync_all()?;
    if existing.is_some() {
        temp.persist(&ignore)
            .map_err(|error| StateWriteError::Io(error.error))?;
    } else {
        temp.persist_noclobber(&ignore)
            .map_err(|error| StateWriteError::Io(error.error))?;
    }
    #[cfg(unix)]
    File::open(folder)?.sync_all()?;
    Ok(())
}
