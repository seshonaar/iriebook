//! Durable manual instructions for translation work.
//!
//! Two independent homes: `.iriebook/translations/manual-instructions.md` beside an original
//! book (shared by all its editions) and `.iriebook/translation/manual-instructions.md` inside
//! one edition. Neither is generated, and neither is ever rewritten by composition.
//!
//! Writes are compare-and-swap on the exact content: a caller saves against the text it read,
//! so an external edit or another window cannot be silently overwritten. Empty text removes the
//! file, because "no guidance" has exactly one representation.

use crate::{
    resource_access::translation_store::{
        TranslationWriteLock, atomic_write_bytes, lock, state_folder,
    },
    utilities::editorial::SnapshotId,
};
use anyhow::{Context, Result, ensure};
use std::{fs, path::Path};

pub const INSTRUCTIONS_FILE: &str = "manual-instructions.md";

const BOOK_PARTS: &[&str] = &[".iriebook", "translations"];
const EDITION_PARTS: &[&str] = &[".iriebook", "translation"];

/// Which of the two homes is being read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstructionLevel {
    Book,
    Edition,
}

/// Exact guidance text with the hash it was read at. The hash is the concurrency token; it is
/// never a file path and never an identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstructionText {
    pub text: String,
    pub hash: SnapshotId,
}

pub struct InstructionStore;

impl InstructionStore {
    pub fn read(
        level: InstructionLevel,
        source: &Path,
        edition: &Path,
    ) -> Result<Option<InstructionText>> {
        let Some(folder) = state_folder_for(level, source, edition, false)? else {
            return Ok(None);
        };
        match fs::symlink_metadata(folder.join(INSTRUCTIONS_FILE)) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
            Ok(metadata) => {
                ensure!(
                    metadata.file_type().is_file(),
                    "Manual instructions must be a regular file, not a symlink"
                );
                read_text(&folder.join(INSTRUCTIONS_FILE)).map(Some)
            }
        }
    }

    /// Replace the guidance if, and only if, it still matches `expected`. Empty text removes
    /// the file; the caller receives `None` in that case.
    pub fn write(
        level: InstructionLevel,
        source: &Path,
        edition: &Path,
        expected: Option<&SnapshotId>,
        text: &str,
    ) -> Result<Option<InstructionText>> {
        let folder = state_folder_for(level, source, edition, true)?
            .context("Manual instruction storage is unavailable")?;
        let _lock = writer_lock(level, source, edition)?;
        let current = match fs::symlink_metadata(folder.join(INSTRUCTIONS_FILE)) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
            Ok(metadata) => {
                ensure!(
                    metadata.file_type().is_file(),
                    "Manual instructions must be a regular file, not a symlink"
                );
                Some(read_text(&folder.join(INSTRUCTIONS_FILE))?)
            }
        };
        ensure!(
            current.as_ref().map(|read| &read.hash) == expected,
            "Manual instructions changed since they were loaded; reload and reconcile explicitly"
        );

        if text.trim().is_empty() {
            match fs::remove_file(folder.join(INSTRUCTIONS_FILE)) {
                Ok(()) => {
                    #[cfg(unix)]
                    fs::File::open(&folder)?.sync_all()?;
                    Ok(None)
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(error.into()),
            }
        } else {
            atomic_write_bytes(
                &folder.join(INSTRUCTIONS_FILE),
                text.as_bytes(),
                current.is_some(),
            )
            .context("Failed to publish manual instructions")?;
            Ok(Some(InstructionText {
                text: text.to_owned(),
                hash: SnapshotId::for_text(text),
            }))
        }
    }
}

fn state_folder_for(
    level: InstructionLevel,
    source: &Path,
    edition: &Path,
    create: bool,
) -> Result<Option<std::path::PathBuf>> {
    let (book, parts) = match level {
        InstructionLevel::Book => (source, BOOK_PARTS),
        InstructionLevel::Edition => (edition, EDITION_PARTS),
    };
    state_folder(book, parts, create)
}

fn writer_lock(
    level: InstructionLevel,
    source: &Path,
    edition: &Path,
) -> Result<TranslationWriteLock> {
    let book = match level {
        InstructionLevel::Book => source,
        InstructionLevel::Edition => edition,
    };
    let root = state_folder(book, &[".iriebook"], false)?.context("Book storage is missing")?;
    lock(&root)
}

fn read_text(path: &Path) -> Result<InstructionText> {
    let text = fs::read_to_string(path).with_context(|| {
        format!(
            "Manual instructions are not valid UTF-8: {}",
            path.display()
        )
    })?;
    Ok(InstructionText {
        hash: SnapshotId::for_text(&text),
        text,
    })
}
