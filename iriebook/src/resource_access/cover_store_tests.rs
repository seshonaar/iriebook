use super::*;
use crate::utilities::cover_storage::{
    COVER_EXPORT_PATH, COVER_FORMAT, COVER_VERSION, CoverConfig, CoverDesignRef,
    CoverExportSnapshot, CoverLastExport, CoverMetadataSnapshot, CoverPrintSetup, CoverReceipts,
    CoverState,
};
use crate::utilities::print_cover::{Bleed, PaperTrim, PaperbackBinding, SpineWidth};
use tempfile::TempDir;

fn print_setup() -> CoverPrintSetup {
    CoverPrintSetup {
        binding: PaperbackBinding::PerfectBound,
        printer: "Synthetic printer".to_string(),
        interior_paper: "Synthetic interior".to_string(),
        cover_stock: "Synthetic cover".to_string(),
        cover_finish: "Matte".to_string(),
        trim_mm: PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        bleed_mm: Bleed::all(3.175),
        fold_safety_mm: 3.0,
        minimum_spine_lettering_mm: 6.35,
        spine: SpineWidth::Direct { width_mm: 12.7 },
        use_front_artwork_on_wrap: false,
    }
}

fn config() -> CoverConfig {
    CoverConfig::new(
        CoverDesignRef {
            name: "canonical".to_string(),
            sha256: "0".repeat(64),
        },
        print_setup(),
    )
}

fn last_export() -> CoverLastExport {
    CoverLastExport {
        path: COVER_EXPORT_PATH.to_string(),
        exported_at: "2026-12-01T12:00:00Z".to_string(),
        snapshot: CoverExportSnapshot::from_inputs(
            &print_setup(),
            &"a".repeat(64),
            "",
            &"b".repeat(64),
            320,
            CoverMetadataSnapshot::default(),
        ),
    }
}

fn state(config: CoverConfig) -> CoverState {
    CoverState {
        config,
        receipts: CoverReceipts::default(),
    }
}

#[test]
fn saves_and_reloads_a_versioned_config() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let config = config();

    let path = save_cover_config(&book, &config).unwrap();
    assert_eq!(path, config_path(&book));
    let loaded = load_cover_config(&book).unwrap().expect("config");
    assert_eq!(loaded, config);
}

#[test]
fn missing_config_is_none_and_unknown_version_is_refused() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    assert!(load_cover_config(&book).unwrap().is_none());

    let path = config_path(&book);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut value = serde_json::to_value(config()).unwrap();
    value["version"] = serde_json::json!(99);
    std::fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    let error = load_cover_config(&book).unwrap_err();
    assert!(error.to_string().contains("unsupported"));
}

#[cfg(unix)]
#[test]
fn a_symlinked_config_pointing_to_a_directory_is_refused_not_reported_absent() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let outside = TempDir::new().unwrap();
    let link = config_path(&book);
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(outside.path(), &link).unwrap();

    let error = load_cover_config(&book).unwrap_err();
    assert!(error.to_string().contains("symlink"), "{error}");
}

#[cfg(unix)]
#[test]
fn a_symlinked_cover_directory_is_refused() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let outside = TempDir::new().unwrap();
    let covers = directory.path().join(".iriebook/covers");
    std::fs::create_dir_all(covers.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(outside.path(), &covers).unwrap();

    let error = save_cover_config(&book, &config()).unwrap_err();
    assert!(error.to_string().contains("symlink"));
}

#[test]
fn config_format_is_pinned() {
    let config = config();
    assert_eq!(config.format, COVER_FORMAT);
    assert_eq!(config.version, COVER_VERSION);
    config.validate().unwrap();
}

