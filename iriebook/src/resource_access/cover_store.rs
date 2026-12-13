//! Durable book-local cover configuration, exports, and recovery.

use super::cover_artifacts;
use super::state_write;
use crate::resource_access::file;
use crate::utilities::cover_storage::{COVER_CONFIG_PATH, CoverConfig, PrintedEdgesLastExport};
use crate::utilities::error::IrieBookError;
use crate::utilities::hash::sha256_hex_bytes;
use crate::utilities::types::PdfPageProfile;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn cover_root(book_path: &Path) -> PathBuf {
    file::get_book_folder(book_path).join(".iriebook/covers")
}

pub fn config_path(book_path: &Path) -> PathBuf {
    file::get_book_folder(book_path).join(COVER_CONFIG_PATH)
}

const COVER_TRANSIENT_RULES: &[&str] = &["exports/", "previews/", "stages/"];

/// Writer ownership for durable cover state.
///
/// Config writes take this lock. Generated previews and exports remain
/// transient artifacts; only the durable config is serialized here.
pub(crate) type CoverWriteLock = state_write::StateWriteLock;

/// Acquire the book-local cover writer lock and ensure local ignore rules.
pub(crate) fn lock_cover_store(book_path: &Path) -> Result<CoverWriteLock, IrieBookError> {
    let root = cover_root(book_path);
    ensure_safe_under_book(book_path, &root)?;
    let lock = state_write::lock_state_folder(&root, COVER_TRANSIENT_RULES)
        .map_err(cover_state_write_error)?;
    ensure_safe_under_book(book_path, &root)?;
    recover_book_wraps(book_path)?;
    Ok(lock)
}

/// Recover pending exports before another operation can change the config
/// hash used to determine whether the exported PDF was committed.
fn recover_book_wraps(book_path: &Path) -> Result<(), IrieBookError> {
    let exports = cover_root(book_path).join("exports");
    let directories = std::iter::once(exports.clone()).chain(
        crate::utilities::types::PdfPageProfile::ALL
            .map(|profile| exports.join(profile.path_key())),
    );
    for directory in directories {
        let pending = directory.join(".wrap.pending");
        ensure_safe_under_book(book_path, &pending)?;
        if pending.is_file() {
            let destination = directory.join("wrap.pdf");
            let backup = directory.join(".wrap.previous.pdf");
            ensure_safe_under_book(book_path, &destination)?;
            ensure_safe_under_book(book_path, &backup)?;
            recover_interrupted_export(book_path, &destination, &backup, &pending)?;
        }
    }
    Ok(())
}

fn cover_state_write_error(error: state_write::StateWriteError) -> IrieBookError {
    match error {
        state_write::StateWriteError::Busy { path } => IrieBookError::CoverStorage(format!(
            "cover state is being written by another operation; retry after it finishes: {}",
            path.display()
        )),
        other => IrieBookError::CoverStorage(other.to_string()),
    }
}

/// Create the cover folder and its local ignore rules without a durable write.
pub fn ensure_cover_store(book_path: &Path) -> Result<(), IrieBookError> {
    let _lock = lock_cover_store(book_path)?;
    Ok(())
}

