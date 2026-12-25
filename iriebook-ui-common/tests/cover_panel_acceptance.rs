//! Acceptance through the production cover workflow seam.
//!
//! Drives `production_workflow(workspace)` with the real `designcraft-cli` and the
//! workspace design fixtures from `scripts/designcraft-design-library-fixture.py`.
//! Ignored by default because it needs the CLI and the generated fixtures:
//!
//! ```text
//! COVER_DESIGN_FIXTURE_DIR=/tmp/opencode/dc-designs \
//!   cargo test -p iriebook-ui-common --test cover_panel_acceptance -- --ignored
//! ```
//!
//! Retired with the design-library migration: the slotless legacy-fixture rows
//! (spine safety, overset x2, unnamed spine, fixture inspection) and the
//! book-local starter rows. Their coverage returns with slot-bearing variants
//! in the slot/freshness slices.

use iriebook::engines::print_cover::calculate_paperback_wrap;
use iriebook::managers::cover_workflow::{CoverWorkflow, OperatorInteriorFacts};
use iriebook::managers::printed_edges::PrintedEdgesExporter;
use iriebook::resource_access::barcode::PngBarcodeRenderer;
use iriebook::resource_access::cover_store::{
    commit_wrap_export, cover_root, ensure_cover_store, load_cover_config, load_cover_state,
    receipts_path, save_cover_config, save_cover_receipts,
};
use iriebook::resource_access::designcraft::{
    DesignCraftCli, DesignCraftInspection, DesignCraftWrapRender, DesignCraftWrapRenderer,
};
use iriebook::utilities::cover_effective::EffectiveEbookCover;
use iriebook::utilities::cover_metadata::CoverMergeFields;
use iriebook::utilities::cover_storage::{
    COVER_EXPORT_PATH, CoverExportSnapshot, CoverLastExport, CoverMetadataSnapshot, CoverReceipts,
    CoverState,
};
use iriebook::utilities::print_cover::WrapTransformPlan;
use iriebook::utilities::print_cover::{
    Bleed, PaperTrim, PaperbackBinding, PaperbackWrapSpec, SpineWidth,
};
use iriebook::utilities::types::PdfPageProfile;
use iriebook_ui_common::cover_panel::{
    CoverPanelFailure, CoverPanelState, CoverSetupInput, adopt_approved_front, adopt_front,
    associate_design, export_profile_wrap, export_wrap, panel_state, preview_front, preview_wrap,
    preview_wrap_for, production_workflow, profile_panel_state, read_profile_page_count,
    save_profile_setup, save_setup,
};
use iriebook_ui_common::managers::book_ui::BookUIManager;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn fixture_dir() -> PathBuf {
    std::env::var("COVER_FIXTURE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/opencode/dc-native"))
}

fn design_fixture_dir() -> PathBuf {
    std::env::var("COVER_DESIGN_FIXTURE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/opencode/dc-designs"))
}

/// `book()` places the manuscript at `<workspace>/<name>/manuscript.md`.
fn workspace_of(book_path: &Path) -> PathBuf {
    book_path
        .parent()
        .expect("book folder")
        .parent()
        .expect("workspace folder")
        .to_path_buf()
}

fn install_design(workspace: &Path, fixture_name: &str) -> String {
    fs::create_dir_all(workspace.join("designs")).unwrap();
    fs::copy(
        design_fixture_dir().join(format!("{fixture_name}.designcraft")),
        workspace
            .join("designs")
            .join(format!("{fixture_name}.designcraft")),
    )
    .unwrap();
    fixture_name.to_string()
}

/// Associate the valid two-slot fixture and return the workflow holding the workspace.
fn associate(book_path: &Path) -> CoverWorkflow {
    let workspace = workspace_of(book_path);
    let name = install_design(&workspace, "BOTH_SLOTS");
    let workflow = production_workflow(&workspace);
    associate_design(&workflow, book_path, &name).unwrap();
    workflow
}

fn workflow_for(book_path: &Path) -> CoverWorkflow {
    production_workflow(workspace_of(book_path))
}

fn book_state(book_path: &Path) -> Result<CoverPanelState, CoverPanelFailure> {
    panel_state(book_path, &workspace_of(book_path))
}

fn save(book_path: &Path, input: &CoverSetupInput) -> Result<CoverPanelState, CoverPanelFailure> {
    let workspace = workspace_of(book_path);
    if load_cover_config(book_path).unwrap().is_none() {
        let name = install_design(&workspace, "BOTH_SLOTS");
        let workflow = production_workflow(&workspace);
        associate_design(&workflow, book_path, &name).unwrap();
    }
    save_setup(book_path, &workspace, input)
}

fn save_profile(
    book_path: &Path,
    profile: PdfPageProfile,
    input: &CoverSetupInput,
) -> Result<CoverPanelState, CoverPanelFailure> {
    save_profile_setup(book_path, &workspace_of(book_path), profile, input)
}

fn profile_state(
    book_path: &Path,
    profile: PdfPageProfile,
) -> Result<CoverPanelState, CoverPanelFailure> {
    profile_panel_state(book_path, &workspace_of(book_path), profile)
}

fn book(root: &Path, name: &str) -> PathBuf {
    let folder = root.join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("manuscript.md"),
        "# One\n\nFirst.\n\n# Two\n\nSecond.\n",
    )
    .unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "title: Synthetic cover title\nauthor: Cover Acceptance\nlanguage: ro\n",
    )
    .unwrap();
    let legacy =
        fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/legacy-cover.jpg"))
            .unwrap();
    fs::write(folder.join("cover.jpg"), legacy.clone()).unwrap();
    // Legacy PDF-profile artwork: an untouched sentinel, not an override. The EPUB path has no
    // live profile override, so the cover must stay the book-root file while this stays identical.
    let sentinel = folder.join("profiles/pdf/draft_2_digital/printcover.jpg");
    fs::create_dir_all(sentinel.parent().unwrap()).unwrap();
    fs::write(&sentinel, legacy).unwrap();
    folder.join("manuscript.md")
}

fn input(spine_width_mm: &str, fold_safety_mm: &str) -> CoverSetupInput {
    CoverSetupInput {
        binding: "perfect_bound".into(),
        printer: "Synthetic printer".into(),
        interior_paper: "Cream 80".into(),
        cover_stock: "Matte 300".into(),
        cover_finish: "Matte".into(),
        trim_width_mm: "152.4".into(),
        trim_height_mm: "228.6".into(),
        bleed_mm: "3.175".into(),
        fold_safety_mm: fold_safety_mm.into(),
        minimum_spine_lettering_mm: "6.35".into(),
        spine_mode: "given".into(),
        spine_width_mm: spine_width_mm.into(),
        thickness_per_page_mm: String::new(),
        leaf_caliper_mm: String::new(),
        allowance_mm: String::new(),
        page_count: Some("320".into()),
        use_front_artwork_on_wrap: false,
    }
}

fn cover_bytes(book_path: &Path) -> Vec<u8> {
    fs::read(book_path.parent().unwrap().join("cover.jpg")).unwrap()
}

fn sentinel_bytes(book_path: &Path) -> Vec<u8> {
    fs::read(
        book_path
            .parent()
            .unwrap()
            .join("profiles/pdf/draft_2_digital/printcover.jpg"),
    )
    .unwrap()
}