#[test]
fn portable_config_is_trackable_while_generated_artifacts_are_ignored() {
    use std::process::Command;

    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    save_cover_config(&book, &config()).unwrap();
    let receipts = CoverReceipts {
        last_export: Some(last_export()),
        ..Default::default()
    };
    save_cover_receipts(&book, &receipts).unwrap();

    let config_json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(config_path(&book)).unwrap()).unwrap();
    assert!(config_json.get("last_export").is_none());
    assert!(config_json.get("last_printed_edges").is_none());

    let root = cover_root(&book);
    for generated in [
        "exports/wrap.pdf",
        "exports/receipts.json",
        "previews/front.png",
        "stages/staged.designcraft",
    ] {
        let path = root.join(generated);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"generated").unwrap();
    }

    let git = |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(directory.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output
    };
    git(&["init", "--quiet"]);
    git(&["add", "."]);
    let status = String::from_utf8(git(&["status", "--porcelain"]).stdout).unwrap();

    assert!(status.contains(".iriebook/covers/config.json"));
    assert!(!status.contains("exports/wrap.pdf"));
    assert!(!status.contains("exports/receipts.json"));
    assert!(!status.contains("previews/front.png"));
    assert!(!status.contains("stages/staged.designcraft"));
    assert!(!status.contains(".write.lock"));

    for ignored in [
        ".iriebook/covers/exports/wrap.pdf",
        ".iriebook/covers/exports/receipts.json",
        ".iriebook/covers/previews/front.png",
        ".iriebook/covers/stages/staged.designcraft",
        ".iriebook/covers/.write.lock",
    ] {
        let output = Command::new("git")
            .args(["check-ignore", "--quiet", ignored])
            .current_dir(directory.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{ignored} must be ignored");
    }
    let output = Command::new("git")
        .args(["check-ignore", "--quiet", ".iriebook/covers/config.json"])
        .current_dir(directory.path())
        .output()
        .unwrap();
    assert!(
        !output.status.success(),
        "config.json must remain trackable"
    );
}

#[cfg(unix)]
#[test]
fn failed_config_write_restores_the_previous_wrap_export() {
    use std::os::unix::fs::PermissionsExt;

    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let config = config();
    save_cover_config(&book, &config).unwrap();
    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    std::fs::write(&destination, b"old wrap").unwrap();
    let temporary = exports.join(".wrap.tmp-test.pdf");
    std::fs::write(&temporary, b"new wrap").unwrap();

    let expected = state(config.clone());
    let mut next = expected.clone();
    next.receipts.last_export = Some(last_export());

    let covers = cover_root(&book);
    let original_mode = std::fs::metadata(&covers).unwrap().permissions().mode();
    std::fs::set_permissions(&covers, std::fs::Permissions::from_mode(0o555)).unwrap();
    let error = commit_wrap_export(&book, &temporary, &destination, &expected, &next).unwrap_err();
    std::fs::set_permissions(&covers, std::fs::Permissions::from_mode(original_mode)).unwrap();

    assert!(error.to_string().contains("Permission denied"), "{error}");
    assert_eq!(std::fs::read(&destination).unwrap(), b"old wrap");
    assert!(!exports.join(".wrap.previous.pdf").exists());
    assert!(!temporary.exists());
    let loaded = load_cover_state(&book).unwrap().unwrap();
    assert_eq!(
        loaded, expected,
        "failed export must restore the previous state"
    );
}

#[test]
fn commit_with_measurements_publishes_wrap_and_sidecar_together() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let config = config();
    save_cover_config(&book, &config).unwrap();
    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    let measurements = exports.join(COVER_MEASUREMENTS_FILENAME);
    std::fs::write(&destination, b"old wrap").unwrap();
    std::fs::write(&measurements, b"old measurements").unwrap();
    let temporary = exports.join(".wrap.tmp-measure.pdf");
    std::fs::write(&temporary, b"new wrap").unwrap();

    let expected = state(config);
    let mut next = expected.clone();
    next.receipts.last_export = Some(last_export());
    commit_wrap_export_with_measurements(
        &book,
        &temporary,
        &destination,
        &expected,
        &next,
        b"new measurements\n",
    )
    .unwrap();

    assert_eq!(std::fs::read(&destination).unwrap(), b"new wrap");
    assert_eq!(std::fs::read(&measurements).unwrap(), b"new measurements\n");
    assert_eq!(load_cover_state(&book).unwrap().unwrap(), next);
    assert!(!temporary.exists());
    assert!(!exports.join(".wrap.previous.pdf").exists());
    assert!(!exports.join(".wrap-measurements.previous.txt").exists());
    assert!(!exports.join(".wrap.pending").exists());
}

