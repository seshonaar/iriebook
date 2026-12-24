//! Independent acceptance for local cover export receipts living outside versioned
//! config (production e01f4c6, docs/designcraft-cover-storage-format.md).

use iriebook::resource_access::cover_store::{
    config_path, load_cover_state, receipts_path, save_cover_config, save_cover_receipts,
};
use iriebook::utilities::cover_storage::{
    COVER_EXPORT_PATH, COVER_PRINTED_EDGES_PATH, CoverConfig, CoverDesignRef, CoverExportSnapshot,
    CoverExportState, CoverLastExport, CoverMetadataSnapshot, CoverPrintSetup, CoverReceipts,
    PrintedEdgesLastExport, PrintedEdgesSnapshot, ProfileReceipts, ProfileWrap, cover_edges_path,
    cover_export_state, cover_printed_edges_state, cover_wrap_path,
};
use iriebook::utilities::print_cover::{Bleed, PaperTrim, PaperbackBinding, SpineWidth};
use iriebook::utilities::printed_edges::PrintedEdgeDigests;
use iriebook::utilities::types::PdfPageProfile;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

const PROFILE: PdfPageProfile = PdfPageProfile::Bookbite;

fn setup() -> CoverPrintSetup {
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

fn profile_setup(profile: PdfPageProfile) -> CoverPrintSetup {
    CoverPrintSetup {
        trim_mm: profile.trim_mm(),
        bleed_mm: Bleed::all(profile.default_bleed_mm()),
        ..setup()
    }
}

fn config() -> CoverConfig {
    let mut config = CoverConfig::new(
        CoverDesignRef {
            name: "canonical".to_string(),
            sha256: "a".repeat(64),
        },
        setup(),
    );
    config.interior_page_count = Some(320);
    config.pdf_profiles.insert(
        PROFILE,
        ProfileWrap {
            print_setup: profile_setup(PROFILE),
            interior_page_count: Some(320),
        },
    );
    config
}

fn edge_digests() -> PrintedEdgeDigests {
    PrintedEdgeDigests {
        top_sha256: "1".repeat(64),
        side_sha256: "2".repeat(64),
        bottom_sha256: "3".repeat(64),
    }
}

fn receipts(profile: PdfPageProfile) -> CoverReceipts {
    let design_sha256 = "a".repeat(64);
    let metadata = CoverMetadataSnapshot::default();
    let digests = edge_digests();
    let top_export = CoverLastExport {
        path: COVER_EXPORT_PATH.to_string(),
        exported_at: "2026-12-01T12:00:00Z".to_string(),
        snapshot: CoverExportSnapshot::from_inputs(
            &setup(),
            &design_sha256,
            "",
            &"b".repeat(64),
            320,
            metadata.clone(),
        ),
    };
    let top_edges = PrintedEdgesLastExport {
        path: COVER_PRINTED_EDGES_PATH.to_string(),
        exported_at: "2026-12-01T12:05:00Z".to_string(),
        snapshot: PrintedEdgesSnapshot::from_inputs(
            &setup(),
            &design_sha256,
            &digests,
            320,
            metadata.clone(),
        ),
    };
    let profile_print_setup = profile_setup(profile);
    let profile_export = CoverLastExport {
        path: cover_wrap_path(Some(profile)),
        exported_at: "2026-12-01T12:10:00Z".to_string(),
        snapshot: CoverExportSnapshot::from_inputs(
            &profile_print_setup,
            &design_sha256,
            "",
            &"c".repeat(64),
            320,
            metadata.clone(),
        ),
    };
    let profile_edges = PrintedEdgesLastExport {
        path: cover_edges_path(Some(profile)),
        exported_at: "2026-12-01T12:15:00Z".to_string(),
        snapshot: PrintedEdgesSnapshot::from_inputs(
            &profile_print_setup,
            &design_sha256,
            &digests,
            320,
            metadata,
        ),
    };
    CoverReceipts {
        last_export: Some(top_export),
        last_printed_edges: Some(top_edges),
        pdf_profiles: BTreeMap::from([(
            profile,
            ProfileReceipts {
                last_export: Some(profile_export),
                last_printed_edges: Some(profile_edges),
            },
        )]),
    }
}

fn temp_book() -> (TempDir, PathBuf) {
    let root = TempDir::new().unwrap();
    let folder = root.path().join("book");
    fs::create_dir_all(&folder).unwrap();
    let book = folder.join("novel.md");
    fs::write(&book, "# One\n\nSynthetic chapter.\n").unwrap();
    (root, book)
}

fn legacy_config_value(config: &CoverConfig, receipts: &CoverReceipts) -> serde_json::Value {
    let mut value = serde_json::to_value(config).unwrap();
    if let Some(last) = &receipts.last_export {
        value["last_export"] = serde_json::to_value(last).unwrap();
    }
    if let Some(last) = &receipts.last_printed_edges {
        value["last_printed_edges"] = serde_json::to_value(last).unwrap();
    }
    let profiles = value["pdf_profiles"].as_object_mut().unwrap();
    for (profile, profile_receipts) in &receipts.pdf_profiles {
        let entry = profiles
            .get_mut(profile.path_key())
            .expect("fixture config must contain the profile");
        if let Some(last) = &profile_receipts.last_export {
            entry["last_export"] = serde_json::to_value(last).unwrap();
        }
        if let Some(last) = &profile_receipts.last_printed_edges {
            entry["last_printed_edges"] = serde_json::to_value(last).unwrap();
        }
    }
    value
}

fn assert_no_receipt_fields(value: &serde_json::Value, label: &str) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, child) in map {
                assert!(
                    !matches!(
                        key.as_str(),
                        "last_export" | "last_printed_edges" | "exported_at"
                    ),
                    "{label}: versioned config must not contain {key}"
                );
                assert_no_receipt_fields(child, label);
            }
        }
        serde_json::Value::Array(items) => {
            for child in items {
                assert_no_receipt_fields(child, label);
            }
        }
        _ => {}
    }
}

