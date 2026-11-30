//! Versioned, human-readable translation manifests with atomic publication.
//!
//! Locks serialize cooperating writers across processes. Compare-before-save also
//! detects edits made since a caller loaded its baseline. Readers see complete files.
//! External editors do not participate in locks: Refresh/reconciliation must still
//! precede writes, and simultaneous noncooperating filesystem edits cannot be prevented.

use crate::utilities::translation::{EditionManifest, SourceProject, TRANSLATION_FORMAT_VERSION};
use anyhow::{Context, Result, ensure};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    error::Error,
    fmt,
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::Builder;

const SOURCE_STATE: &[&str] = &[".iriebook", "translations"];
const EDITION_STATE: &[&str] = &[".iriebook", "translation"];

#[cfg(test)]
#[path = "translation_store_lock_tests.rs"]
mod lock_tests;

pub struct TranslationStore;

impl TranslationStore {
    pub fn load_source(book_folder: &Path) -> Result<Option<SourceProject>> {
        let Some(folder) = state_folder(book_folder, SOURCE_STATE, false)? else {
            return Ok(None);
        };
        let project: Option<SourceProject> = read_manifest(&folder.join("project.json"))?;
        if let Some(project) = &project {
            project.validate()?;
        }
        Ok(project)
    }

    pub fn initialize_source(manuscript: &Path) -> Result<SourceProject> {
        let book = manuscript
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let filename = manuscript
            .file_name()
            .and_then(|v| v.to_str())
            .context("Manuscript filename must be UTF-8")?;
        let candidate = SourceProject::new(filename.into())?;
        ensure_regular_file(manuscript)?;
        let folder = state_folder(book, SOURCE_STATE, true)?.unwrap();
        let _lock = lock(folder.parent().unwrap())?;
        for folder in book.ancestors().filter(|p| !p.as_os_str().is_empty()) {
            ensure!(
                Self::load_edition(folder)?.is_none()
                    && !folder
                        .join(".iriebook/translation/pending.json")
                        .try_exists()?,
                "A translation edition or its assets cannot become an original source"
            );
        }
        if let Some(existing) = Self::load_source(book)? {
            ensure!(
                existing.manuscript == filename,
                "Source identity already belongs to a different manuscript"
            );
            return Ok(existing);
        }
        atomic_write(&folder.join("project.json"), &candidate, false)?;
        Ok(candidate)
    }

    pub fn load_edition(book_folder: &Path) -> Result<Option<EditionManifest>> {
        let Some(folder) = state_folder(book_folder, EDITION_STATE, false)? else {
            return Ok(None);
        };
        let edition: Option<EditionManifest> = read_manifest(&folder.join("edition.json"))?;
        if let Some(edition) = &edition {
            edition.validate()?;
        }
        Ok(edition)
    }

    /// Called by creation orchestration after independent assets/manuscript are ready.
    /// A complete edition manifest is published last; never replaces an existing one.
    pub fn create_edition(book_folder: &Path, edition: &EditionManifest) -> Result<()> {
        edition.validate()?;
        ensure_regular_file(&book_folder.join(&edition.manuscript))?;
        let folder = state_folder(book_folder, EDITION_STATE, true)?.unwrap();
        let _lock = lock(folder.parent().unwrap())?;
        ensure!(
            Self::load_source(book_folder)?.is_none(),
            "An original source cannot become a translation edition"
        );
        atomic_write(&folder.join("edition.json"), edition, false)
    }

    pub fn save_edition(
        book_folder: &Path,
        expected: &EditionManifest,
        updated: &EditionManifest,
    ) -> Result<()> {
        expected.validate()?;
        updated.validate()?;
        ensure!(
            expected.edition_id == updated.edition_id
                && expected.source_id == updated.source_id
                && expected.manuscript == updated.manuscript,
            "Edition identity, lineage, and manuscript cannot be changed by a manifest save"
        );
        let folder =
            state_folder(book_folder, EDITION_STATE, false)?.context("Edition state is missing")?;
        let _lock = lock(folder.parent().unwrap())?;
        let current = Self::load_edition(book_folder)?.context("Edition manifest is missing")?;
        ensure!(
            &current == expected,
            "Edition changed since it was loaded; Refresh and reconcile before saving"
        );
        atomic_write(&folder.join("edition.json"), updated, true)
    }
}