#[cfg(unix)]
#[test]
fn failed_state_write_restores_previous_wrap_and_measurement_sidecar() {
    use std::os::unix::fs::PermissionsExt;

    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let config = config();
    save_cover_config(&book, &config).unwrap();
    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    let measurements = exports.join(COVER_MEASUREMENTS_FILENAME);
    std::fs::write(&destination, b"old wrap").unwrap();
    std::fs::write(&measurements, b"old measurements").unwrap();
    let temporary = exports.join(".wrap.tmp-measure-fail.pdf");
    std::fs::write(&temporary, b"new wrap").unwrap();

    let expected = state(config);
    let mut next = expected.clone();
    next.receipts.last_export = Some(last_export());
    let covers = cover_root(&book);
    let original_mode = std::fs::metadata(&covers).unwrap().permissions().mode();
    std::fs::set_permissions(&covers, std::fs::Permissions::from_mode(0o555)).unwrap();
    let error = commit_wrap_export_with_measurements(
        &book,
        &temporary,
        &destination,
        &expected,
        &next,
        b"new measurements",
    )
    .unwrap_err();
    std::fs::set_permissions(&covers, std::fs::Permissions::from_mode(original_mode)).unwrap();

    assert!(error.to_string().contains("Permission denied"), "{error}");
    assert_eq!(std::fs::read(&destination).unwrap(), b"old wrap");
    assert_eq!(std::fs::read(&measurements).unwrap(), b"old measurements");
    assert_eq!(load_cover_state(&book).unwrap().unwrap(), expected);
    assert!(!exports.join(".wrap.previous.pdf").exists());
    assert!(!exports.join(".wrap-measurements.previous.txt").exists());
    assert!(!exports.join(".wrap.pending").exists());
}

#[test]
fn torn_measurement_commit_restores_old_pdf_and_sidecar() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let old = state(config());
    save_cover_config(&book, &old.config).unwrap();
    let mut next = old.clone();
    next.receipts.last_export = Some(last_export());

    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    let backup = exports.join(".wrap.previous.pdf");
    let pending = exports.join(".wrap.pending");
    let measurements = exports.join(COVER_MEASUREMENTS_FILENAME);
    let measurements_backup = exports.join(".wrap-measurements.previous.txt");
    std::fs::write(&destination, b"new wrap").unwrap();
    std::fs::write(&backup, b"old wrap").unwrap();
    std::fs::write(&measurements, b"new measurements").unwrap();
    std::fs::write(&measurements_backup, b"old measurements").unwrap();
    write_pending(
        &pending,
        &pending_contents_with_measurements(&old, &next, true, true, true).unwrap(),
    )
    .unwrap();

    recover_interrupted_export(&book, &destination, &backup, &pending).unwrap();

    assert_eq!(std::fs::read(&destination).unwrap(), b"old wrap");
    assert_eq!(std::fs::read(&measurements).unwrap(), b"old measurements");
    assert_eq!(load_cover_state(&book).unwrap().unwrap(), old);
    assert!(!backup.exists());
    assert!(!measurements_backup.exists());
    assert!(!pending.exists());
}