fn git_ignores(folder: &Path, relative: &str) -> bool {
    Command::new("git")
        .args(["check-ignore", "-q", relative])
        .current_dir(folder)
        .status()
        .unwrap()
        .success()
}

#[test]
fn receipt_sidecar_round_trips_and_keeps_versioned_config_clean() {
    let (_root, book) = temp_book();
    let config = config();
    let receipts = receipts(PROFILE);

    save_cover_config(&book, &config).unwrap();
    save_cover_receipts(&book, &receipts).unwrap();

    let config_text = fs::read_to_string(config_path(&book)).unwrap();
    let config_value: serde_json::Value = serde_json::from_str(&config_text).unwrap();
    assert_no_receipt_fields(&config_value, "after save");
    assert!(!config_text.contains("last_export"));
    assert!(!config_text.contains("last_printed_edges"));
    assert!(!config_text.contains("exported_at"));

    let sidecar = receipts_path(&book);
    assert_eq!(sidecar.file_name().unwrap(), "receipts.json");
    assert!(sidecar.ends_with(".iriebook/covers/exports/receipts.json"));
    assert!(sidecar.is_file(), "the local receipts sidecar must exist");
    let receipts_value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&sidecar).unwrap()).unwrap();
    assert_eq!(receipts_value["last_export"]["path"], COVER_EXPORT_PATH);
    assert_eq!(
        receipts_value["last_printed_edges"]["path"],
        COVER_PRINTED_EDGES_PATH
    );
    let profile_value = &receipts_value["pdf_profiles"][PROFILE.path_key()];
    assert_eq!(
        profile_value["last_export"]["path"],
        cover_wrap_path(Some(PROFILE))
    );
    assert_eq!(
        profile_value["last_printed_edges"]["path"],
        cover_edges_path(Some(PROFILE))
    );

    let loaded = load_cover_state(&book).unwrap().unwrap();
    assert_eq!(loaded.config, config);
    assert_eq!(loaded.receipts, receipts);

    let folder = book.parent().unwrap();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(folder)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        git_ignores(folder, ".iriebook/covers/exports/receipts.json"),
        "the receipts sidecar must be ignored"
    );
    assert!(!git_ignores(folder, ".iriebook/covers/config.json"));
}