fn validate_pdf(path: &Path) {
    let output = std::process::Command::new("designcraft-cli")
        .args(["validate-pdf", &path.to_string_lossy(), "--standard", "x1a"])
        .output()
        .expect("designcraft-cli must run");
    assert!(
        output.status.success(),
        "validate-pdf failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let start = stdout.find('{').expect("validate-pdf must print JSON");
    let end = stdout.rfind('}').expect("validate-pdf must print JSON");
    let value: serde_json::Value = serde_json::from_str(&stdout[start..=end]).unwrap();
    assert_eq!(value["valid"], true, "PDF/X-1a validation failed: {value}");
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn cover_panel_workflow_keeps_preview_separate_and_exports_a_valid_wrap() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "pass");
    let fixture = fixture_dir();
    let template = fixture.join("E2E.designcraft");
    assert!(
        template.is_file(),
        "fixture template missing: {}",
        template.display()
    );

    let workflow = workflow_for(&book_path);
    let legacy = cover_bytes(&book_path);

    let state = save(&book_path, &input("19.05", "5.0")).unwrap();
    assert_eq!(state.export_state, "never_exported");
    assert_eq!(state.effective_cover, EffectiveEbookCover::BookRoot);
    assert_eq!(
        cover_bytes(&book_path),
        legacy,
        "setup must not touch the cover"
    );
    let sentinel = sentinel_bytes(&book_path);

    let preview = preview_front(&workflow, &book_path).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));
    assert!(Path::new(&preview.path).is_file());
    assert_eq!(cover_bytes(&book_path), legacy, "preview must not adopt");
    assert_eq!(
        sentinel_bytes(&book_path),
        sentinel,
        "preview must not touch profile artwork"
    );

    let manager = Arc::new(Mutex::new(BookUIManager::new(true)));
    let adopted = adopt_front(&workflow, &manager, &book_path, Path::new(&preview.path)).unwrap();
    assert_eq!(adopted.effective_cover, EffectiveEbookCover::BookRoot);
    let adopted_bytes = cover_bytes(&book_path);
    assert_ne!(adopted_bytes, legacy, "adoption must change cover.jpg");
    assert_eq!(
        &adopted_bytes[..2],
        &[0xFF, 0xD8],
        "the adopted cover must be a JPEG"
    );
    assert_eq!(
        sentinel_bytes(&book_path),
        sentinel,
        "adoption must not touch profile artwork"
    );

    let wrap = preview_wrap(&workflow, &book_path, 320).unwrap();
    assert!(Path::new(&wrap.path).is_file(), "wrap preview PDF missing");
    assert_eq!(
        cover_bytes(&book_path),
        adopted_bytes,
        "wrap preview must not adopt"
    );
    assert_eq!(
        sentinel_bytes(&book_path),
        sentinel,
        "wrap preview must not touch profile artwork"
    );

    let exported = export_wrap(&workflow, &book_path, 320).unwrap();
    assert_eq!(exported.panel.export_state, "current");
    let pdf = book_path
        .parent()
        .unwrap()
        .join(".iriebook/covers/exports/wrap.pdf");
    assert!(pdf.is_file(), "exported wrap missing");
    assert_eq!(
        cover_bytes(&book_path),
        adopted_bytes,
        "export must not adopt"
    );
    assert_eq!(
        sentinel_bytes(&book_path),
        sentinel,
        "export must not touch profile artwork"
    );
    validate_pdf(&pdf);
    // Contained publish: the finished wrap lives only under the cover store, with no staging
    // leftovers, and nothing lands beside the manuscript.
    let book_root = book_path.parent().unwrap();
    assert!(
        !book_root.join("wrap.pdf").exists(),
        "export must not publish beside the book"
    );
    let stray: Vec<_> = fs::read_dir(&cover_root(&book_path))
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".tmp-"))
        .collect();
    assert!(
        stray.is_empty(),
        "contained publish left temporary files: {stray:?}"
    );
    assert_eq!(
        pdf.parent().unwrap(),
        cover_root(&book_path).join("exports")
    );
    // Last-good consistency: the published PDF and the recorded snapshot describe the same export.
    let loaded = iriebook::resource_access::cover_store::load_cover_state(&book_path)
        .unwrap()
        .expect("state");
    let last = loaded
        .receipts
        .last_export
        .expect("an export must record its snapshot");
    assert_eq!(last.path, ".iriebook/covers/exports/wrap.pdf");
    assert_eq!(last.snapshot.page_count, 320);
    assert_eq!(last.snapshot.design_sha256, loaded.config.design.sha256);
    assert!(
        book_path.parent().unwrap().join(&last.path).is_file(),
        "the recorded snapshot must point at the published PDF"
    );

    // A changed persisted geometry input makes the export stale.
    let refreshed = save(&book_path, &input("19.5", "5.0")).unwrap();
    assert_eq!(refreshed.export_state, "out_of_date");
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn cover_store_creates_ignore_rules_and_a_writer_lock() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "storage");
    ensure_cover_store(&book_path).unwrap();
    let cover = cover_root(&book_path);
    let ignore = fs::read_to_string(cover.join(".gitignore")).expect("cover .gitignore");
    for rule in ["exports/", "previews/", "stages/", ".write.lock"] {
        assert!(
            ignore.contains(rule),
            ".gitignore must ignore {rule}: {ignore}"
        );
    }
    assert!(
        cover.join(".write.lock").exists(),
        "the writer lock must exist after first use"
    );

    // A seeded config from the documented schema stays valid and loadable.
    save(&book_path, &input("19.05", "5.0")).unwrap();
    assert!(cover.join(".write.lock").exists());
    let config = iriebook::resource_access::cover_store::load_cover_config(&book_path)
        .unwrap()
        .expect("config");
    assert_eq!(config.design.name, "BOTH_SLOTS");
    save_cover_config(&book_path, &config).unwrap();

    let leftovers: Vec<_> = fs::read_dir(&cover)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".tmp-"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "atomic writes must not leave {leftovers:?}"
    );
}