pub(super) fn ensure_regular_file(path: &Path) -> Result<()> {
    ensure!(
        fs::symlink_metadata(path)?.file_type().is_file(),
        "Expected a regular file, not a symlink: {}",
        path.display()
    );
    Ok(())
}

pub(super) fn state_folder(book: &Path, parts: &[&str], create: bool) -> Result<Option<PathBuf>> {
    ensure!(
        fs::symlink_metadata(book)?.file_type().is_dir(),
        "Book folder must be a directory, not a symlink"
    );
    let mut folder = book.to_path_buf();
    for part in parts {
        folder.push(part);
        match fs::symlink_metadata(&folder) {
            Ok(metadata) => ensure!(
                metadata.file_type().is_dir(),
                "Translation storage must be a directory, not a symlink: {}",
                folder.display()
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if !create {
                    return Ok(None);
                }
                match fs::create_dir(&folder) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        ensure!(
                            fs::symlink_metadata(&folder)?.file_type().is_dir(),
                            "Translation storage is not a directory"
                        );
                    }
                    Err(e) => return Err(e.into()),
                }
                #[cfg(unix)]
                File::open(folder.parent().context("State directory has no parent")?)?
                    .sync_all()?;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(Some(folder))
}

/// The writer lease is held by another cooperating operation. This is a typed, retryable
/// condition, not a storage failure; readers and writers both currently take the same lease.
#[derive(Debug)]
pub(crate) struct TranslationLockBusy {
    path: PathBuf,
}

impl fmt::Display for TranslationLockBusy {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "Translation state is being written by another operation; retry after it finishes: {}",
            self.path.display()
        )
    }
}

impl Error for TranslationLockBusy {}

pub(super) struct TranslationWriteLock(File);

impl Drop for TranslationWriteLock {
    fn drop(&mut self) {
        // fork/dup may retain the same open-file description. Closing only our
        // descriptor need not release the lock; explicitly end writer ownership.
        let _ = self.0.unlock();
    }
}

pub(super) fn lock(folder: &Path) -> Result<TranslationWriteLock> {
    lock_tagged(folder, "unattributed")
}

