//! Independent filesystem acceptance for atomic wrap-measurement publication.
//!
//! Exercises the public cover-store seam directly: a failed commit restores
//! the previous PDF, sidecar, and receipts together, and interrupted commits
//! either keep or roll back the PDF and sidecar as one unit, including profile
//! export directories and transitions from exports that had no sidecar.

#![cfg(unix)]

use iriebook::resource_access::cover_store::{
    commit_wrap_export_with_measurements, cover_root, ensure_cover_store, load_cover_state,
    save_cover_config, save_cover_receipts,
};
use iriebook::utilities::cover_storage::{
    COVER_MEASUREMENTS_FILENAME, CoverConfig, CoverDesignRef, CoverExportSnapshot, CoverLastExport,
    CoverMetadataSnapshot, CoverPrintSetup, CoverState,
};
use iriebook::utilities::hash::sha256_hex_bytes;
use iriebook::utilities::print_cover::{PaperTrim, PaperbackBinding};
use iriebook::utilities::types::PdfPageProfile;
use serde_json::json;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn print_setup() -> CoverPrintSetup {
    CoverPrintSetup {
        binding: PaperbackBinding::PerfectBound,
        printer: "Synthetic Printer".into(),
        interior_paper: "Cream 80gsm".into(),
        cover_stock: "Matte 300gsm".into(),
        cover_finish: "Matte".into(),
        trim_mm: PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        bleed_mm: iriebook::utilities::print_cover::Bleed::all(3.175),
        fold_safety_mm: 2.5,
        minimum_spine_lettering_mm: 6.0,
        spine: iriebook::utilities::print_cover::SpineWidth::Direct { width_mm: 19.05 },
        use_front_artwork_on_wrap: false,
    }
}

fn config() -> CoverConfig {
    CoverConfig::new(
        CoverDesignRef {
            name: "canonical".into(),
            sha256: "a".repeat(64),
        },
        print_setup(),
    )
}

fn last_export(path: &str, exported_at: &str, setup: &CoverPrintSetup) -> CoverLastExport {
    CoverLastExport {
        path: path.into(),
        exported_at: exported_at.into(),
        snapshot: CoverExportSnapshot::from_inputs(
            setup,
            &"a".repeat(64),
            "",
            "",
            320,
            CoverMetadataSnapshot::default(),
        ),
    }
}

fn digest(state: &CoverState) -> String {
    sha256_hex_bytes(&serde_json::to_vec(state).unwrap())
}

fn write_pending(exports: &Path, marker: &serde_json::Value) {
    fs::write(
        exports.join(".wrap.pending"),
        serde_json::to_string(marker).unwrap(),
    )
    .unwrap();
}

fn torn_marker(state: &CoverState, previous: &CoverState) -> serde_json::Value {
    json!({
        "committed": digest(state),
        "had_previous": true,
        "previous": previous,
        "writes_measurements": true,
        "had_previous_measurements": true,
    })
}

fn make_book() -> (TempDir, PathBuf) {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    fs::write(&book, "# Book").unwrap();
    save_cover_config(&book, &config()).unwrap();
    (temp, book)
}

fn old_and_new(book: &Path, profile: Option<PdfPageProfile>) -> (CoverState, CoverState) {
    let mut expected = load_cover_state(book).unwrap().unwrap();
    let path = match profile {
        Some(profile) => format!(".iriebook/covers/exports/{}/wrap.pdf", profile.path_key()),
        None => ".iriebook/covers/exports/wrap.pdf".into(),
    };
    let setup = match profile {
        Some(profile) => {
            let setup = iriebook::utilities::print_defaults::for_profile(profile, Some(320));
            iriebook::resource_access::cover_store::save_profile_wrap(
                book,
                profile,
                setup.clone(),
                Some(320),
            )
            .unwrap();
            expected = load_cover_state(book).unwrap().unwrap();
            setup
        }
        None => print_setup(),
    };
    let old = last_export(&path, "2026-12-26T10:00:00Z", &setup);
    match profile {
        Some(profile) => {
            let mut receipts = expected.receipts.clone();
            receipts
                .pdf_profiles
                .entry(profile)
                .or_default()
                .last_export = Some(old.clone());
            expected.receipts = receipts;
        }
        None => expected.receipts.last_export = Some(old.clone()),
    }
    save_cover_receipts(book, &expected.receipts).unwrap();
    let expected = load_cover_state(book).unwrap().unwrap();
    let mut next = expected.clone();
    let new = last_export(&path, "2026-12-26T11:00:00Z", &setup);
    match profile {
        Some(profile) => {
            next.receipts
                .pdf_profiles
                .entry(profile)
                .or_default()
                .last_export = Some(new);
        }
        None => next.receipts.last_export = Some(new),
    }
    if profile.is_none() {
        next.config.interior_page_count = Some(320);
    }
    (expected, next)
}