#[test]
fn committed_measurement_recovery_keeps_new_pdf_and_sidecar() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let old = state(config());
    let mut next = old.clone();
    next.receipts.last_export = Some(last_export());
    save_cover_config(&book, &next.config).unwrap();
    save_cover_receipts(&book, &next.receipts).unwrap();

    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    let backup = exports.join(".wrap.previous.pdf");
    let pending = exports.join(".wrap.pending");
    let measurements = exports.join(COVER_MEASUREMENTS_FILENAME);
    let measurements_backup = exports.join(".wrap-measurements.previous.txt");
    std::fs::write(&destination, b"new wrap").unwrap();
    std::fs::write(&backup, b"old wrap").unwrap();
    std::fs::write(&measurements, b"new measurements").unwrap();
    std::fs::write(&measurements_backup, b"old measurements").unwrap();
    write_pending(
        &pending,
        &pending_contents_with_measurements(&old, &next, true, true, true).unwrap(),
    )
    .unwrap();

    recover_interrupted_export(&book, &destination, &backup, &pending).unwrap();

    assert_eq!(std::fs::read(&destination).unwrap(), b"new wrap");
    assert_eq!(std::fs::read(&measurements).unwrap(), b"new measurements");
    assert_eq!(load_cover_state(&book).unwrap().unwrap(), next);
    assert!(!backup.exists());
    assert!(!measurements_backup.exists());
    assert!(!pending.exists());
}

#[test]
fn changed_config_refuses_the_export_before_publishing() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let original = config();
    save_cover_config(&book, &original).unwrap();

    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    std::fs::write(&destination, b"old wrap").unwrap();
    let temporary = exports.join(".wrap.tmp-conflict.pdf");
    std::fs::write(&temporary, b"new wrap").unwrap();

    let mut changed = original.clone();
    changed.print_setup.printer = "Another printer".to_string();
    save_cover_config(&book, &changed).unwrap();

    let expected = state(original.clone());
    let error =
        commit_wrap_export(&book, &temporary, &destination, &expected, &expected).unwrap_err();
    assert!(error.to_string().contains("changed since the export began"));
    assert_eq!(std::fs::read(&destination).unwrap(), b"old wrap");
    assert!(
        temporary.is_file(),
        "a refused conflict must not publish or discard the render"
    );
}

#[test]
fn interrupted_first_export_is_cleaned_before_the_next_commit() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let config = config();
    save_cover_config(&book, &config).unwrap();
    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();

    // Simulate a crash after publishing a first export but before writing the snapshot.
    let destination = exports.join("wrap.pdf");
    std::fs::write(&destination, b"orphan new").unwrap();
    std::fs::write(exports.join(".wrap.pending"), b"").unwrap();

    let temporary = exports.join(".wrap.tmp-next.pdf");
    std::fs::write(&temporary, b"next wrap").unwrap();
    let expected = state(config.clone());
    commit_wrap_export(&book, &temporary, &destination, &expected, &expected).unwrap();

    assert_eq!(std::fs::read(&destination).unwrap(), b"next wrap");
    assert!(!exports.join(".wrap.pending").exists());
    assert!(!exports.join(".wrap.previous.pdf").exists());
    assert!(!temporary.exists());
}

#[test]
fn interrupted_recovery_keeps_the_new_pdf_when_the_snapshot_committed() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let previous = state(config());
    let mut committed = previous.clone();
    committed.receipts.last_export = Some(last_export());
    save_cover_config(&book, &committed.config).unwrap();
    save_cover_receipts(&book, &committed.receipts).unwrap();
    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    let backup = exports.join(".wrap.previous.pdf");
    let pending = exports.join(".wrap.pending");
    std::fs::write(&destination, b"new wrap").unwrap();
    std::fs::write(&backup, b"old wrap").unwrap();
    write_pending(
        &pending,
        &pending_contents(&previous, &committed, true).unwrap(),
    )
    .unwrap();

    recover_interrupted_export(&book, &destination, &backup, &pending).unwrap();

    assert_eq!(std::fs::read(&destination).unwrap(), b"new wrap");
    assert!(!backup.exists());
    assert!(!pending.exists());
    assert_eq!(load_cover_state(&book).unwrap().unwrap(), committed);
}