pub(super) fn lock_tagged(folder: &Path, tag: &str) -> Result<TranslationWriteLock> {
    let path = folder.join(".write.lock");
    tracing::info!(tag, path = %path.display(), "translation write lock metadata checking for {}", tag);
    match fs::symlink_metadata(&path) {
        Ok(m) => ensure!(
            m.file_type().is_file(),
            "Translation lock must be a regular file"
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    tracing::info!(tag, path = %path.display(), "translation write lock opening for {}", tag);
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&path)?;
    tracing::info!(tag, path = %path.display(), "translation write lock opened for {}", tag);
    tracing::info!(tag, path = %path.display(), "translation write lock try_lock calling for {}", tag);
    match file.try_lock() {
        Ok(()) => {
            tracing::info!(tag, path = %path.display(), "translation write lock try_lock returned ok for {}", tag);
        }
        Err(std::fs::TryLockError::WouldBlock) => {
            tracing::info!(tag, path = %path.display(), "translation write lock try_lock returned would_block for {}", tag);
            return Err(TranslationLockBusy { path }.into());
        }
        Err(std::fs::TryLockError::Error(error)) => {
            tracing::info!(tag, path = %path.display(), "translation write lock try_lock returned error for {}", tag);
            return Err(error.into());
        }
    }
    tracing::info!(tag, path = %path.display(), "translation write lock acquired for {}", tag);
    let guard = TranslationWriteLock(file);
    // Local-only artifacts are ignored even when the surrounding library is cloned.
    let ignore = folder.join(".gitignore");
    let existing = match fs::symlink_metadata(&ignore) {
        Ok(m) => {
            ensure!(
                m.file_type().is_file(),
                "Translation ignore rules must be a regular file"
            );
            Some(fs::read_to_string(&ignore)?)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let mut content = existing.clone().unwrap_or_default();
    for rule in [".write.lock", ".tmp-*", "**/.tmp-*", "drafts/"] {
        if !content.lines().any(|line| line == rule) {
            if !content.is_empty() && !content.ends_with('\n') {
                content.push('\n');
            }
            content.push_str(rule);
            content.push('\n');
        }
    }
    if existing.as_ref() != Some(&content) {
        let mut temp = Builder::new().prefix(".tmp-").tempfile_in(folder)?;
        temp.write_all(content.as_bytes())?;
        temp.as_file().sync_all()?;
        if existing.is_some() {
            temp.persist(&ignore)?;
        } else {
            temp.persist_noclobber(&ignore)?;
        }
        #[cfg(unix)]
        File::open(folder)?.sync_all()?;
    }
    // Scope exit explicitly unlocks; the OS also releases locks after a crash.
    // Never unlink a live lock inode.
    Ok(guard)
}

/// The format version a record type owns. The TYPE chooses its version, so a caller cannot pair
/// a record with another family's constant — the mismatch that once made every operation
/// unreadable while compiling cleanly.
pub(super) trait VersionedFile {
    const FORMAT_VERSION: u32;
}

impl VersionedFile for SourceProject {
    const FORMAT_VERSION: u32 = TRANSLATION_FORMAT_VERSION;
}
impl VersionedFile for EditionManifest {
    const FORMAT_VERSION: u32 = TRANSLATION_FORMAT_VERSION;
}
impl VersionedFile for crate::utilities::chapter_operations::ChapterOperation {
    const FORMAT_VERSION: u32 =
        crate::utilities::chapter_operations::CHAPTER_OPERATION_FORMAT_VERSION;
}
impl VersionedFile for crate::utilities::translation_knowledge::KnowledgeFile {
    const FORMAT_VERSION: u32 = crate::utilities::translation_knowledge::KNOWLEDGE_FORMAT_VERSION;
}
impl VersionedFile for crate::utilities::editorial::EditorialState {
    const FORMAT_VERSION: u32 = TRANSLATION_FORMAT_VERSION;
}
impl VersionedFile for crate::utilities::editorial::PendingEditorialWrite {
    const FORMAT_VERSION: u32 = TRANSLATION_FORMAT_VERSION;
}
impl VersionedFile for crate::utilities::editorial_drafts::DraftCheckpoint {
    const FORMAT_VERSION: u32 = TRANSLATION_FORMAT_VERSION;
}
impl VersionedFile for crate::utilities::editorial_drafts::RefreshReview {
    const FORMAT_VERSION: u32 = TRANSLATION_FORMAT_VERSION;
}

/// Read a versioned JSON file. Each record type carries its own version, so the pairing is
/// decided by the type rather than by an argument a caller could get wrong.
pub(super) fn read_manifest<T: DeserializeOwned + VersionedFile>(path: &Path) -> Result<Option<T>> {
    let expected_version = T::FORMAT_VERSION;
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
        Ok(m) => ensure!(
            m.file_type().is_file(),
            "Manifest must be a regular file: {}",
            path.display()
        ),
    }
    let bytes = fs::read(path)?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).with_context(|| {
        format!(
            "Malformed or conflicted translation manifest: {}",
            path.display()
        )
    })?;
    let version = value
        .get("format_version")
        .and_then(|v| v.as_u64())
        .context("Translation manifest requires an integer format_version")?;
    let version = u32::try_from(version).context("Unsupported format version")?;
    ensure!(
        version == expected_version,
        "Unsupported format version {version} in {}; this build supports {expected_version}",
        path.display()
    );
    // Deserialize the original bytes to reject duplicate fields, not just unknown fields.
    Ok(Some(serde_json::from_slice(&bytes).with_context(|| {
        format!("Invalid translation manifest: {}", path.display())
    })?))
}

pub(super) fn atomic_write(path: &Path, value: &impl Serialize, replace: bool) -> Result<()> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    atomic_write_bytes(path, &bytes, replace)
}

pub(super) fn atomic_write_bytes(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    let folder = path.parent().context("Manifest has no parent")?;
    let mut temp = Builder::new().prefix(".tmp-").tempfile_in(folder)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    if replace {
        ensure_regular_file(path)?;
        temp.persist(path)?;
    } else {
        temp.persist_noclobber(path)?;
    }
    // Unix supports syncing directories to durably publish the renamed entry.
    #[cfg(unix)]
    File::open(folder)?.sync_all()?;
    Ok(())
}