fn pixels_differing(left: &Path, right: &Path) -> f64 {
    let output = std::process::Command::new("magick")
        .args([
            "compare",
            "-metric",
            "AE",
            &left.to_string_lossy(),
            &right.to_string_lossy(),
            "null:",
        ])
        .output()
        .expect("ImageMagick must run");
    let text = String::from_utf8_lossy(&output.stderr);
    text.split_whitespace()
        .next()
        .unwrap_or("NaN")
        .parse()
        .unwrap_or(f64::NAN)
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn adoption_uses_the_approved_preview_or_refuses_a_stale_one() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "adopt-identity");
    let workflow = workflow_for(&book_path);
    save(&book_path, &input("19.05", "5.0")).unwrap();

    let approved = preview_front(&workflow, &book_path).unwrap();
    // Approval happens against the staged preview; keep a stamped copy inside the previews folder.
    let approved_copy = Path::new(&approved.path).with_file_name("approved.png");
    fs::copy(&approved.path, &approved_copy).unwrap();
    let legacy = cover_bytes(&book_path);

    // Inputs change after approval: the title the merge would use.
    fs::write(
        book_path.parent().unwrap().join("metadata.yaml"),
        "title: A different title\nauthor: Cover Acceptance\nlanguage: ro\n",
    )
    .unwrap();
    let rerendered = preview_front(&workflow, &book_path).unwrap();
    let rerendered_copy = root.path().join("rerendered.png");
    fs::copy(&rerendered.path, &rerendered_copy).unwrap();
    assert_ne!(
        fs::read(&approved_copy).unwrap(),
        fs::read(&rerendered_copy).unwrap(),
        "changing the title must change what a fresh render produces"
    );

    let manager = Arc::new(Mutex::new(BookUIManager::new(true)));
    match adopt_front(&workflow, &manager, &book_path, &approved_copy) {
        Ok(_) => {
            let adopted = book_path.parent().unwrap().join("cover.jpg");
            let to_approved = pixels_differing(&approved_copy, &adopted);
            let to_rerendered = pixels_differing(&rerendered_copy, &adopted);
            println!(
                "ADOPTION: Ok; distance to approved {to_approved}, to re-render {to_rerendered}"
            );
            assert!(
                to_approved < to_rerendered,
                "adoption must use the approved preview, not a fresh render ({to_approved} vs {to_rerendered})"
            );
            assert_ne!(cover_bytes(&book_path), legacy);
        }
        Err(failure) => {
            println!(
                "ADOPTION: refused with {}: {}",
                failure.code, failure.message
            );
            assert!(
                !failure.code.is_empty(),
                "a stale approval must be refused with a code"
            );
            assert_eq!(
                cover_bytes(&book_path),
                legacy,
                "a refused stale approval must leave the cover alone"
            );
        }
    }
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn adoption_refuses_a_stale_content_sha256() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "adopt-stale");
    let workflow = workflow_for(&book_path);
    save(&book_path, &input("19.05", "5.0")).unwrap();
    let _preview = preview_front(&workflow, &book_path).unwrap();
    let legacy = cover_bytes(&book_path);
    let sentinel = sentinel_bytes(&book_path);

    let manager = Arc::new(Mutex::new(BookUIManager::new(true)));
    let stale = "0".repeat(64);
    let failure = adopt_approved_front(&workflow, &manager, &book_path, &stale)
        .expect_err("a content identity that does not match the preview must be refused");
    assert_eq!(failure.code, "resource_failure", "{}", failure.message);
    assert!(
        failure.message.contains("the approved preview changed"),
        "{}",
        failure.message
    );
    assert_eq!(
        cover_bytes(&book_path),
        legacy,
        "a stale approval must leave the cover alone"
    );
    assert_eq!(
        sentinel_bytes(&book_path),
        sentinel,
        "a stale approval must not touch printcover.jpg"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn adoption_writes_verified_bytes_after_the_preview_file_is_replaced() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "adopt-bytes");
    let workflow = workflow_for(&book_path);
    save(&book_path, &input("19.05", "5.0")).unwrap();

    let preview = preview_front(&workflow, &book_path).unwrap();
    // The operator approved these bytes (verified once, held in memory).
    let approved = iriebook::resource_access::cover_artifacts::verified_front_preview_bytes(
        &book_path,
        Path::new(&preview.path),
        &preview.content_sha256,
    )
    .unwrap();
    let approved_copy = root.path().join("approved.png");
    fs::write(&approved_copy, &approved).unwrap();

    // The preview path is replaced after verification (a concurrent re-render).
    let replacement = root.path().join("replacement.png");
    image::RgbaImage::from_pixel(864, 1296, image::Rgba([240, 10, 10, 255]))
        .save(&replacement)
        .unwrap();
    fs::copy(&replacement, &preview.path).unwrap();

    let sentinel = sentinel_bytes(&book_path);
    let cover_path = workflow
        .adopt_ebook_front_bytes(&book_path, &approved)
        .unwrap();
    assert_eq!(cover_path, book_path.parent().unwrap().join("cover.jpg"));

    let to_approved = pixels_differing(&approved_copy, &cover_path);
    let to_replacement = pixels_differing(&replacement, &cover_path);
    assert!(
        to_approved < to_replacement,
        "adoption must write the verified approved bytes, not the replaced preview ({to_approved} vs {to_replacement})"
    );
    assert_eq!(
        sentinel_bytes(&book_path),
        sentinel,
        "adoption must not touch printcover.jpg"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn operator_page_count_change_alone_marks_the_export_stale_and_survives_reload() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "page-count");
    let workflow = workflow_for(&book_path);
    save(&book_path, &input("19.05", "5.0")).unwrap();
    export_wrap(&workflow, &book_path, 320).unwrap();

    let mut changed = input("19.05", "5.0");
    changed.page_count = Some("321".into());
    let state = save(&book_path, &changed).unwrap();
    assert_eq!(
        state.export_state, "out_of_date",
        "a page-count-only change must stale the export"
    );
    let setup = state.setup.expect("setup view");
    assert_eq!(setup.page_count, Some(321));

    // A fresh read (what a restart shows) keeps both facts.
    let reloaded = book_state(&book_path).unwrap();
    assert_eq!(reloaded.export_state, "out_of_date");
    assert_eq!(reloaded.setup.expect("setup").page_count, Some(321));
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn a_failed_export_preserves_the_last_good_file() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "preserve");
    let workflow = workflow_for(&book_path);
    save(&book_path, &input("19.05", "5.0")).unwrap();
    export_wrap(&workflow, &book_path, 320).unwrap();
    let pdf = book_path
        .parent()
        .unwrap()
        .join(".iriebook/covers/exports/wrap.pdf");
    let good = fs::read(&pdf).unwrap();
    let cover = cover_bytes(&book_path);
    let receipts_file = receipts_path(&book_path);
    let good_receipts: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&receipts_file).unwrap()).unwrap();
    let good_snapshot = good_receipts["last_export"].clone();
    let sentinel = sentinel_bytes(&book_path);

    // Removing the associated design fails the next export without touching the last good one.
    let workspace = workspace_of(&book_path);
    fs::remove_file(workspace.join("designs/BOTH_SLOTS.designcraft")).unwrap();
    let failure = export_wrap(&workflow, &book_path, 320)
        .expect_err("a missing design must refuse the export");
    assert_eq!(failure.code, "missing_design", "{}", failure.message);
    assert_eq!(
        fs::read(&pdf).unwrap(),
        good,
        "the last good export must survive"
    );
    let failed_receipts: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&receipts_file).unwrap()).unwrap();
    assert_eq!(
        failed_receipts["last_export"], good_snapshot,
        "a failed export must keep the previous export snapshot"
    );
    assert_eq!(
        failed_receipts["last_export"]["snapshot"]["page_count"],
        320
    );
    assert_eq!(
        cover_bytes(&book_path),
        cover,
        "a failed export must not touch the cover"
    );
    // Atomic commit: a failed export leaves no temporary artifact beside the last good PDF.
    let exports: Vec<_> = fs::read_dir(pdf.parent().unwrap())
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        exports,
        vec!["wrap.pdf".to_string()],
        "a failed export must not leave staged artifacts: {exports:?}"
    );
    assert_eq!(
        sentinel_bytes(&book_path),
        sentinel,
        "a failed export must not touch profile artwork"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn invalid_config_is_reported_instead_of_looking_empty() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "invalid-config");
    let cover = iriebook::resource_access::cover_store::cover_root(&book_path);
    fs::create_dir_all(&cover).unwrap();
    fs::write(cover.join("config.json"), r#"{
      "format": "iriebook-designcraft-cover",
      "version": 1,
      "template": {"path": ".iriebook/covers/template.designcraft", "sha256": "0000000000000000000000000000000000000000000000000000000000000000"},
      "print_setup": {"binding": "perfect_bound", "printer": "", "interior_paper": "", "cover_stock": "",
        "cover_finish": "", "trim_mm": {"width": 152.4, "height": 228.6},
        "bleed_mm": {"top": 3.175, "right": 3.175, "bottom": 3.175, "left": 3.175},
        "fold_safety_mm": 5.0, "minimum_spine_lettering_mm": 6.35,
        "spine": {"kind": "direct", "width_mm": 19.05}}
    }"#).unwrap();

    let failure = book_state(&book_path).expect_err("an invalid config must surface an error");
    assert_eq!(failure.code, "invalid_config", "{}", failure.message);
    assert!(
        failure.message.to_lowercase().contains("config"),
        "{}",
        failure.message
    );
}