#[test]
fn interrupted_recovery_restores_the_old_pdf_and_state_when_a_torn_commit_is_detected() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let old = state(config());
    save_cover_config(&book, &old.config).unwrap();
    let mut newer = old.clone();
    newer.config.print_setup.printer = "newer".to_string();
    newer.receipts.last_export = Some(last_export());
    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    let backup = exports.join(".wrap.previous.pdf");
    let pending = exports.join(".wrap.pending");
    std::fs::write(&destination, b"new wrap").unwrap();
    std::fs::write(&backup, b"old wrap").unwrap();
    // Simulate a crash after only the config half of the new state landed.
    save_cover_config(&book, &newer.config).unwrap();
    write_pending(&pending, &pending_contents(&old, &newer, true).unwrap()).unwrap();

    recover_interrupted_export(&book, &destination, &backup, &pending).unwrap();

    assert_eq!(std::fs::read(&destination).unwrap(), b"old wrap");
    assert!(!backup.exists());
    assert!(!pending.exists());
    assert_eq!(load_cover_state(&book).unwrap().unwrap(), old);
}

#[test]
fn a_legacy_pending_marker_keeps_the_new_pdf_only_when_its_config_hash_committed() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let old = state(config());
    save_cover_config(&book, &old.config).unwrap();
    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    let backup = exports.join(".wrap.previous.pdf");
    let pending = exports.join(".wrap.pending");

    let mut committed = old.clone();
    committed.receipts.last_export = Some(last_export());
    save_cover_config(&book, &committed.config).unwrap();
    save_cover_receipts(&book, &committed.receipts).unwrap();
    let committed_digest = legacy_state_digest(&committed).unwrap();
    std::fs::write(&destination, b"new wrap").unwrap();
    std::fs::write(&backup, b"old wrap").unwrap();
    write_pending(&pending, &format!("{committed_digest}\n1")).unwrap();

    recover_interrupted_export(&book, &destination, &backup, &pending).unwrap();

    assert_eq!(std::fs::read(&destination).unwrap(), b"new wrap");
    assert!(!backup.exists());
    assert!(!pending.exists());
    assert_eq!(load_cover_state(&book).unwrap().unwrap(), committed);
}

#[test]
fn rollback_removes_a_first_export_orphan_and_marker() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let previous = state(config());
    save_cover_config(&book, &previous.config).unwrap();
    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    let backup = exports.join(".wrap.previous.pdf");
    let pending = exports.join(".wrap.pending");
    std::fs::write(&destination, b"orphan").unwrap();
    std::fs::write(&pending, b"marker").unwrap();

    rollback_commit(&book, &destination, &backup, &pending, false, &previous).unwrap();

    assert!(!destination.exists());
    assert!(!pending.exists());
}

#[cfg(unix)]
#[test]
fn rollback_failure_keeps_the_recovery_marker() {
    use std::os::unix::fs::PermissionsExt;

    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let current = state(config());
    save_cover_config(&book, &current.config).unwrap();
    let mut previous = current.clone();
    previous.config.print_setup.printer = "previous".to_string();
    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    let backup = exports.join(".wrap.previous.pdf");
    let pending = exports.join(".wrap.pending");
    std::fs::write(&destination, b"new").unwrap();
    std::fs::write(&pending, b"marker").unwrap();

    let covers = cover_root(&book);
    let original_mode = std::fs::metadata(&covers).unwrap().permissions().mode();
    std::fs::set_permissions(&covers, std::fs::Permissions::from_mode(0o555)).unwrap();
    let error =
        rollback_commit(&book, &destination, &backup, &pending, false, &previous).unwrap_err();
    std::fs::set_permissions(&covers, std::fs::Permissions::from_mode(original_mode)).unwrap();

    assert!(!error.to_string().is_empty());
    assert!(
        pending.exists(),
        "failed rollback must keep the recovery marker"
    );
}