pub fn load_cover_config(book_path: &Path) -> Result<Option<CoverConfig>, IrieBookError> {
    let path = config_path(book_path);
    ensure_safe_under_book(book_path, &path)?;
    if !path.is_file() {
        return Ok(None);
    }
    let bytes = fs::read(&path).map_err(|source| IrieBookError::FileRead {
        path: path.display().to_string(),
        source,
    })?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|error| {
        IrieBookError::CoverStorage(format!("{} is not valid JSON: {error}", path.display()))
    })?;
    if value.get("template").is_some() {
        return Err(IrieBookError::CoverStorage(format!(
            "{} was saved by the book-local template build; delete it and choose a design again",
            path.display()
        )));
    }
    let config: CoverConfig = serde_json::from_value(value).map_err(|error| {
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
    write_cover_config_unlocked(book_path, config)
}

pub fn save_profile_wrap(
    book_path: &Path,
    profile: crate::utilities::types::PdfPageProfile,
    print_setup: crate::utilities::cover_storage::CoverPrintSetup,
    interior_page_count: Option<u32>,
) -> Result<(), IrieBookError> {
    let _lock = lock_cover_store(book_path)?;
    let mut config = load_cover_config(book_path)?
        .ok_or_else(|| IrieBookError::CoverStorage("Choose a cover design first".into()))?;
    let previous = config.pdf_profiles.remove(&profile);
    let last_export = previous.as_ref().and_then(|wrap| wrap.last_export.clone());
    let last_printed_edges = previous
        .as_ref()
        .and_then(|wrap| wrap.last_printed_edges.clone());
    config.pdf_profiles.insert(
        profile,
        crate::utilities::cover_storage::ProfileWrap {
            print_setup,
            interior_page_count,
            last_export,
            last_printed_edges,
        },
    );
    config.validate().map_err(IrieBookError::CoverStorage)?;
    write_cover_config_unlocked(book_path, &config)?;
    Ok(())
}

fn write_cover_config_unlocked(
    book_path: &Path,
    config: &CoverConfig,
) -> Result<PathBuf, IrieBookError> {
    let path = config_path(book_path);
    let bytes = serde_json::to_vec_pretty(config)
        .map_err(|error| IrieBookError::CoverStorage(error.to_string()))?;
    write_atomic(book_path, &path, &bytes)?;
    Ok(path)
}

/// Publish a validated wrap and its last-export config as one durable step.
///
/// The previous PDF is restored if either the publish or the config write fails,
/// so a snapshot never points at a different export than the one on disk.
pub fn commit_wrap_export(
    book_path: &Path,
    temporary: &Path,
    destination: &Path,
    expected: &CoverConfig,
    config: &CoverConfig,
) -> Result<PathBuf, IrieBookError> {
    config.validate().map_err(IrieBookError::CoverStorage)?;
    let _lock = lock_cover_store(book_path)?;
    let current = load_cover_config(book_path)?.ok_or_else(|| {
        IrieBookError::CoverStorage("cover config disappeared during export".to_string())
    })?;
    if &current != expected {
        return Err(IrieBookError::CoverExportConflict(
            "cover config changed since the export began; retry the export".to_string(),
        ));
    }
    ensure_safe_under_book(book_path, temporary)?;
    ensure_safe_under_book(book_path, destination)?;
    let parent = destination.parent().ok_or_else(|| {
        IrieBookError::CoverStorage(format!(
            "wrap destination {} has no parent folder",
            destination.display()
        ))
    })?;
    let backup = parent.join(".wrap.previous.pdf");
    let pending = parent.join(".wrap.pending");
    recover_interrupted_export(book_path, destination, &backup, &pending)?;
    let had_previous = destination.is_file();
    write_pending(&pending, &pending_contents(config, had_previous)?)?;
    if had_previous {
        fs::rename(destination, &backup).map_err(|source| IrieBookError::FileWrite {
            path: destination.display().to_string(),
            source,
        })?;
    }
    if let Err(error) = cover_artifacts::publish_generated(book_path, temporary, destination) {
        return rollback_or_report(error, destination, &backup, &pending, had_previous);
    }
    if let Err(error) = write_cover_config_unlocked(book_path, config) {
        return rollback_or_report(error, destination, &backup, &pending, had_previous);
    }
    if backup.is_file() {
        fs::remove_file(&backup).map_err(|source| IrieBookError::FileWrite {
            path: backup.display().to_string(),
            source,
        })?;
    }
    fs::remove_file(&pending).map_err(|source| IrieBookError::FileWrite {
        path: pending.display().to_string(),
        source,
    })?;
    sync_parent(parent);
    Ok(destination.to_path_buf())
}

/// Publish a validated `printed_edges.pdf` and record its own snapshot.
///
/// The wrap config was already written by the wrap commit. This takes the same
/// lock, publishes the artifact, and updates only the edge record, so a
/// concurrent setup save cannot be lost.
pub fn commit_printed_edges(
    book_path: &Path,
    temporary: &Path,
    destination: &Path,
    profile: Option<PdfPageProfile>,
    last: PrintedEdgesLastExport,
) -> Result<PathBuf, IrieBookError> {
    let _lock = lock_cover_store(book_path)?;
    let mut config = load_cover_config(book_path)?.ok_or_else(|| {
        IrieBookError::CoverStorage("cover config disappeared before the edge export".into())
    })?;
    match profile {
        Some(profile) => {
            let wrap = config.pdf_profiles.get_mut(&profile).ok_or_else(|| {
                IrieBookError::CoverStorage(format!(
                    "the {} print setup is missing before the edge export",
                    profile.label()
                ))
            })?;
            wrap.last_printed_edges = Some(last);
        }
        None => config.last_printed_edges = Some(last),
    }
    config.validate().map_err(IrieBookError::CoverStorage)?;
    ensure_safe_under_book(book_path, temporary)?;
    ensure_safe_under_book(book_path, destination)?;
    cover_artifacts::publish_generated(book_path, temporary, destination)?;
    write_cover_config_unlocked(book_path, &config)?;
    if let Some(parent) = destination.parent() {
        sync_parent(parent);
    }
    Ok(destination.to_path_buf())
}

fn rollback_or_report(
    failure: IrieBookError,
    destination: &Path,
    backup: &Path,
    pending: &Path,
    had_previous: bool,
) -> Result<PathBuf, IrieBookError> {
    match rollback_export(destination, backup, pending, had_previous) {
        Ok(()) => Err(failure),
        Err(rollback) => Err(IrieBookError::CoverStorage(format!(
            "export failed ({failure}); rollback failed ({rollback}); recovery marker retained"
        ))),
    }
}

fn rollback_export(
    destination: &Path,
    backup: &Path,
    pending: &Path,
    had_previous: bool,
) -> Result<(), IrieBookError> {
    if had_previous {
        fs::rename(backup, destination).map_err(|source| IrieBookError::FileWrite {
            path: destination.display().to_string(),
            source,
        })?;
    } else if destination.is_file() {
        fs::remove_file(destination).map_err(|source| IrieBookError::FileWrite {
            path: destination.display().to_string(),
            source,
        })?;
    }
    if backup.is_file() {
        fs::remove_file(backup).map_err(|source| IrieBookError::FileWrite {
            path: backup.display().to_string(),
            source,
        })?;
    }
    fs::remove_file(pending).map_err(|source| IrieBookError::FileWrite {
        path: pending.display().to_string(),
        source,
    })?;
    if let Some(parent) = destination.parent() {
        sync_parent(parent);
    }
    Ok(())
}

fn pending_contents(config: &CoverConfig, had_previous: bool) -> Result<String, IrieBookError> {
    let bytes = serde_json::to_vec(config)
        .map_err(|error| IrieBookError::CoverStorage(error.to_string()))?;
    Ok(format!(
        "{}\n{}",
        sha256_hex_bytes(&bytes),
        if had_previous { "1" } else { "0" }
    ))
}

fn write_pending(path: &Path, contents: &str) -> Result<(), IrieBookError> {
    let mut file = File::create(path).map_err(|source| IrieBookError::FileWrite {
        path: path.display().to_string(),
        source,
    })?;
    file.write_all(contents.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|source| IrieBookError::FileWrite {
            path: path.display().to_string(),
            source,
        })
}

fn recover_interrupted_export(
    book_path: &Path,
    destination: &Path,
    backup: &Path,
    pending: &Path,
) -> Result<(), IrieBookError> {
    if !pending.is_file() {
        return Ok(());
    }
    let contents = fs::read_to_string(pending).map_err(|source| IrieBookError::FileRead {
        path: pending.display().to_string(),
        source,
    })?;
    let (committed_hash, had_previous) = contents
        .split_once('\n')
        .map(|(hash, flag)| (hash.trim(), flag.trim() == "1"))
        .unwrap_or(("", true));
    let current_hash = load_cover_config(book_path)?
        .map(|config| {
            let bytes = serde_json::to_vec(&config)
                .map_err(|error| IrieBookError::CoverStorage(error.to_string()))?;
            Ok::<String, IrieBookError>(sha256_hex_bytes(&bytes))
        })
        .transpose()?;
    if current_hash.as_deref() == Some(committed_hash) {
        // The new snapshot committed; the new PDF is authoritative.
        if backup.is_file() {
            fs::remove_file(backup).map_err(|source| IrieBookError::FileWrite {
                path: backup.display().to_string(),
                source,
            })?;
        }
    } else if backup.is_file() {
        fs::rename(backup, destination).map_err(|source| IrieBookError::FileWrite {
            path: destination.display().to_string(),
            source,
        })?;
    } else if !had_previous && destination.is_file() {
        fs::remove_file(destination).map_err(|source| IrieBookError::FileWrite {
            path: destination.display().to_string(),
            source,
        })?;
    }
    fs::remove_file(pending).map_err(|source| IrieBookError::FileWrite {
        path: pending.display().to_string(),
        source,
    })?;
    if let Some(parent) = destination.parent() {
        sync_parent(parent);
    }
    Ok(())
}

fn sync_parent(parent: &Path) {
    #[cfg(unix)]
    if let Ok(folder) = File::open(parent) {
        let _ = folder.sync_all();
    }
}

pub(crate) fn ensure_safe_under_book(book_path: &Path, path: &Path) -> Result<(), IrieBookError> {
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
    let guard = |candidate: &Path| ensure_safe_under_book(book_path, candidate);
    super::atomic_write::write(path, bytes, Some(&guard))
}

#[cfg(test)]
#[path = "cover_store_lock_tests.rs"]
mod lock_tests;

#[cfg(test)]
#[path = "cover_store_tests.rs"]
mod tests;
