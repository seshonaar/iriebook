//! Durable book-local cover configuration, local export receipts, and recovery.

use super::cover_artifacts;
use super::state_write;
use crate::resource_access::file;
use crate::utilities::cover_storage::{
    COVER_CONFIG_PATH, COVER_MEASUREMENTS_FILENAME, COVER_RECEIPTS_PATH, CoverConfig,
    CoverDesignRef, CoverLastExport, CoverPrintSetup, CoverReceipts, CoverState,
    PrintedEdgesLastExport, ProfileReceipts, ProfileWrap,
};
use crate::utilities::error::IrieBookError;
use crate::utilities::hash::sha256_hex_bytes;
use crate::utilities::types::PdfPageProfile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn cover_root(book_path: &Path) -> PathBuf {
    file::get_book_folder(book_path).join(".iriebook/covers")
}

pub fn config_path(book_path: &Path) -> PathBuf {
    file::get_book_folder(book_path).join(COVER_CONFIG_PATH)
}

pub fn receipts_path(book_path: &Path) -> PathBuf {
    file::get_book_folder(book_path).join(COVER_RECEIPTS_PATH)
}

const COVER_TRANSIENT_RULES: &[&str] = &["exports/", "previews/", "stages/"];

/// Writer ownership for durable cover state and local export receipts.
///
/// Config writes take this lock. Generated previews and exports remain
/// transient artifacts; the durable config and its ignored receipts share one
/// serialized writer.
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