fn export_dir(book: &Path, profile: Option<PdfPageProfile>) -> PathBuf {
    match profile {
        Some(profile) => cover_root(book).join("exports").join(profile.path_key()),
        None => cover_root(book).join("exports"),
    }
}

#[test]
fn failed_commit_restores_previous_wrap_sidecar_and_receipts_together() {
    let (_temp, book) = make_book();
    let (expected, next) = old_and_new(&book, None);
    let exports = export_dir(&book, None);
    fs::create_dir_all(&exports).unwrap();
    let wrap = exports.join("wrap.pdf");
    let measurements = exports.join(COVER_MEASUREMENTS_FILENAME);
    fs::write(&wrap, b"old wrap").unwrap();
    fs::write(&measurements, b"old measurements\n").unwrap();
    let temporary = exports.join(".wrap.tmp-measurements-acceptance.pdf");
    fs::write(&temporary, b"new wrap").unwrap();

    let covers = cover_root(&book);
    let original_mode = fs::metadata(&covers).unwrap().permissions().mode();
    fs::set_permissions(&covers, fs::Permissions::from_mode(0o555)).unwrap();
    let error = commit_wrap_export_with_measurements(
        &book,
        &temporary,
        &wrap,
        &expected,
        &next,
        b"new measurements\n",
    )
    .unwrap_err();
    fs::set_permissions(&covers, fs::Permissions::from_mode(original_mode)).unwrap();

    assert!(error.to_string().contains("Permission denied"), "{error}");
    assert_eq!(fs::read(&wrap).unwrap(), b"old wrap");
    assert_eq!(
        fs::read(&measurements).unwrap(),
        b"old measurements\n",
        "failed commit must restore the previous measurement sidecar"
    );
    assert_eq!(load_cover_state(&book).unwrap().unwrap(), expected);
    assert!(!exports.join(".wrap.previous.pdf").exists());
    assert!(!exports.join(".wrap-measurements.previous.txt").exists());
    assert!(!exports.join(".wrap.pending").exists());
    assert!(!temporary.exists());
}

#[test]
fn torn_commit_recovery_rolls_back_or_keeps_pdf_and_sidecar_together() {
    let (_temp, book) = make_book();
    let (expected, next) = old_and_new(&book, None);
    let exports = export_dir(&book, None);
    fs::create_dir_all(&exports).unwrap();
    let wrap = exports.join("wrap.pdf");
    let measurements = exports.join(COVER_MEASUREMENTS_FILENAME);
    let pending = exports.join(".wrap.pending");

    // Torn commit: new state did not land; recovery must restore old artifacts.
    fs::write(&wrap, b"new wrap").unwrap();
    fs::write(exports.join(".wrap.previous.pdf"), b"old wrap").unwrap();
    fs::write(&measurements, b"new measurements\n").unwrap();
    fs::write(
        exports.join(".wrap-measurements.previous.txt"),
        b"old measurements\n",
    )
    .unwrap();
    write_pending(&exports, &torn_marker(&next, &expected));

    ensure_cover_store(&book).unwrap();
    assert_eq!(fs::read(&wrap).unwrap(), b"old wrap");
    assert_eq!(fs::read(&measurements).unwrap(), b"old measurements\n");
    assert_eq!(load_cover_state(&book).unwrap().unwrap(), expected);
    assert!(!pending.exists());
    assert!(!exports.join(".wrap.previous.pdf").exists());
    assert!(!exports.join(".wrap-measurements.previous.txt").exists());

    // Committed state: recovery keeps the new PDF and sidecar and removes backups.
    save_cover_config(&book, &next.config).unwrap();
    save_cover_receipts(&book, &next.receipts).unwrap();
    let committed = load_cover_state(&book).unwrap().unwrap();
    assert_eq!(committed, next);
    fs::write(&wrap, b"newer wrap").unwrap();
    fs::write(exports.join(".wrap.previous.pdf"), b"old wrap").unwrap();
    fs::write(&measurements, b"newer measurements\n").unwrap();
    fs::write(
        exports.join(".wrap-measurements.previous.txt"),
        b"new measurements\n",
    )
    .unwrap();
    write_pending(&exports, &torn_marker(&committed, &expected));

    ensure_cover_store(&book).unwrap();
    assert_eq!(fs::read(&wrap).unwrap(), b"newer wrap");
    assert_eq!(fs::read(&measurements).unwrap(), b"newer measurements\n");
    assert_eq!(load_cover_state(&book).unwrap().unwrap(), committed);
    assert!(!pending.exists());
    assert!(!exports.join(".wrap.previous.pdf").exists());
    assert!(!exports.join(".wrap-measurements.previous.txt").exists());
}