#[test]
fn legacy_inline_receipts_read_for_freshness_then_migrate_on_next_config_write() {
    let (_root, book) = temp_book();
    let config = config();
    let receipts = receipts(PROFILE);
    let config_file = config_path(&book);
    fs::create_dir_all(config_file.parent().unwrap()).unwrap();
    fs::write(
        &config_file,
        serde_json::to_vec_pretty(&legacy_config_value(&config, &receipts)).unwrap(),
    )
    .unwrap();
    assert!(!receipts_path(&book).exists());

    let loaded = load_cover_state(&book).unwrap().expect("legacy state");
    assert_eq!(loaded.config, config);
    assert_eq!(loaded.receipts, receipts);
    assert!(
        !receipts_path(&book).exists(),
        "loading legacy config must not write the sidecar"
    );

    let design_sha256 = "a".repeat(64);
    let metadata = CoverMetadataSnapshot::default();
    let current_wrap = CoverExportSnapshot::from_inputs(
        &setup(),
        &design_sha256,
        "",
        &"b".repeat(64),
        320,
        metadata.clone(),
    );
    assert_eq!(
        cover_export_state(loaded.receipts.last_export.as_ref(), &current_wrap, true),
        CoverExportState::Current
    );
    let current_edges =
        PrintedEdgesSnapshot::from_inputs(&setup(), &design_sha256, &edge_digests(), 320, metadata);
    assert_eq!(
        cover_printed_edges_state(
            loaded.receipts.last_printed_edges.as_ref(),
            &current_edges,
            true
        ),
        CoverExportState::Current
    );

    save_cover_config(&book, &loaded.config).unwrap();
    assert!(
        receipts_path(&book).is_file(),
        "next config write migrates receipts"
    );
    let persisted_config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&config_file).unwrap()).unwrap();
    assert_no_receipt_fields(&persisted_config, "after migration");
    let migrated_receipts: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(receipts_path(&book)).unwrap()).unwrap();
    assert_eq!(migrated_receipts["last_export"]["path"], COVER_EXPORT_PATH);
    assert_eq!(
        migrated_receipts["pdf_profiles"][PROFILE.path_key()]["last_printed_edges"]["path"],
        cover_edges_path(Some(PROFILE))
    );
    assert_eq!(load_cover_state(&book).unwrap().unwrap(), loaded);

    // If both files exist, the ignored sidecar is authoritative over inline legacy fields.
    let mut sidecar = loaded.receipts.clone();
    sidecar.last_export.as_mut().unwrap().exported_at = "2026-12-02T00:00:00Z".to_string();
    sidecar.last_printed_edges = None;
    save_cover_receipts(&book, &sidecar).unwrap();
    fs::write(
        &config_file,
        serde_json::to_vec_pretty(&legacy_config_value(&config, &receipts)).unwrap(),
    )
    .unwrap();
    let authoritative = load_cover_state(&book).unwrap().unwrap();
    assert_eq!(
        authoritative.receipts, sidecar,
        "existing receipts sidecar must win over inline legacy fields"
    );
    assert_ne!(authoritative.receipts, receipts);
}

#[test]
fn invalid_sidecar_receipts_report_an_actionable_storage_error() {
    let (_root, book) = temp_book();
    save_cover_config(&book, &config()).unwrap();
    let sidecar = receipts_path(&book);
    fs::create_dir_all(sidecar.parent().unwrap()).unwrap();
    fs::write(sidecar, "{ not valid json").unwrap();

    let error = load_cover_state(&book).unwrap_err().to_string();
    assert!(
        error.contains("not valid export receipts"),
        "invalid sidecar must not be a silent reset: {error}"
    );
}