#[test]
fn legacy_inline_receipts_load_and_migrate_to_the_ignored_sidecar() {
    use crate::utilities::cover_storage::{ProfileWrap, cover_wrap_path};
    use crate::utilities::types::PdfPageProfile::Bookbite;

    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let mut config = config();
    let mut profile_setup = print_setup();
    profile_setup.trim_mm = PaperTrim {
        width_mm: 148.0,
        height_mm: 210.0,
    };
    config.pdf_profiles.insert(
        Bookbite,
        ProfileWrap {
            print_setup: profile_setup,
            interior_page_count: Some(320),
        },
    );
    let mut value = serde_json::to_value(&config).unwrap();
    value["last_export"] = serde_json::to_value(last_export()).unwrap();
    let mut profile_wrap = last_export();
    profile_wrap.path = cover_wrap_path(Some(Bookbite));
    value["pdf_profiles"]["bookbite"]["last_export"] = serde_json::to_value(&profile_wrap).unwrap();
    std::fs::create_dir_all(config_path(&book).parent().unwrap()).unwrap();
    std::fs::write(
        config_path(&book),
        serde_json::to_vec_pretty(&value).unwrap(),
    )
    .unwrap();
    assert!(!receipts_path(&book).exists());

    let loaded = load_cover_state(&book).unwrap().expect("legacy state");
    assert_eq!(loaded.receipts.last_export, Some(last_export()));
    assert_eq!(
        loaded.receipts.pdf_profiles[&Bookbite].last_export,
        Some(profile_wrap)
    );

    save_cover_config(&book, &loaded.config).unwrap();

    assert!(receipts_path(&book).is_file());
    let persisted: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(config_path(&book)).unwrap()).unwrap();
    assert!(persisted.get("last_export").is_none());
    assert!(
        persisted["pdf_profiles"]["bookbite"]
            .get("last_export")
            .is_none()
    );
    assert_eq!(load_cover_state(&book).unwrap().unwrap(), loaded);
}

#[test]
fn a_receipts_change_refuses_a_stale_export_commit() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let config = config();
    save_cover_config(&book, &config).unwrap();
    let expected = state(config.clone());
    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    std::fs::write(&destination, b"old wrap").unwrap();
    let temporary = exports.join(".wrap.tmp-conflict.pdf");
    std::fs::write(&temporary, b"new wrap").unwrap();

    let mut changed = expected.receipts.clone();
    changed.last_export = Some(last_export());
    save_cover_receipts(&book, &changed).unwrap();

    let mut next = expected.clone();
    next.receipts.last_export = Some(last_export());
    let error = commit_wrap_export(&book, &temporary, &destination, &expected, &next).unwrap_err();

    assert!(error.to_string().contains("changed since the export began"));
    assert_eq!(std::fs::read(&destination).unwrap(), b"old wrap");
    assert!(
        temporary.is_file(),
        "a refused conflict must not discard the render"
    );
}

#[test]
fn a_pre_release_template_config_is_refused_with_a_repair_message() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let path = config_path(&book);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        br#"{"format":"iriebook-designcraft-cover","version":1,"template":{"path":".iriebook/covers/template.designcraft","sha256":"0000000000000000000000000000000000000000000000000000000000000000"}}"#,
    )
    .unwrap();

    let error = load_cover_config(&book).unwrap_err();
    assert!(
        error.to_string().contains("choose a design again"),
        "{error}"
    );
}

#[test]
fn a_plain_string_named_template_is_not_mistaken_for_the_old_key() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let mut config = config();
    config.print_setup.printer = "template".to_string();
    save_cover_config(&book, &config).unwrap();

    let loaded = load_cover_config(&book).unwrap().unwrap();
    assert_eq!(loaded.print_setup.printer, "template");
}
