//! One atomic, durable replacement primitive for small state files.
//!
//! Every caller gets the same promise: the bytes land in a temporary file in
//! the destination folder, are flushed to disk, then renamed over the target;
//! on Unix the folder entry is flushed too. Containment policy stays with the
//! caller through an optional guard, so this utility knows nothing about book
//! roots or design names.

use crate::utilities::error::IrieBookError;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use tempfile::Builder;

type Guard<'a> = &'a dyn Fn(&Path) -> Result<(), IrieBookError>;

/// Replace `destination` with `bytes` atomically.
///
/// `guard` runs before and after the parent folder is created, letting callers
/// refuse symlinks or paths outside their root without teaching this helper
/// about either.
pub(crate) fn write(
    destination: &Path,
    bytes: &[u8],
    guard: Option<Guard<'_>>,
) -> Result<(), IrieBookError> {
    if let Some(guard) = guard {
        guard(destination)?;
    }
    let parent = destination
        .parent()
        .ok_or_else(|| IrieBookError::FileWrite {
            path: destination.display().to_string(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "destination has no parent folder",
            ),
        })?;
    fs::create_dir_all(parent).map_err(|source| IrieBookError::FileWrite {
        path: parent.display().to_string(),
        source,
    })?;
    if let Some(guard) = guard {
        guard(destination)?;
    }

    let mut temporary = Builder::new()
        .prefix(".tmp-")
        .tempfile_in(parent)
        .map_err(|source| IrieBookError::FileWrite {
            path: destination.display().to_string(),
            source,
        })?;
    temporary
        .write_all(bytes)
        .and_then(|_| temporary.as_file().sync_all())
        .map_err(|source| IrieBookError::FileWrite {
            path: destination.display().to_string(),
            source,
        })?;
    temporary
        .persist(destination)
        .map_err(|error| IrieBookError::FileWrite {
            path: destination.display().to_string(),
            source: error.error,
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
#[path = "atomic_write_tests.rs"]
mod tests;