fn git(book: &Path, args: &[&str]) -> std::process::Output {
    std::process::Command::new("git")
        .args(args)
        .current_dir(book)
        .output()
        .expect("git must run")
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn export_snapshot_keeps_version_facts_only_in_the_snapshot() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "snapshot-shape");
    let workflow = workflow_for(&book_path);
    save(&book_path, &input("19.05", "5.0")).unwrap();
    export_wrap(&workflow, &book_path, 320).unwrap();

    let config_path = iriebook::resource_access::cover_store::config_path(&book_path);
    let config_value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
    assert!(
        config_value.get("last_export").is_none(),
        "local receipts must stay out of the versioned config"
    );
    let receipts_file = receipts_path(&book_path);
    let receipts_value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&receipts_file).unwrap()).unwrap();
    let last = &receipts_value["last_export"];
    for absent in [
        "pdf_standard",
        "geometry_version",
        "render_contract_version",
    ] {
        assert!(
            last.get(absent).is_none(),
            "last_export must not repeat {absent}: {last}"
        );
    }
    for present in [
        "pdf_standard",
        "geometry_version",
        "render_contract_version",
    ] {
        assert!(
            last["snapshot"].get(present).is_some(),
            "the snapshot must carry {present}"
        );
    }
    assert_eq!(
        last["snapshot"]["pdf_standard"], "pdf_x_1a",
        "a new wrap export must record the CMYK X-1a standard"
    );

    // An older seeded config with inline receipts repeating those fields still parses.
    let mut legacy = config_value.clone();
    legacy["last_export"] = receipts_value["last_export"].clone();
    legacy["last_export"]["pdf_standard"] = serde_json::json!("pdf_x_4");
    legacy["last_export"]["geometry_version"] = serde_json::json!(1);
    legacy["last_export"]["render_contract_version"] = serde_json::json!(1);
    fs::remove_file(&receipts_file).unwrap();
    fs::write(&config_path, serde_json::to_string_pretty(&legacy).unwrap()).unwrap();
    let loaded = iriebook::resource_access::cover_store::load_cover_state(&book_path)
        .unwrap()
        .expect("legacy config must parse");
    assert_eq!(
        loaded.receipts.last_export.unwrap().snapshot.page_count,
        320
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn cover_store_keeps_config_trackable_and_ignores_generated_files() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "gitignore");
    let workflow = workflow_for(&book_path);
    save(&book_path, &input("19.05", "5.0")).unwrap();
    preview_front(&workflow, &book_path).unwrap();
    export_wrap(&workflow, &book_path, 320).unwrap();

    let book = book_path.parent().unwrap();
    assert!(git(book, &["init", "-q"]).status.success());
    let status = git(book, &["status", "--porcelain", "-uall"]);
    let listing = String::from_utf8_lossy(&status.stdout);
    assert!(
        listing.contains(".iriebook/covers/config.json"),
        "{listing}"
    );
    assert!(
        !listing.contains(".designcraft"),
        "the workspace design must not be copied into the book: {listing}"
    );
    for generated in ["exports/", "previews/", ".write.lock"] {
        assert!(
            !listing.contains(&format!(".iriebook/covers/{generated}")),
            "generated {generated} must be ignored: {listing}"
        );
    }

    let ignored = git(
        book,
        &[
            "check-ignore",
            ".iriebook/covers/exports/wrap.pdf",
            ".iriebook/covers/exports/receipts.json",
            ".iriebook/covers/previews/front.png",
            ".iriebook/covers/.write.lock",
        ],
    );
    assert!(ignored.status.success(), "generated files must be ignored");
    let tracked = git(book, &["check-ignore", ".iriebook/covers/config.json"]);
    assert!(
        !tracked.status.success(),
        "durable cover files must stay trackable"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn a_concurrent_setup_save_refuses_the_export_and_keeps_the_newer_setup() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "conflict");
    ensure_cover_store(&book_path).unwrap();
    save(&book_path, &input("19.05", "5.0")).unwrap();

    // An approved export exists: publish its PDF and record the state the manager would keep.
    let begun = load_cover_config(&book_path)
        .unwrap()
        .expect("seeded config");
    let mut approved_config = begun.clone();
    approved_config.interior_page_count = Some(320);
    let approved_receipts = CoverReceipts {
        last_export: Some(CoverLastExport {
            path: COVER_EXPORT_PATH.to_string(),
            exported_at: "2026-12-01T00:00:00Z".to_string(),
            snapshot: CoverExportSnapshot::from_inputs(
                &begun.print_setup,
                &begun.design.sha256,
                // This row creates no artwork, so both artwork digests are empty.
                "",
                "",
                320,
                CoverMetadataSnapshot {
                    title: "Synthetic cover title".to_string(),
                    series: String::new(),
                    volume: String::new(),
                    author: "Cover Acceptance".to_string(),
                    blurb: String::new(),
                    ..Default::default()
                },
            ),
        }),
        ..Default::default()
    };
    let approved = CoverState {
        config: approved_config,
        receipts: approved_receipts,
    };
    save_cover_config(&book_path, &approved.config).unwrap();
    save_cover_receipts(&book_path, &approved.receipts).unwrap();
    let exports = cover_root(&book_path).join("exports");
    fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    fs::write(&destination, b"first wrap").unwrap();

    // A newer setup is saved while an export is in flight: the export's captured config is stale.
    let mut newer = approved.config.clone();
    newer.print_setup.printer = "Newer printer".to_string();
    save_cover_config(&book_path, &newer).unwrap();

    let staged = exports.join(".wrap.tmp-conflict.pdf");
    fs::write(&staged, b"second wrap").unwrap();
    let error = commit_wrap_export(&book_path, &staged, &destination, &approved, &approved)
        .expect_err("a config that changed under the lock must refuse the export");
    // The store now types the refusal distinctly from a generic storage failure.
    assert!(
        matches!(
            error,
            iriebook::utilities::error::IrieBookError::CoverExportConflict(_)
        ),
        "the store must return the typed conflict, got {error:?}"
    );
    assert!(
        error.to_string().contains("changed since the export began"),
        "{error}"
    );

    // Nothing published: the last good PDF survives untouched.
    assert_eq!(
        fs::read(&destination).unwrap(),
        b"first wrap",
        "a refused conflict must not publish or replace the last good PDF"
    );
    // The newer setup survives; the export did not roll it back.
    assert_eq!(
        load_cover_config(&book_path).unwrap().expect("config"),
        newer,
        "the newer setup and its last-export snapshot must survive a refused export"
    );
    // No staged artifact from the commit beside the export.
    assert!(
        !exports.join(".wrap.previous.pdf").exists(),
        "a refused conflict must not leave a previous-PDF artifact"
    );
}

/// A setup save that lands between render start and commit must surface the typed
/// `export_conflict` UI code, not a generic storage failure. The save is injected through the
/// existing wrap port, so the overlap is deterministic (no threads, no production fault hook).
struct ConflictWrap {
    cli: DesignCraftCli,
    book: PathBuf,
}

impl DesignCraftWrapRenderer for ConflictWrap {
    fn render_wrap_pdf(
        &self,
        template: &Path,
        output: &Path,
        merge: &iriebook::utilities::cover_metadata::CoverMergeFields,
        inspection: &DesignCraftInspection,
        plan: &WrapTransformPlan,
    ) -> Result<DesignCraftWrapRender, iriebook::utilities::error::IrieBookError> {
        let render = self
            .cli
            .render_wrap_pdf(template, output, merge, inspection, plan)?;
        let mut changed = load_cover_config(&self.book).unwrap().expect("config");
        changed.print_setup.printer = "Concurrent printer".to_string();
        save_cover_config(&self.book, &changed).unwrap();
        Ok(render)
    }
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn a_config_change_during_render_surfaces_export_conflict() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "export-conflict");
    ensure_cover_store(&book_path).unwrap();
    let workspace = workspace_of(&book_path);
    associate(&book_path);
    save(&book_path, &input("19.05", "5.0")).unwrap();

    let cli = DesignCraftCli::new("/usr/bin/designcraft-cli");
    let workflow = CoverWorkflow::new(
        Arc::new(cli.clone()),
        Arc::new(cli.clone()),
        Arc::new(cli.clone()),
        Arc::new(ConflictWrap {
            cli: cli.clone(),
            book: book_path.clone(),
        }),
        Arc::new(PngBarcodeRenderer),
        Arc::new(OperatorInteriorFacts),
        Arc::new(PrintedEdgesExporter::new(Arc::new(cli.clone()))),
        workspace.clone(),
    );
    let failure = export_wrap(&workflow, &book_path, 320)
        .expect_err("a setup save during render must refuse the export");
    println!("PROBE_CODE={} MESSAGE={}", failure.code, failure.message);
    assert_eq!(
        failure.code, "export_conflict",
        "a config-changed export must be the typed conflict, got {}: {}",
        failure.code, failure.message
    );
    assert!(
        failure.message.contains("changed since the export began"),
        "{}",
        failure.message
    );
}