#[test]
fn recovery_handles_first_export_and_upgrading_export_without_previous_sidecar() {
    // First export torn before commit: both new PDF and new sidecar disappear.
    let (_temp, book) = make_book();
    let expected = load_cover_state(&book).unwrap().unwrap();
    let mut next = expected.clone();
    next.receipts.last_export = Some(last_export(
        ".iriebook/covers/exports/wrap.pdf",
        "2026-12-26T11:00:00Z",
        &print_setup(),
    ));
    let exports = export_dir(&book, None);
    fs::create_dir_all(&exports).unwrap();
    let wrap = exports.join("wrap.pdf");
    let measurements = exports.join(COVER_MEASUREMENTS_FILENAME);
    fs::write(&wrap, b"new first wrap").unwrap();
    fs::write(&measurements, b"new first measurements\n").unwrap();
    write_pending(
        &exports,
        &json!({
            "committed": digest(&next),
            "had_previous": false,
            "previous": expected,
            "writes_measurements": true,
            "had_previous_measurements": false,
        }),
    );

    ensure_cover_store(&book).unwrap();
    assert!(!wrap.exists(), "torn first export must remove wrap.pdf");
    assert!(
        !measurements.exists(),
        "torn first export must remove its measurement sidecar"
    );
    assert_eq!(load_cover_state(&book).unwrap().unwrap(), expected);
    assert!(!exports.join(".wrap.pending").exists());

    // Existing pre-sidecar export torn during upgrade: old PDF kept, new sidecar removed.
    let (_temp2, book2) = make_book();
    let (expected2, next2) = old_and_new(&book2, None);
    let exports2 = export_dir(&book2, None);
    fs::create_dir_all(&exports2).unwrap();
    let wrap2 = exports2.join("wrap.pdf");
    let measurements2 = exports2.join(COVER_MEASUREMENTS_FILENAME);
    fs::write(&wrap2, b"new wrap").unwrap();
    fs::write(exports2.join(".wrap.previous.pdf"), b"old pre-sidecar wrap").unwrap();
    fs::write(&measurements2, b"new sidecar\n").unwrap();
    assert!(!exports2.join(".wrap-measurements.previous.txt").exists());
    write_pending(
        &exports2,
        &json!({
            "committed": digest(&next2),
            "had_previous": true,
            "previous": expected2,
            "writes_measurements": true,
            "had_previous_measurements": false,
        }),
    );

    ensure_cover_store(&book2).unwrap();
    assert_eq!(fs::read(&wrap2).unwrap(), b"old pre-sidecar wrap");
    assert!(
        !measurements2.exists(),
        "rollback to a pre-sidecar export must remove the new sidecar"
    );
    assert_eq!(load_cover_state(&book2).unwrap().unwrap(), expected2);
    assert!(!exports2.join(".wrap.pending").exists());
}

#[test]
fn profile_interrupted_commit_recovers_its_own_sidecar_directory() {
    let (_temp, book) = make_book();
    let profile = PdfPageProfile::Bookbite;
    let (expected, next) = old_and_new(&book, Some(profile));
    let exports = export_dir(&book, Some(profile));
    fs::create_dir_all(&exports).unwrap();
    let wrap = exports.join("wrap.pdf");
    let measurements = exports.join(COVER_MEASUREMENTS_FILENAME);
    fs::write(&wrap, b"new profile wrap").unwrap();
    fs::write(exports.join(".wrap.previous.pdf"), b"old profile wrap").unwrap();
    fs::write(&measurements, b"new profile measurements\n").unwrap();
    fs::write(
        exports.join(".wrap-measurements.previous.txt"),
        b"old profile measurements\n",
    )
    .unwrap();
    write_pending(&exports, &torn_marker(&next, &expected));

    ensure_cover_store(&book).unwrap();
    assert_eq!(fs::read(&wrap).unwrap(), b"old profile wrap");
    assert_eq!(
        fs::read(&measurements).unwrap(),
        b"old profile measurements\n"
    );
    assert_eq!(load_cover_state(&book).unwrap().unwrap(), expected);
    assert!(!exports.join(".wrap.pending").exists());
    assert!(!exports.join(".wrap.previous.pdf").exists());
    assert!(!exports.join(".wrap-measurements.previous.txt").exists());
    // Legacy export directory remains untouched.
    assert!(!export_dir(&book, None).join("wrap.pdf").exists());
}