/// Recover pending exports before another operation can change the config or
/// receipts digest used to determine whether the exported PDF was committed.
fn recover_book_wraps(book_path: &Path) -> Result<(), IrieBookError> {
    let exports = cover_root(book_path).join("exports");
    let directories = std::iter::once(exports.clone())
        .chain(PdfPageProfile::ALL.map(|profile| exports.join(profile.path_key())));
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

/// Durable settings together with this machine's local export receipts.
pub fn load_cover_state(book_path: &Path) -> Result<Option<CoverState>, IrieBookError> {
    load_state_unlocked(book_path)
}

/// Durable, versioned cover settings only; local receipts stay out of this value.
pub fn load_cover_config(book_path: &Path) -> Result<Option<CoverConfig>, IrieBookError> {
    Ok(load_cover_state(book_path)?.map(|state| state.config))
}

/// This machine's local export receipts; absent or legacy inline records are
/// read transparently.
pub fn load_cover_receipts(book_path: &Path) -> Result<CoverReceipts, IrieBookError> {
    Ok(load_cover_state(book_path)?
        .map(|state| state.receipts)
        .unwrap_or_default())
}

fn load_state_unlocked(book_path: &Path) -> Result<Option<CoverState>, IrieBookError> {
    let Some((config, value)) = read_config_value_unlocked(book_path)? else {
        return Ok(None);
    };
    let receipts = read_receipts_unlocked(book_path, &value)?;
    Ok(Some(CoverState { config, receipts }))
}

fn read_config_value_unlocked(
    book_path: &Path,
) -> Result<Option<(CoverConfig, serde_json::Value)>, IrieBookError> {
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
    let config: CoverConfig = serde_json::from_value(value.clone()).map_err(|error| {
        IrieBookError::CoverStorage(format!(
            "{} is not a valid cover config: {error}",
            path.display()
        ))
    })?;
    config.validate().map_err(IrieBookError::CoverStorage)?;
    Ok(Some((config, value)))
}

fn read_receipts_unlocked(
    book_path: &Path,
    config_value: &serde_json::Value,
) -> Result<CoverReceipts, IrieBookError> {
    let path = receipts_path(book_path);
    ensure_safe_under_book(book_path, &path)?;
    let receipts = if path.is_file() {
        let bytes = fs::read(&path).map_err(|source| IrieBookError::FileRead {
            path: path.display().to_string(),
            source,
        })?;
        serde_json::from_slice(&bytes).map_err(|error| {
            IrieBookError::CoverStorage(format!(
                "{} is not valid export receipts: {error}",
                path.display()
            ))
        })?
    } else {
        legacy_receipts(config_value.clone())?
    };
    receipts.validate().map_err(IrieBookError::CoverStorage)?;
    Ok(receipts)
}

#[derive(Deserialize)]
struct LegacyCoverReceipts {
    #[serde(default)]
    last_export: Option<CoverLastExport>,
    #[serde(default)]
    last_printed_edges: Option<PrintedEdgesLastExport>,
    #[serde(default)]
    pdf_profiles: BTreeMap<PdfPageProfile, LegacyProfileReceipts>,
}

#[derive(Default, Deserialize)]
struct LegacyProfileReceipts {
    #[serde(default)]
    last_export: Option<CoverLastExport>,
    #[serde(default)]
    last_printed_edges: Option<PrintedEdgesLastExport>,
}

/// Older version-2 configs stored export records inline in `config.json`.
/// They remain readable and are migrated to the ignored receipts file on the
/// next durable write.
fn legacy_receipts(value: serde_json::Value) -> Result<CoverReceipts, IrieBookError> {
    let legacy: LegacyCoverReceipts = serde_json::from_value(value).map_err(|error| {
        IrieBookError::CoverStorage(format!(
            "cover config has invalid legacy export records: {error}"
        ))
    })?;
    let pdf_profiles = legacy
        .pdf_profiles
        .into_iter()
        .filter_map(|(profile, receipts)| {
            (receipts.last_export.is_some() || receipts.last_printed_edges.is_some()).then_some((
                profile,
                ProfileReceipts {
                    last_export: receipts.last_export,
                    last_printed_edges: receipts.last_printed_edges,
                },
            ))
        })
        .collect();
    Ok(CoverReceipts {
        last_export: legacy.last_export,
        last_printed_edges: legacy.last_printed_edges,
        pdf_profiles,
    })
}

fn write_config_file_unlocked(
    book_path: &Path,
    config: &CoverConfig,
) -> Result<PathBuf, IrieBookError> {
    config.validate().map_err(IrieBookError::CoverStorage)?;
    let path = config_path(book_path);
    let bytes = serde_json::to_vec_pretty(config)
        .map_err(|error| IrieBookError::CoverStorage(error.to_string()))?;
    write_atomic(book_path, &path, &bytes)?;
    Ok(path)
}

fn write_receipts_file_unlocked(
    book_path: &Path,
    receipts: &CoverReceipts,
) -> Result<PathBuf, IrieBookError> {
    receipts.validate().map_err(IrieBookError::CoverStorage)?;
    let path = receipts_path(book_path);
    let bytes = serde_json::to_vec_pretty(receipts)
        .map_err(|error| IrieBookError::CoverStorage(error.to_string()))?;
    write_atomic(book_path, &path, &bytes)?;
    Ok(path)
}

fn write_state_unlocked(book_path: &Path, state: &CoverState) -> Result<(), IrieBookError> {
    write_config_file_unlocked(book_path, &state.config)?;
    write_receipts_file_unlocked(book_path, &state.receipts)?;
    Ok(())
}

/// Preserve local receipts before a durable config write drops any legacy
/// inline receipt fields.
fn migrate_legacy_receipts_unlocked(book_path: &Path) -> Result<(), IrieBookError> {
    let path = receipts_path(book_path);
    ensure_safe_under_book(book_path, &path)?;
    if path.is_file() {
        return Ok(());
    }
    let Some(state) = load_state_unlocked(book_path)? else {
        return Ok(());
    };
    if !state.receipts.is_empty() {
        write_receipts_file_unlocked(book_path, &state.receipts)?;
    }
    Ok(())
}

fn write_config_preserving_receipts_unlocked(
    book_path: &Path,
    config: &CoverConfig,
) -> Result<PathBuf, IrieBookError> {
    migrate_legacy_receipts_unlocked(book_path)?;
    write_config_file_unlocked(book_path, config)
}

pub fn save_cover_config(book_path: &Path, config: &CoverConfig) -> Result<PathBuf, IrieBookError> {
    config.validate().map_err(IrieBookError::CoverStorage)?;
    let _lock = lock_cover_store(book_path)?;
    write_config_preserving_receipts_unlocked(book_path, config)
}

/// Replace only the local export receipts; durable settings are untouched.
pub fn save_cover_receipts(
    book_path: &Path,
    receipts: &CoverReceipts,
) -> Result<PathBuf, IrieBookError> {
    receipts.validate().map_err(IrieBookError::CoverStorage)?;
    let _lock = lock_cover_store(book_path)?;
    write_receipts_file_unlocked(book_path, receipts)
}

pub fn save_profile_wrap(
    book_path: &Path,
    profile: PdfPageProfile,
    print_setup: crate::utilities::cover_storage::CoverPrintSetup,
    interior_page_count: Option<u32>,
) -> Result<(), IrieBookError> {
    let _lock = lock_cover_store(book_path)?;
    let mut config = load_cover_config(book_path)?
        .ok_or_else(|| IrieBookError::CoverStorage("Choose a cover design first".into()))?;
    config.pdf_profiles.insert(
        profile,
        ProfileWrap {
            print_setup,
            interior_page_count,
        },
    );
    config.validate().map_err(IrieBookError::CoverStorage)?;
    write_config_preserving_receipts_unlocked(book_path, &config)?;
    Ok(())
}

/// Publish a validated wrap and its local export receipt as one durable step.
///
/// The previous PDF and state are restored if either publish or recording
/// fails, so a receipt never points at a different export than the one on disk.
pub fn commit_wrap_export(
    book_path: &Path,
    temporary: &Path,
    destination: &Path,
    expected: &CoverState,
    next: &CoverState,
) -> Result<PathBuf, IrieBookError> {
    commit_wrap_export_artifacts(book_path, temporary, destination, expected, next, None)
}

/// Publish `wrap.pdf`, its `wrap-measurements.txt` sidecar, and the local
/// receipt as one durable step. A sidecar or state failure restores both
/// previous artifacts together so measurements can never describe an older PDF.
pub fn commit_wrap_export_with_measurements(
    book_path: &Path,
    temporary: &Path,
    destination: &Path,
    expected: &CoverState,
    next: &CoverState,
    measurements: &[u8],
) -> Result<PathBuf, IrieBookError> {
    commit_wrap_export_artifacts(
        book_path,
        temporary,
        destination,
        expected,
        next,
        Some(measurements),
    )
}

fn commit_wrap_export_artifacts(
    book_path: &Path,
    temporary: &Path,
    destination: &Path,
    expected: &CoverState,
    next: &CoverState,
    measurements: Option<&[u8]>,
) -> Result<PathBuf, IrieBookError> {
    next.config
        .validate()
        .map_err(IrieBookError::CoverStorage)?;
    next.receipts
        .validate()
        .map_err(IrieBookError::CoverStorage)?;
    let _lock = lock_cover_store(book_path)?;
    let current = load_state_unlocked(book_path)?.ok_or_else(|| {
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
    let measurements_destination = destination.with_file_name(COVER_MEASUREMENTS_FILENAME);
    if measurements.is_some() {
        ensure_safe_under_book(book_path, &measurements_destination)?;
    }
    let backup = parent.join(".wrap.previous.pdf");
    let pending = parent.join(".wrap.pending");
    let measurements_backup = parent.join(".wrap-measurements.previous.txt");
    recover_interrupted_export(book_path, destination, &backup, &pending)?;
    let had_previous = destination.is_file();
    let writes_measurements = measurements.is_some();
    let had_previous_measurements = writes_measurements && measurements_destination.is_file();
    write_pending(
        &pending,
        &pending_contents_with_measurements(
            &current,
            next,
            had_previous,
            writes_measurements,
            had_previous_measurements,
        )?,
    )?;
    if had_previous {
        fs::rename(destination, &backup).map_err(|source| IrieBookError::FileWrite {
            path: destination.display().to_string(),
            source,
        })?;
    }
    if had_previous_measurements
        && let Err(error) = fs::rename(&measurements_destination, &measurements_backup)
    {
        return rollback_or_report_with(
            IrieBookError::FileWrite {
                path: measurements_destination.display().to_string(),
                source: error,
            },
            book_path,
            destination,
            &backup,
            &pending,
            had_previous,
            &current,
            Some(MeasurementBackup {
                destination: &measurements_destination,
                backup: &measurements_backup,
                had_previous: had_previous_measurements,
            }),
        );
    }
    let measurement_rollback = writes_measurements.then_some(MeasurementBackup {
        destination: &measurements_destination,
        backup: &measurements_backup,
        had_previous: had_previous_measurements,
    });
    if let Err(error) = cover_artifacts::publish_generated(book_path, temporary, destination) {
        return rollback_or_report_with(
            error,
            book_path,
            destination,
            &backup,
            &pending,
            had_previous,
            &current,
            measurement_rollback,
        );
    }
    if let Some(bytes) = measurements
        && let Err(error) = write_atomic(book_path, &measurements_destination, bytes)
    {
        return rollback_or_report_with(
            error,
            book_path,
            destination,
            &backup,
            &pending,
            had_previous,
            &current,
            measurement_rollback,
        );
    }
    if let Err(error) = write_state_unlocked(book_path, next) {
        return rollback_or_report_with(
            error,
            book_path,
            destination,
            &backup,
            &pending,
            had_previous,
            &current,
            measurement_rollback,
        );
    }
    if backup.is_file() {
        fs::remove_file(&backup).map_err(|source| IrieBookError::FileWrite {
            path: backup.display().to_string(),
            source,
        })?;
    }
    if measurements_backup.is_file() {
        fs::remove_file(&measurements_backup).map_err(|source| IrieBookError::FileWrite {
            path: measurements_backup.display().to_string(),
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

/// Publish a validated `printed_edges.pdf` and record its own receipt.
///
/// The wrap receipt was already written by the wrap commit. This takes the same
/// lock, publishes the artifact, and updates only the edge receipt, so a
/// concurrent setup save cannot be lost.
pub fn commit_printed_edges(
    book_path: &Path,
    temporary: &Path,
    destination: &Path,
    profile: Option<PdfPageProfile>,
    last: PrintedEdgesLastExport,
) -> Result<PathBuf, IrieBookError> {
    let _lock = lock_cover_store(book_path)?;
    let mut state = load_state_unlocked(book_path)?.ok_or_else(|| {
        IrieBookError::CoverStorage("cover config disappeared before the edge export".into())
    })?;
    match profile {
        Some(profile) => {
            if !state.config.pdf_profiles.contains_key(&profile) {
                return Err(IrieBookError::CoverStorage(format!(
                    "the {} print setup is missing before the edge export",
                    profile.label()
                )));
            }
            state
                .receipts
                .pdf_profiles
                .entry(profile)
                .or_default()
                .last_printed_edges = Some(last);
        }
        None => state.receipts.last_printed_edges = Some(last),
    }
    state
        .config
        .validate()
        .map_err(IrieBookError::CoverStorage)?;
    state
        .receipts
        .validate()
        .map_err(IrieBookError::CoverStorage)?;
    ensure_safe_under_book(book_path, temporary)?;
    ensure_safe_under_book(book_path, destination)?;
    cover_artifacts::publish_generated(book_path, temporary, destination)?;
    write_receipts_file_unlocked(book_path, &state.receipts)?;
    if let Some(parent) = destination.parent() {
        sync_parent(parent);
    }
    Ok(destination.to_path_buf())
}

/// The pre-split config shape, used only to compare a transient pending marker
/// written by a build before receipts moved out of `config.json`.
#[derive(Serialize)]
struct LegacyCoverConfigDigest<'a> {
    format: &'a str,
    version: u64,
    design: &'a CoverDesignRef,
    print_setup: &'a CoverPrintSetup,
    #[serde(skip_serializing_if = "Option::is_none")]
    interior_page_count: Option<u32>,
    last_export: &'a Option<CoverLastExport>,
    last_printed_edges: &'a Option<PrintedEdgesLastExport>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pdf_profiles: BTreeMap<PdfPageProfile, LegacyProfileWrapDigest<'a>>,
}

#[derive(Serialize)]
struct LegacyProfileWrapDigest<'a> {
    print_setup: &'a CoverPrintSetup,
    interior_page_count: Option<u32>,
    last_export: &'a Option<CoverLastExport>,
    last_printed_edges: &'a Option<PrintedEdgesLastExport>,
}

fn legacy_state_digest(state: &CoverState) -> Result<String, IrieBookError> {
    let none_export = None;
    let none_edges = None;
    let pdf_profiles = state
        .config
        .pdf_profiles
        .iter()
        .map(|(profile, wrap)| {
            let receipts = state.receipts.pdf_profiles.get(profile);
            (
                *profile,
                LegacyProfileWrapDigest {
                    print_setup: &wrap.print_setup,
                    interior_page_count: wrap.interior_page_count,
                    last_export: receipts
                        .map(|receipts| &receipts.last_export)
                        .unwrap_or(&none_export),
                    last_printed_edges: receipts
                        .map(|receipts| &receipts.last_printed_edges)
                        .unwrap_or(&none_edges),
                },
            )
        })
        .collect();
    let legacy = LegacyCoverConfigDigest {
        format: &state.config.format,
        version: state.config.version,
        design: &state.config.design,
        print_setup: &state.config.print_setup,
        interior_page_count: state.config.interior_page_count,
        last_export: &state.receipts.last_export,
        last_printed_edges: &state.receipts.last_printed_edges,
        pdf_profiles,
    };
    let bytes = serde_json::to_vec(&legacy)
        .map_err(|error| IrieBookError::CoverStorage(error.to_string()))?;
    Ok(sha256_hex_bytes(&bytes))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PendingWrapExport {
    committed: String,
    had_previous: bool,
    previous: CoverState,
    #[serde(default)]
    writes_measurements: bool,
    #[serde(default)]
    had_previous_measurements: bool,
}

fn state_digest(state: &CoverState) -> Result<String, IrieBookError> {
    let bytes = serde_json::to_vec(state)
        .map_err(|error| IrieBookError::CoverStorage(error.to_string()))?;
    Ok(sha256_hex_bytes(&bytes))
}

#[cfg(test)]
fn pending_contents(
    previous: &CoverState,
    next: &CoverState,
    had_previous: bool,
) -> Result<String, IrieBookError> {
    pending_contents_with_measurements(previous, next, had_previous, false, false)
}

fn pending_contents_with_measurements(
    previous: &CoverState,
    next: &CoverState,
    had_previous: bool,
    writes_measurements: bool,
    had_previous_measurements: bool,
) -> Result<String, IrieBookError> {
    let pending = PendingWrapExport {
        committed: state_digest(next)?,
        had_previous,
        previous: previous.clone(),
        writes_measurements,
        had_previous_measurements,
    };
    serde_json::to_string(&pending).map_err(|error| IrieBookError::CoverStorage(error.to_string()))
}

struct MeasurementBackup<'a> {
    destination: &'a Path,
    backup: &'a Path,
    had_previous: bool,
}

#[allow(clippy::too_many_arguments)]
fn rollback_or_report_with(
    failure: IrieBookError,
    book_path: &Path,
    destination: &Path,
    backup: &Path,
    pending: &Path,
    had_previous: bool,
    previous: &CoverState,
    measurements: Option<MeasurementBackup<'_>>,
) -> Result<PathBuf, IrieBookError> {
    match rollback_commit_with(
        book_path,
        destination,
        backup,
        pending,
        had_previous,
        previous,
        measurements,
    ) {
        Ok(()) => Err(failure),
        Err(rollback) => Err(IrieBookError::CoverStorage(format!(
            "export failed ({failure}); rollback failed ({rollback}); recovery marker retained"
        ))),
    }
}

#[cfg(test)]
fn rollback_commit(
    book_path: &Path,
    destination: &Path,
    backup: &Path,
    pending: &Path,
    had_previous: bool,
    previous: &CoverState,
) -> Result<(), IrieBookError> {
    rollback_commit_with(
        book_path,
        destination,
        backup,
        pending,
        had_previous,
        previous,
        None,
    )
}

fn rollback_commit_with(
    book_path: &Path,
    destination: &Path,
    backup: &Path,
    pending: &Path,
    had_previous: bool,
    previous: &CoverState,
    measurements: Option<MeasurementBackup<'_>>,
) -> Result<(), IrieBookError> {
    restore_export_artifact(destination, backup, had_previous)?;
    if let Some(measurements) = measurements {
        restore_export_artifact(
            measurements.destination,
            measurements.backup,
            measurements.had_previous,
        )?;
    }
    restore_state_unlocked(book_path, previous)?;
    if pending.is_file() {
        fs::remove_file(pending).map_err(|source| IrieBookError::FileWrite {
            path: pending.display().to_string(),
            source,
        })?;
    }
    if let Some(parent) = destination.parent() {
        sync_parent(parent);
    }
    Ok(())
}

fn restore_export_artifact(
    destination: &Path,
    backup: &Path,
    had_previous: bool,
) -> Result<(), IrieBookError> {
    if backup.is_file() {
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
    if backup.is_file() {
        fs::remove_file(backup).map_err(|source| IrieBookError::FileWrite {
            path: backup.display().to_string(),
            source,
        })?;
    }
    Ok(())
}

fn restore_state_unlocked(book_path: &Path, previous: &CoverState) -> Result<(), IrieBookError> {
    let (current_config, current_receipts) = match read_config_value_unlocked(book_path)? {
        Some((config, value)) => {
            let receipts = read_receipts_unlocked(book_path, &value)?;
            (Some(config), receipts)
        }
        None => (None, CoverReceipts::default()),
    };
    let config_changed = current_config.as_ref() != Some(&previous.config);
    if config_changed {
        write_config_file_unlocked(book_path, &previous.config)?;
    }
    let sidecar = receipts_path(book_path);
    if current_receipts != previous.receipts
        || (config_changed && !sidecar.is_file() && !previous.receipts.is_empty())
    {
        write_receipts_file_unlocked(book_path, &previous.receipts)?;
    }
    Ok(())
}

fn pending_contents_legacy(contents: &str) -> (&str, bool) {
    contents
        .split_once('\n')
        .map(|(hash, flag)| (hash.trim(), flag.trim() == "1"))
        .unwrap_or(("", true))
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
    let current_state = load_state_unlocked(book_path)?;
    let current_digest = current_state.as_ref().map(state_digest).transpose()?;
    let measurements_destination = destination.with_file_name(COVER_MEASUREMENTS_FILENAME);
    let measurements_backup = destination.with_file_name(".wrap-measurements.previous.txt");
    match serde_json::from_str::<PendingWrapExport>(&contents) {
        Ok(marker) => {
            if marker.writes_measurements {
                ensure_safe_under_book(book_path, &measurements_destination)?;
                ensure_safe_under_book(book_path, &measurements_backup)?;
            }
            if current_digest.as_deref() == Some(marker.committed.as_str()) {
                // The new snapshot committed; the new PDF (and sidecar) are authoritative.
                if backup.is_file() {
                    fs::remove_file(backup).map_err(|source| IrieBookError::FileWrite {
                        path: backup.display().to_string(),
                        source,
                    })?;
                }
                if measurements_backup.is_file() {
                    fs::remove_file(&measurements_backup).map_err(|source| {
                        IrieBookError::FileWrite {
                            path: measurements_backup.display().to_string(),
                            source,
                        }
                    })?;
                }
            } else {
                restore_export_artifact(destination, backup, marker.had_previous)?;
                if marker.writes_measurements {
                    restore_export_artifact(
                        &measurements_destination,
                        &measurements_backup,
                        marker.had_previous_measurements,
                    )?;
                }
                restore_state_unlocked(book_path, &marker.previous)?;
            }
        }
        Err(_) => {
            // Transient marker left by a build before receipts moved out of
            // config: reconcile the artifact against the pre-split config hash.
            let (committed_hash, had_previous) = pending_contents_legacy(&contents);
            let legacy_digest = current_state
                .as_ref()
                .map(legacy_state_digest)
                .transpose()?;
            if legacy_digest.as_deref() == Some(committed_hash) {
                if backup.is_file() {
                    fs::remove_file(backup).map_err(|source| IrieBookError::FileWrite {
                        path: backup.display().to_string(),
                        source,
                    })?;
                }
            } else {
                restore_export_artifact(destination, backup, had_previous)?;
            }
        }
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