// ---- Bundled starter template slice -------------------------------------

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn printer_bleed_controls_the_wrap_page_box() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "starter-bleed");
    let workflow = associate(&book_path);
    let mut setup = input("19.05", "0.0");
    setup.bleed_mm = "5.0".into();
    save(&book_path, &setup).unwrap();

    let preview = preview_front(&workflow, &book_path).unwrap();
    assert_eq!(
        (preview.width_px, preview.height_px),
        (864, 1296),
        "a printer bleed change must not move the ebook front"
    );

    export_wrap(&workflow, &book_path, 320).expect("export the wrap");
    let pdf = cover_root(&book_path).join("exports").join("wrap.pdf");
    validate_pdf(&pdf);

    let output = std::process::Command::new("pdfinfo")
        .arg("-box")
        .arg(&pdf)
        .output()
        .expect("pdfinfo must run");
    let text = String::from_utf8_lossy(&output.stdout);
    let media: Vec<f64> = text
        .lines()
        .find(|line| line.starts_with("MediaBox:"))
        .expect("MediaBox line")
        .split_whitespace()
        .filter_map(|token| token.parse().ok())
        .collect();
    let width = media[2] - media[0];
    let height = media[3] - media[1];
    println!("WRAP_MEDIA {width} x {height}");
    // The wrap uses the printer bleed only: (2*trim + spine) + 2*5 mm = 333.85 mm wide.
    // 340.2 mm / 964.346 pt would add the authored 3.175 mm bleed on top (double-counting).
    assert!((height - 676.346).abs() < 0.05, "wrap height {height} pt");
    assert!((width - 946.346).abs() < 0.05, "wrap width {width} pt");
}

// ---- cover.yaml field bag -------------------------------------------------

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn cover_yaml_standard_override_and_scalars_reach_the_merge() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "cover-yaml-standard");
    let folder = book_path.parent().unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "title: Synthetic cover title\nauthor: Cover Acceptance\nlanguage: ro\ngroup-position: 3\n",
    )
    .unwrap();
    fs::write(
        folder.join("cover.yaml"),
        "Volume: CARTEA I\nTagline: Night\n",
    )
    .unwrap();

    let config = iriebook::resource_access::cover_fields::load(&book_path).unwrap();
    assert_eq!(
        config
            .get("Volume")
            .and_then(|entry| entry.value.as_deref()),
        Some("CARTEA I")
    );
    assert_eq!(
        config
            .get("Tagline")
            .and_then(|entry| entry.value.as_deref()),
        Some("Night")
    );
    assert!(
        config.get("SideVolume").is_none(),
        "SideVolume uses its metadata default when not in cover.yaml"
    );

    let metadata = iriebook::resource_access::file::load_metadata(&book_path)
        .unwrap()
        .unwrap();
    let blurb = iriebook::resource_access::file::load_blurb(&book_path).unwrap();
    let merge = CoverMergeFields::from_metadata_with_config(&metadata, blurb, &config);
    assert_eq!(
        merge.volume,
        Some("CARTEA I".to_string()),
        "the standard Volume override wins"
    );
    assert_eq!(
        merge.side_volume.as_deref(),
        Some("III"),
        "SideVolume keeps the metadata Roman numeral default independently of Volume"
    );
    assert_eq!(
        merge.extras.get("Tagline").map(String::as_str),
        Some("Night"),
        "a non-standard scalar reaches the merge"
    );

    // The design binds <<Volume>>; the front still renders at 864x1296.
    let workflow = associate(&book_path);
    let preview = preview_front(&workflow, &book_path).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn cover_yaml_absent_falls_back_to_the_raw_volume() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "cover-yaml-fallback");
    let folder = book_path.parent().unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "title: Synthetic cover title\nauthor: Cover Acceptance\nlanguage: ro\ngroup-position: 3\n",
    )
    .unwrap();

    let config = iriebook::resource_access::cover_fields::load(&book_path).unwrap();
    assert!(config.is_empty(), "no cover.yaml means no overrides");
    let metadata = iriebook::resource_access::file::load_metadata(&book_path)
        .unwrap()
        .unwrap();
    let merge = CoverMergeFields::from_metadata_with_config(&metadata, None, &config);
    assert_eq!(
        merge.volume.as_deref(),
        Some("3"),
        "without cover.yaml the raw metadata volume is used"
    );
    assert_eq!(
        merge.side_volume.as_deref(),
        Some("III"),
        "without cover.yaml SideVolume default Romanises the metadata volume"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn cover_yaml_reserved_nested_and_invalid_keys_refuse_without_writes() {
    let root = tempfile::tempdir().unwrap();
    let cases = [
        ("FrontArtwork: Shadow\n", "reserved"),
        ("WrapArtwork: Shadow\n", "reserved"),
        ("ISBNBarcode: Shadow\n", "reserved"),
        ("Tagline:\n  nested: value\n", "unknown entry key"),
        ("Title:\n  override: value\n", "unknown entry key"),
        (
            "Title:\n  style:\n    color: red\n",
            "unsupported style property",
        ),
        (
            "Title:\n  style:\n    text-transform: shout\n",
            "text-transform",
        ),
        (
            "Title:\n  markdown: false\n  style:\n    text-transform: uppercase\n",
            "cannot disable markdown",
        ),
        ("Bad Key!: x\n", "letters"),
        ("1Bad: x\n", "start with a letter"),
        ("- a\n- b\n", "mapping"),
    ];
    for (index, (yaml, needle)) in cases.iter().enumerate() {
        let book_path = book(root.path(), &format!("cover-yaml-bad-{index}"));
        let folder = book_path.parent().unwrap();
        let fields = folder.join("cover.yaml");
        fs::write(&fields, yaml).unwrap();
        let before = fs::read(&fields).unwrap();

        let error = iriebook::resource_access::cover_fields::load(&book_path)
            .expect_err("an invalid cover.yaml must be refused");
        assert!(error.to_string().contains(needle), "{needle}: {error}");
        assert_eq!(
            fs::read(&fields).unwrap(),
            before,
            "a refusal must not rewrite cover.yaml"
        );

        // The panel path surfaces the same refusal and writes no preview artifact.
        let failure = preview_front(&workflow_for(&book_path), &book_path)
            .expect_err("an invalid cover.yaml must block the preview");
        assert!(
            failure.message.contains(needle),
            "{needle}: {}",
            failure.message
        );
        assert!(
            !cover_root(&book_path)
                .join("previews")
                .join("front.png")
                .exists(),
            "a refused merge must not write a preview"
        );
    }
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn editing_cover_yaml_marks_the_export_out_of_date() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "cover-yaml-freshness");
    let folder = book_path.parent().unwrap();
    let cover_yaml = folder.join("cover.yaml");
    let workflow = associate(&book_path);
    let state = || book_state(&book_path).unwrap().export_state;

    fs::write(&cover_yaml, "Volume: CARTEA I\nTagline: Night\n").unwrap();
    export_wrap(&workflow, &book_path, 320).expect("export the wrap");
    assert_eq!(state(), "current", "a fresh export must be current");

    fs::write(&cover_yaml, "Volume: CARTEA II\nTagline: Night\n").unwrap();
    assert_eq!(
        state(),
        "out_of_date",
        "editing Volume must stale the export"
    );
    export_wrap(&workflow, &book_path, 320).unwrap();
    assert_eq!(state(), "current");

    fs::write(&cover_yaml, "Volume: CARTEA II\nTagline: Dusk\n").unwrap();
    assert_eq!(
        state(),
        "out_of_date",
        "editing Tagline must stale the export"
    );
    export_wrap(&workflow, &book_path, 320).unwrap();
    assert_eq!(state(), "current");

    fs::write(folder.join("blurb.md"), "A brand new back blurb.\n").unwrap();
    assert_eq!(
        state(),
        "out_of_date",
        "editing the blurb must stale the export"
    );
    export_wrap(&workflow, &book_path, 320).unwrap();
    assert_eq!(state(), "current");

    fs::remove_file(&cover_yaml).unwrap();
    assert_eq!(
        state(),
        "out_of_date",
        "deleting cover.yaml must stale the export"
    );
}

