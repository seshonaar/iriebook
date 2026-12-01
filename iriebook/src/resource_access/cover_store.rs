//! Durable book-local cover configuration and template copy.

use super::cover_artifacts;
use super::state_write;
use crate::resource_access::file;
use crate::utilities::cover_starter;
use crate::utilities::cover_storage::{
    COVER_CONFIG_PATH, COVER_TEMPLATE_PATH, CoverConfig, CoverTemplateRef,
};
use crate::utilities::error::IrieBookError;
use crate::utilities::hash::sha256_hex_bytes;
use std::fs::{self, File};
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

const COVER_TRANSIENT_RULES: &[&str] = &["exports/", "previews/", "stages/"];

/// Writer ownership for durable cover state.
///
/// Config and template writes take this lock. Generated previews and exports
/// remain transient artifacts; only the durable pair is serialized here.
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
        .ok_or_else(|| IrieBookError::CoverStorage("Choose a cover template first".into()))?;
    let last_export = config
        .pdf_profiles
        .remove(&profile)
        .and_then(|wrap| wrap.last_export);
    config.pdf_profiles.insert(
        profile,
        crate::utilities::cover_storage::ProfileWrap {
            print_setup,
            interior_page_count,
            last_export,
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

pub fn can_create_starter(book_path: &Path) -> Result<bool, IrieBookError> {
    for path in [config_path(book_path), template_path(book_path)] {
        ensure_safe_under_book(book_path, &path)?;
        if path
            .try_exists()
            .map_err(|source| IrieBookError::FileRead {
                path: path.display().to_string(),
                source,
            })?
        {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Clone the built-in starter only into a book with no existing cover template.
pub fn create_starter_template(book_path: &Path) -> Result<bool, IrieBookError> {
    let _lock = lock_cover_store(book_path)?;
    if !can_create_starter(book_path)? {
        return Ok(false);
    }

    let bytes = cover_starter::template_bytes();
    let destination = template_path(book_path);
    let write_error = |source| IrieBookError::FileWrite {
        path: destination.display().to_string(),
        source,
    };
    let mut temporary = tempfile::Builder::new()
        .prefix(".template.designcraft.tmp-")
        .tempfile_in(cover_root(book_path))
        .map_err(write_error)?;
    temporary.write_all(bytes).map_err(write_error)?;
    temporary.as_file().sync_all().map_err(write_error)?;
    temporary
        .persist_noclobber(&destination)
        .map_err(|error| write_error(error.error))?;

    if let Err(error) = write_cover_config_unlocked(book_path, &cover_starter::config()) {
        // A parent-sync failure can occur after the config was published.
        // Only roll back an unregistered copy that still contains our bytes.
        if matches!(config_path(book_path).try_exists(), Ok(false))
            && fs::read(&destination).is_ok_and(|found| found == bytes)
        {
            fs::remove_file(&destination).map_err(write_error)?;
        }
        return Err(error);
    }
    Ok(true)
}

/// Register edits made to the book-local template in DesignCraft.
pub fn refresh_template(book_path: &Path) -> Result<(), IrieBookError> {
    let _lock = lock_cover_store(book_path)?;
    let mut config = load_cover_config(book_path)?
        .ok_or_else(|| IrieBookError::CoverStorage("Choose or create a template first".into()))?;
    let path = resolve_template_file(book_path, &config.template)?;
    config.template.sha256 = template_digest(&path)?;
    write_cover_config_unlocked(book_path, &config)?;
    Ok(())
}

/// Register a new book-local design without changing any print settings.
pub fn import_template(book_path: &Path, source: &Path) -> Result<(), IrieBookError> {
    let bytes = fs::read(source).map_err(|error| IrieBookError::FileRead {
        path: source.display().to_string(),
        source: error,
    })?;
    let _lock = lock_cover_store(book_path)?;
    let mut config = load_cover_config(book_path)?.unwrap_or_else(cover_starter::config);
    // Validate a separate copy before switching the config. Never overwrite
    // the previously registered template, which may contain local edits.
    let root = cover_root(book_path);
    let write_error = |source| IrieBookError::FileWrite {
        path: root.display().to_string(),
        source,
    };
    let mut copy = tempfile::Builder::new()
        .prefix("template-")
        .suffix(".designcraft")
        .tempfile_in(&root)
        .map_err(write_error)?;
    copy.write_all(&bytes).map_err(write_error)?;
    copy.as_file().sync_all().map_err(write_error)?;
    super::designcraft::validate_template_archive(copy.path())?;
    let name = copy.path().file_name().expect("imported template filename");
    config.template = CoverTemplateRef {
        path: format!(".iriebook/covers/{}", name.to_string_lossy()),
        sha256: sha256_hex_bytes(&bytes),
    };
    copy.keep().map_err(|error| write_error(error.error))?;
    write_cover_config_unlocked(book_path, &config)?;
    Ok(())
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
    let canonical = resolve_template_file(book_path, template)?;
    let actual = template_digest(&canonical)?;
    if actual != template.sha256 {
        return Err(IrieBookError::CoverStorage(format!(
            "cover template {} has changed (expected {}, found {})",
            template.path, template.sha256, actual
        )));
    }
    Ok(canonical)
}

pub fn resolve_template_file(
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
    if !canonical.is_file() {
        return Err(IrieBookError::CoverStorage(
            "Cover template is not a file".into(),
        ));
    }
    Ok(canonical)
}

fn template_digest(path: &Path) -> Result<String, IrieBookError> {
    fs::read(path)
        .map(|bytes| sha256_hex_bytes(&bytes))
        .map_err(|source| IrieBookError::FileRead {
            path: path.display().to_string(),
            source,
        })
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