// ---- Cover output flow: one template, ebook plus independent print profiles ----

fn profile_input(
    page_count: &str,
    bleed_mm: &str,
    fold_safety_mm: &str,
    spine_width_mm: &str,
) -> CoverSetupInput {
    let mut setup = input(spine_width_mm, fold_safety_mm);
    setup.bleed_mm = bleed_mm.into();
    setup.page_count = Some(page_count.into());
    setup
}

fn profile_wrap_pdf(book_path: &Path, profile: PdfPageProfile) -> PathBuf {
    cover_root(book_path)
        .join("exports")
        .join(profile.path_key())
        .join("wrap.pdf")
}

/// A minimal multi-page PDF that lopdf can count, at the profile's yard path.
fn write_profile_pdf(book_path: &Path, profile: PdfPageProfile, pages: usize) -> PathBuf {
    use lopdf::{Document, Object, dictionary};

    let path = iriebook::resource_access::file::get_profile_pdf_path(book_path, profile).unwrap();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut document = Document::with_version("1.5");
    let pages_id = document.new_object_id();
    let mut kids = Vec::new();
    for _ in 0..pages {
        let page_id = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 100.into(), 100.into()],
        });
        kids.push(Object::Reference(page_id));
    }
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => pages as i64,
        }),
    );
    let catalog_id = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    document.trailer.set("Root", catalog_id);
    document.save(&path).unwrap();
    path
}

fn saved_profile_page_count(book_path: &Path, profile: PdfPageProfile) -> Option<u32> {
    load_cover_config(book_path)
        .unwrap()
        .unwrap()
        .pdf_profiles
        .get(&profile)
        .and_then(|wrap| wrap.interior_page_count)
}

fn expected_media_for_spine(
    profile: PdfPageProfile,
    bleed_mm: f64,
    spine_width_mm: f64,
) -> (f64, f64) {
    let geometry = calculate_paperback_wrap(&PaperbackWrapSpec {
        trim: profile.trim_mm(),
        bleed: Bleed::all(bleed_mm),
        fold_safety_mm: 0.0,
        minimum_spine_lettering_mm: 0.0,
        binding: PaperbackBinding::PerfectBound,
        spine: SpineWidth::Direct {
            width_mm: spine_width_mm,
        },
    })
    .unwrap();
    (
        iriebook::utilities::print_cover::mm_to_points(geometry.media_width_mm),
        iriebook::utilities::print_cover::mm_to_points(geometry.media_height_mm),
    )
}

fn pdf_media_size(path: &Path) -> (f64, f64) {
    let output = std::process::Command::new("pdfinfo")
        .arg("-box")
        .arg(path)
        .output()
        .expect("pdfinfo must run");
    let text = String::from_utf8_lossy(&output.stdout);
    let media: Vec<f64> = text
        .lines()
        .find(|line| line.starts_with("MediaBox:"))
        .expect("MediaBox line")
        .split_whitespace()
        .filter_map(|token| token.parse().ok())
        .collect();
    (media[2] - media[0], media[3] - media[1])
}

fn expected_media(profile: PdfPageProfile, bleed_mm: f64, spine_width_mm: f64) -> (f64, f64) {
    let geometry = calculate_paperback_wrap(&PaperbackWrapSpec {
        trim: profile.trim_mm(),
        bleed: Bleed::all(bleed_mm),
        fold_safety_mm: 0.0,
        minimum_spine_lettering_mm: 0.0,
        binding: PaperbackBinding::PerfectBound,
        spine: SpineWidth::Direct {
            width_mm: spine_width_mm,
        },
    })
    .unwrap();
    (
        iriebook::utilities::print_cover::mm_to_points(geometry.media_width_mm),
        iriebook::utilities::print_cover::mm_to_points(geometry.media_height_mm),
    )
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn fresh_book_starts_without_a_design_and_shares_one_workspace_design() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "output-ebook-default");

    // A fresh book has nothing yet.
    let empty = book_state(&book_path).unwrap();
    assert!(empty.design.is_none());
    assert!(empty.setup.is_none());
    assert_eq!(empty.export_state, "never_exported");

    // One workspace design feeds every output; EPUB needs no print setup.
    let workflow = associate(&book_path);
    let created = book_state(&book_path).unwrap();
    let design = created.design.as_ref().expect("design view");
    assert_eq!(design.name, "BOTH_SLOTS");
    assert!(design.present);
    assert!(!design.stale);
    assert_eq!(created.export_state, "never_exported");
    for profile in PdfPageProfile::ALL {
        let state = profile_state(&book_path, profile).unwrap();
        assert_eq!(
            state.design.as_ref().map(|design| design.name.as_str()),
            Some("BOTH_SLOTS"),
            "every output must share the one workspace design"
        );
        let setup = state
            .setup
            .as_ref()
            .unwrap_or_else(|| panic!("{} must start from printable defaults", profile.label()));
        assert_eq!(setup.printer, profile.label());
        assert_eq!(
            (setup.trim_width_mm, setup.trim_height_mm),
            (profile.trim_mm().width_mm, profile.trim_mm().height_mm),
            "{} must start from its own trim",
            profile.label()
        );
        let expected_bleed = match profile {
            PdfPageProfile::Bookbite => 3.0,
            PdfPageProfile::Draft2Digital => 3.175,
        };
        assert_eq!(setup.bleed_mm, expected_bleed);
        assert_eq!(setup.binding, "perfect_bound");
        // Paper, stock, and finish are provenance-only and no longer asked for.
        assert_eq!(setup.interior_paper, "");
        assert_eq!(setup.cover_stock, "");
        assert_eq!(setup.cover_finish, "");
        assert_eq!(setup.fold_safety_mm, 2.5);
        assert_eq!(setup.minimum_spine_lettering_mm, 6.0);
        assert_eq!(setup.spine_mode, "leaf_caliper");
        let (expected_caliper, expected_allowance) = match profile {
            PdfPageProfile::Bookbite => (0.1334, 1.0),
            PdfPageProfile::Draft2Digital => (0.1, 0.5),
        };
        assert_eq!(setup.leaf_caliper_mm, Some(expected_caliper));
        assert_eq!(setup.allowance_mm, Some(expected_allowance));
        assert_eq!(
            setup.page_count, None,
            "with no profile PDF there is no detected page count"
        );
        assert!(!profile_wrap_pdf(&book_path, profile).exists());
    }

    let legacy = cover_bytes(&book_path);
    let sentinel = sentinel_bytes(&book_path);
    let preview = preview_front(&workflow, &book_path).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));

    let manager = Arc::new(Mutex::new(BookUIManager::new(true)));
    let adopted = adopt_front(&workflow, &manager, &book_path, Path::new(&preview.path)).unwrap();
    assert_eq!(adopted.effective_cover, EffectiveEbookCover::BookRoot);
    assert_ne!(
        cover_bytes(&book_path),
        legacy,
        "adoption must change cover.jpg"
    );
    assert_eq!(
        sentinel_bytes(&book_path),
        sentinel,
        "profile artwork is untouched"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn a_generated_profile_pdf_supplies_the_page_count_without_saving() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "profile-page-count");
    associate(&book_path);
    let profile = PdfPageProfile::Bookbite;

    // The operator's typed count is saved once and stays the stored value.
    let saved = save_profile(
        &book_path,
        profile,
        &profile_input("320", "3.0", "2.5", "22.0"),
    )
    .unwrap();
    assert_eq!(saved.setup.unwrap().page_count, Some(320));
    assert_eq!(saved_profile_page_count(&book_path, profile), Some(320));

    let pdf = write_profile_pdf(&book_path, profile, 17);

    assert_eq!(
        read_profile_page_count(&book_path, profile).unwrap(),
        Some(17),
        "the read path must see the generated interior PDF"
    );
    let detected = profile_state(&book_path, profile).unwrap();
    assert_eq!(detected.detected_page_count, Some(17));
    assert_eq!(
        detected.setup.unwrap().page_count,
        Some(17),
        "the panel must show the detected count"
    );
    assert_eq!(
        saved_profile_page_count(&book_path, profile),
        Some(320),
        "reading the environment must not save a new count"
    );

    // Rewriting the PDF refreshes the environment with no print-setup save.
    write_profile_pdf(&book_path, profile, 23);
    assert_eq!(
        read_profile_page_count(&book_path, profile).unwrap(),
        Some(23)
    );
    let refreshed = profile_state(&book_path, profile).unwrap();
    assert_eq!(refreshed.detected_page_count, Some(23));
    assert_eq!(refreshed.setup.unwrap().page_count, Some(23));
    assert_eq!(
        saved_profile_page_count(&book_path, profile),
        Some(320),
        "a refresh must leave the saved interior_page_count untouched"
    );
    assert!(
        pdf.is_file(),
        "the environment PDF is read in place, not moved"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn a_stale_requested_page_count_does_not_override_the_generated_pdf() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "profile-page-count-render");
    let workflow = associate(&book_path);
    let profile = PdfPageProfile::Bookbite;

    // A spine that tracks the page count makes the render prove the override.
    let mut setup = profile_input("320", "3.0", "0.0", "");
    setup.spine_mode = "leaf_caliper".into();
    setup.leaf_caliper_mm = "0.1".into();
    setup.allowance_mm = "0.5".into();
    setup.minimum_spine_lettering_mm = "0.0".into();
    save_profile(&book_path, profile, &setup).unwrap();
    write_profile_pdf(&book_path, profile, 23);

    // The caller still passes the stale typed 320; the PDF's 23 must win.
    let preview = preview_wrap_for(&workflow, &book_path, 320, Some(profile)).unwrap();
    assert_eq!(
        preview.page_count, 23,
        "the preview reports its effective count"
    );
    assert_eq!(
        preview.detected_page_count,
        Some(23),
        "the preview marks the count as read from the profile PDF"
    );
    let (width_pt, _) = pdf_media_size(Path::new(&preview.path));
    let fresh_spine_mm = (0.1 / 2.0) * 23.0 + 0.5;
    let stale_spine_mm = (0.1 / 2.0) * 320.0 + 0.5;
    let fresh = expected_media_for_spine(profile, 3.0, fresh_spine_mm);
    let stale = expected_media_for_spine(profile, 3.0, stale_spine_mm);
    assert!(
        (width_pt - fresh.0).abs() < 0.5,
        "the preview media must follow the 23-page PDF: {width_pt} pt vs {} pt",
        fresh.0
    );
    assert!(
        (width_pt - stale.0).abs() > 10.0,
        "the preview must not keep the stale 320-page spine: {width_pt} pt vs {} pt",
        stale.0
    );

    // Exporting with the same stale request records the PDF count.
    let exported = export_profile_wrap(&workflow, &book_path, profile, 320).unwrap();
    assert_eq!(exported.panel.detected_page_count, Some(23));
    assert_eq!(exported.panel.setup.unwrap().page_count, Some(23));
    assert_eq!(saved_profile_page_count(&book_path, profile), Some(23));
    let state = load_cover_state(&book_path).unwrap().unwrap();
    let last = state
        .receipts
        .pdf_profiles
        .get(&profile)
        .and_then(|receipts| receipts.last_export.as_ref())
        .expect("the export records a snapshot");
    assert_eq!(last.snapshot.page_count, 23);
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn a_regenerated_profile_pdf_marks_the_export_out_of_date() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "profile-page-count-freshness");
    let workflow = associate(&book_path);
    let profile = PdfPageProfile::Bookbite;

    save_profile(
        &book_path,
        profile,
        &profile_input("17", "3.0", "2.0", "12.0"),
    )
    .unwrap();
    let pdf = write_profile_pdf(&book_path, profile, 17);
    let exported = export_profile_wrap(&workflow, &book_path, profile, 17).unwrap();
    assert_eq!(exported.panel.export_state, "current");
    assert_eq!(exported.panel.detected_page_count, Some(17));
    assert_eq!(saved_profile_page_count(&book_path, profile), Some(17));

    // Regenerating the PDF changes the environment; freshness must notice it
    // even though no print setup was saved again.
    write_profile_pdf(&book_path, profile, 23);
    let refreshed = profile_state(&book_path, profile).unwrap();
    assert_eq!(refreshed.detected_page_count, Some(23));
    assert_eq!(
        refreshed.setup.unwrap().page_count,
        Some(23),
        "the panel shows the regenerated count"
    );
    assert_eq!(
        refreshed.export_state, "out_of_date",
        "a regenerated PDF must stale an export recorded at the old count"
    );
    assert_eq!(
        saved_profile_page_count(&book_path, profile),
        Some(17),
        "freshness must not rewrite the saved count"
    );

    // Without a readable PDF the stored count is the fallback again.
    fs::remove_file(&pdf).unwrap();
    let without_pdf = profile_state(&book_path, profile).unwrap();
    assert_eq!(without_pdf.detected_page_count, None);
    assert_eq!(without_pdf.setup.unwrap().page_count, Some(17));
    assert_eq!(
        without_pdf.export_state, "current",
        "the stored count matches the snapshot once the PDF is gone"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn draft2digital_and_bookbite_export_independent_pdfx1a_wraps() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "output-two-profiles");
    let workflow = associate(&book_path);
    let design_sha_before = book_state(&book_path).unwrap().design.unwrap().sha256;

    // Draft2Digital: the operator leaves trim blank and it is derived from the profile.
    let d2d = save_profile(
        &book_path,
        PdfPageProfile::Draft2Digital,
        &profile_input("320", "3.175", "0.0", "19.05"),
    )
    .unwrap();
    let d2d_setup = d2d.setup.as_ref().expect("Draft2Digital setup");
    assert_eq!(
        (d2d_setup.trim_width_mm, d2d_setup.trim_height_mm),
        (139.7, 215.9)
    );
    assert_eq!(d2d_setup.page_count, Some(320));
    assert_eq!(d2d.export_state, "never_exported");

    let d2d_preview = preview_wrap_for(
        &workflow,
        &book_path,
        320,
        Some(PdfPageProfile::Draft2Digital),
    )
    .unwrap();
    assert_eq!(
        Path::new(&d2d_preview.path),
        cover_root(&book_path)
            .join("previews")
            .join("draft_2_digital")
            .join("wrap-preview.pdf")
    );
    assert!(Path::new(&d2d_preview.path).is_file());

    let d2d_state =
        export_profile_wrap(&workflow, &book_path, PdfPageProfile::Draft2Digital, 320).unwrap();
    assert_eq!(d2d_state.panel.export_state, "current");
    let d2d_pdf = profile_wrap_pdf(&book_path, PdfPageProfile::Draft2Digital);
    assert_eq!(
        d2d_state.panel.last_export.as_ref().unwrap().path,
        d2d_pdf.display().to_string()
    );
    assert!(d2d_pdf.is_file());
    validate_pdf(&d2d_pdf);
    let (d2d_width, d2d_height) = pdf_media_size(&d2d_pdf);
    let (d2d_expected_width, d2d_expected_height) =
        expected_media(PdfPageProfile::Draft2Digital, 3.175, 19.05);
    assert!(
        (d2d_width - d2d_expected_width).abs() < 0.05,
        "d2d width {d2d_width}"
    );
    assert!(
        (d2d_height - d2d_expected_height).abs() < 0.05,
        "d2d height {d2d_height}"
    );
    let d2d_bytes = fs::read(&d2d_pdf).unwrap();

    // Bookbite: distinct bleed, fold safety, spine, and page count.
    let bookbite = save_profile(
        &book_path,
        PdfPageProfile::Bookbite,
        &profile_input("210", "4.0", "0.0", "22.0"),
    )
    .unwrap();
    let bookbite_setup = bookbite.setup.as_ref().expect("Bookbite setup");
    assert_eq!(
        (bookbite_setup.trim_width_mm, bookbite_setup.trim_height_mm),
        (148.0, 210.0)
    );
    assert_eq!(bookbite_setup.page_count, Some(210));
    assert_eq!(bookbite_setup.bleed_mm, 4.0);
    assert_eq!(bookbite.export_state, "never_exported");

    let bookbite_state =
        export_profile_wrap(&workflow, &book_path, PdfPageProfile::Bookbite, 210).unwrap();
    assert_eq!(bookbite_state.panel.export_state, "current");
    let bookbite_pdf = profile_wrap_pdf(&book_path, PdfPageProfile::Bookbite);
    assert_eq!(
        bookbite_state.panel.last_export.as_ref().unwrap().path,
        bookbite_pdf.display().to_string()
    );
    assert!(bookbite_pdf.is_file());
    validate_pdf(&bookbite_pdf);
    let (bookbite_width, bookbite_height) = pdf_media_size(&bookbite_pdf);
    let (bookbite_expected_width, bookbite_expected_height) =
        expected_media(PdfPageProfile::Bookbite, 4.0, 22.0);
    assert!(
        (bookbite_width - bookbite_expected_width).abs() < 0.05,
        "bookbite width {bookbite_width}"
    );
    assert!(
        (bookbite_height - bookbite_expected_height).abs() < 0.05,
        "bookbite height {bookbite_height}"
    );
    assert_ne!(
        fs::read(&bookbite_pdf).unwrap(),
        d2d_bytes,
        "the two profile wraps must be distinct artifacts"
    );

    // Exporting Bookbite must not touch Draft2Digital's artifact or settings.
    assert_eq!(fs::read(&d2d_pdf).unwrap(), d2d_bytes);
    let d2d_after = profile_state(&book_path, PdfPageProfile::Draft2Digital).unwrap();
    assert_eq!(d2d_after.export_state, "current");
    assert_eq!(d2d_after.setup.unwrap().page_count, Some(320));

    // One design still backs both outputs.
    assert_eq!(
        book_state(&book_path).unwrap().design.unwrap().sha256,
        design_sha_before
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn profile_freshness_survives_reopening_and_the_legacy_ebook_export_stays_reachable() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "output-freshness");
    let workflow = associate(&book_path);

    let d2d_input = profile_input("320", "3.175", "0.0", "19.05");
    let bookbite_input = profile_input("210", "4.0", "0.0", "22.0");
    save_profile(&book_path, PdfPageProfile::Draft2Digital, &d2d_input).unwrap();
    save_profile(&book_path, PdfPageProfile::Bookbite, &bookbite_input).unwrap();
    export_profile_wrap(&workflow, &book_path, PdfPageProfile::Draft2Digital, 320).unwrap();
    export_profile_wrap(&workflow, &book_path, PdfPageProfile::Bookbite, 210).unwrap();

    // Reading a fresh panel for each profile is the reopen path: both are current.
    let reopened_d2d = profile_state(&book_path, PdfPageProfile::Draft2Digital).unwrap();
    let reopened_bookbite = profile_state(&book_path, PdfPageProfile::Bookbite).unwrap();
    assert_eq!(reopened_d2d.export_state, "current");
    assert_eq!(reopened_bookbite.export_state, "current");
    assert_eq!(reopened_d2d.setup.as_ref().unwrap().trim_width_mm, 139.7);
    assert_eq!(
        reopened_bookbite.setup.as_ref().unwrap().trim_width_mm,
        148.0
    );

    let d2d_pdf = profile_wrap_pdf(&book_path, PdfPageProfile::Draft2Digital);
    let bookbite_pdf = profile_wrap_pdf(&book_path, PdfPageProfile::Bookbite);
    let d2d_bytes = fs::read(&d2d_pdf).unwrap();
    let bookbite_bytes = fs::read(&bookbite_pdf).unwrap();

    // A count change in one profile stales only that profile.
    save_profile(
        &book_path,
        PdfPageProfile::Draft2Digital,
        &profile_input("321", "3.175", "0.0", "19.05"),
    )
    .unwrap();
    assert_eq!(
        profile_state(&book_path, PdfPageProfile::Draft2Digital)
            .unwrap()
            .export_state,
        "out_of_date"
    );
    assert_eq!(
        profile_state(&book_path, PdfPageProfile::Bookbite)
            .unwrap()
            .export_state,
        "current"
    );
    assert_eq!(fs::read(&bookbite_pdf).unwrap(), bookbite_bytes);

    // Restoring the count makes the untouched artifact current again.
    save_profile(&book_path, PdfPageProfile::Draft2Digital, &d2d_input).unwrap();
    assert_eq!(
        profile_state(&book_path, PdfPageProfile::Draft2Digital)
            .unwrap()
            .export_state,
        "current"
    );

    // A missing profile artifact is reported as missing, not silently current.
    fs::remove_file(&d2d_pdf).unwrap();
    assert_eq!(
        profile_state(&book_path, PdfPageProfile::Draft2Digital)
            .unwrap()
            .export_state,
        "missing"
    );
    assert_eq!(
        profile_state(&book_path, PdfPageProfile::Bookbite)
            .unwrap()
            .export_state,
        "current"
    );
    export_profile_wrap(&workflow, &book_path, PdfPageProfile::Draft2Digital, 320).unwrap();
    assert_eq!(fs::read(&d2d_pdf).unwrap().len(), d2d_bytes.len());

    // The EPUB view still offers the legacy wrap export, independent of the profiles.
    let epub = export_wrap(&workflow, &book_path, 300).unwrap();
    assert_eq!(epub.panel.export_state, "current");
    let legacy_pdf = cover_root(&book_path).join("exports").join("wrap.pdf");
    assert!(legacy_pdf.is_file(), "legacy EPUB wrap export missing");
    validate_pdf(&legacy_pdf);
    let epub_state = book_state(&book_path).unwrap();
    assert_eq!(
        epub_state.last_export.as_ref().unwrap().path,
        legacy_pdf.display().to_string(),
        "the EPUB view must expose the legacy export path"
    );
    assert_eq!(epub_state.export_state, "current");
    // Both profile artifacts survive the legacy export.
    assert_eq!(fs::read(&bookbite_pdf).unwrap(), bookbite_bytes);
    assert_eq!(
        profile_state(&book_path, PdfPageProfile::Bookbite)
            .unwrap()
            .export_state,
        "current"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn a_profile_wrap_with_the_wrong_trim_is_refused_without_a_write() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "output-bad-trim");
    associate(&book_path);

    let mut config = load_cover_config(&book_path)
        .unwrap()
        .expect("starter config");
    let before = fs::read(cover_root(&book_path).join("config.json")).unwrap();
    let mut wheel = config.print_setup.clone();
    wheel.trim_mm = PaperTrim {
        width_mm: 148.0,
        height_mm: 210.0,
    };
    config.pdf_profiles.insert(
        PdfPageProfile::Draft2Digital,
        iriebook::utilities::cover_storage::ProfileWrap {
            print_setup: wheel,
            interior_page_count: Some(320),
        },
    );

    let error = save_cover_config(&book_path, &config).expect_err("wrong trim must be refused");
    let message = error.to_string();
    assert!(
        message.contains("Draft2Digital"),
        "the refusal must name the profile: {message}"
    );
    assert_eq!(
        fs::read(cover_root(&book_path).join("config.json")).unwrap(),
        before,
        "a refused profile setup must not rewrite config.json"
    );
    assert!(
        !profile_wrap_pdf(&book_path, PdfPageProfile::Draft2Digital).exists(),
        "a refused profile setup must not create an artifact"
    );
}
