//! Acceptance through the production cover workflow seam.
//!
//! Drives `production_workflow()` with the real `designcraft-cli` and the E2E fixture templates
//! from `scripts/designcraft-cover-fixture.py`. Ignored by default because it needs the CLI and the
//! generated fixtures:
//!
//! ```text
//! COVER_FIXTURE_DIR=/tmp/opencode/dc-native \
//!   cargo test -p iriebook-ui-common --test cover_panel_acceptance -- --ignored
//! ```

use iriebook::engines::print_cover::{calculate_paperback_wrap, check_spine_frames};
use iriebook::managers::cover_workflow::{CoverWorkflow, OperatorInteriorFacts};
use iriebook::resource_access::cover_store::{
    commit_wrap_export, cover_root, ensure_cover_store, load_cover_config, save_cover_config,
};
use iriebook::resource_access::designcraft::{
    DesignCraftCli, DesignCraftInspection, DesignCraftInspector, DesignCraftWrapRender,
    DesignCraftWrapRenderer,
};
use iriebook::utilities::cover_effective::{EffectiveEbookCover, LegacyProfileArtwork};
use iriebook::utilities::cover_metadata::CoverMergeFields;
use iriebook::utilities::cover_storage::{
    COVER_EXPORT_PATH, CoverExportSnapshot, CoverLastExport, CoverMetadataSnapshot,
};
use iriebook::utilities::hash::sha256_hex_bytes;
use iriebook::utilities::print_cover::PanelRole;
use iriebook::utilities::types::PdfPageProfile;
use iriebook::utilities::print_cover::WrapTransformPlan;
use iriebook::utilities::print_cover::{
    Bleed, PaperTrim, PaperbackBinding, PaperbackWrapSpec, Rect, SpineFrame, SpineWidth,
    points_to_mm,
};
use iriebook_ui_common::cover_panel::{
    CoverSetupInput, adopt_approved_front, adopt_front, create_template, export_profile_wrap,
    export_wrap, panel_state, preview_front, preview_wrap, preview_wrap_for, profile_panel_state,
    production_workflow, refresh_template, save_profile_setup, save_setup,
};
use iriebook_ui_common::managers::book_ui::BookUIManager;

/// Same long back-panel text the OVERSET fixture expects; production reads it from `blurb.md`.
fn long_blurb() -> String {
    format!(
        "A synthetic blurb long enough to overflow the back panel once merged, repeating itself so the back frame cannot contain it: {}",
        "the harbour closes at dusk. ".repeat(200)
    )
}
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn fixture_dir() -> PathBuf {
    std::env::var("COVER_FIXTURE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/opencode/dc-native"))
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

fn input(template: Option<&Path>, spine_width_mm: &str, fold_safety_mm: &str) -> CoverSetupInput {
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
        template_source: template.map(|path| path.to_string_lossy().into_owned()),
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

fn png_size(path: &Path) -> (u32, u32) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(
        &bytes[..8],
        &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
        "the front preview must be a PNG"
    );
    (
        u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
        u32::from_be_bytes(bytes[20..24].try_into().unwrap()),
    )
}

fn validate_pdf(path: &Path) {
    let output = std::process::Command::new("designcraft-cli")
        .args(["validate-pdf", &path.to_string_lossy(), "--standard", "x4"])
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
    assert_eq!(value["valid"], true, "PDF/X-4 validation failed: {value}");
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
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

    let workflow = production_workflow();
    let legacy = cover_bytes(&book_path);

    let state = save_setup(&book_path, &input(Some(&template), "19.05", "5.0")).unwrap();
    assert_eq!(state.export_state, "never_exported");
    assert_eq!(state.effective_cover, EffectiveEbookCover::BookRoot);
    assert_eq!(state.legacy_profile_artwork, LegacyProfileArtwork::Present);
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
    assert_eq!(exported.export_state, "current");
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
    let loaded = iriebook::resource_access::cover_store::load_cover_config(&book_path)
        .unwrap()
        .expect("config");
    let last = loaded
        .last_export
        .expect("an export must record its snapshot");
    assert_eq!(last.path, ".iriebook/covers/exports/wrap.pdf");
    assert_eq!(last.snapshot.page_count, 320);
    assert_eq!(last.snapshot.template_sha256, loaded.template.sha256);
    assert!(
        book_path.parent().unwrap().join(&last.path).is_file(),
        "the recorded snapshot must point at the published PDF"
    );

    // A changed persisted geometry input makes the export stale.
    let refreshed = save_setup(&book_path, &input(None, "19.5", "5.0")).unwrap();
    assert_eq!(refreshed.export_state, "out_of_date");
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn print_only_spine_safety_refusal_leaves_the_ebook_cover_alone() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "refusal");
    let template = fixture_dir().join("SAFE.designcraft");
    assert!(
        template.is_file(),
        "fixture template missing: {}",
        template.display()
    );

    let workflow = production_workflow();
    let legacy = cover_bytes(&book_path);
    let state = save_setup(&book_path, &input(Some(&template), "6.35", "5.0")).unwrap();
    assert_eq!(state.effective_cover, EffectiveEbookCover::BookRoot);

    // The ebook front is not governed by print geometry.
    let preview = preview_front(&workflow, &book_path).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));
    assert_eq!(cover_bytes(&book_path), legacy);

    let failure = export_wrap(&workflow, &book_path, 320)
        .expect_err("a spine-safety violation must refuse the wrap export");
    assert_eq!(failure.code, "spine_safety", "{}", failure.message);
    assert_eq!(
        cover_bytes(&book_path),
        legacy,
        "a refused export must not adopt"
    );
    assert!(
        !book_path
            .parent()
            .unwrap()
            .join(".iriebook/covers/exports/wrap.pdf")
            .exists()
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn print_only_overset_keeps_a_valid_front_and_refuses_the_wrap() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "overset");
    fs::write(book_path.parent().unwrap().join("blurb.md"), long_blurb()).unwrap();
    let template = fixture_dir().join("OVERSET.designcraft");
    assert!(
        template.is_file(),
        "fixture template missing: {}",
        template.display()
    );

    let workflow = production_workflow();
    let legacy = cover_bytes(&book_path);
    save_setup(&book_path, &input(Some(&template), "19.05", "5.0")).unwrap();

    // The back blurb oversets, but the ebook front is a valid, decodable 864x1296 crop.
    let preview = preview_front(&workflow, &book_path).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));
    assert_eq!(png_size(Path::new(&preview.path)), (864, 1296));
    assert_eq!(
        cover_bytes(&book_path),
        legacy,
        "a print-only overset must not adopt"
    );

    let failure =
        export_wrap(&workflow, &book_path, 320).expect_err("overset must refuse the wrap export");
    assert_eq!(failure.code, "overset", "{}", failure.message);
    assert!(
        !book_path
            .parent()
            .unwrap()
            .join(".iriebook/covers/exports/wrap.pdf")
            .exists()
    );
    assert_eq!(cover_bytes(&book_path), legacy);
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn merged_overset_keeps_the_previous_wrap_and_config() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "overset-preserve");
    fs::write(book_path.parent().unwrap().join("blurb.md"), long_blurb()).unwrap();
    let template = fixture_dir().join("OVERSET.designcraft");
    save_setup(&book_path, &input(Some(&template), "19.05", "5.0")).unwrap();
    ensure_cover_store(&book_path).unwrap();

    // A previous good export and its snapshot already exist on disk.
    let begun = load_cover_config(&book_path)
        .unwrap()
        .expect("seeded config");
    let mut approved = begun.clone();
    approved.interior_page_count = Some(320);
    approved.last_export = Some(CoverLastExport {
        path: COVER_EXPORT_PATH.to_string(),
        exported_at: "2026-12-01T00:00:00Z".to_string(),
        snapshot: CoverExportSnapshot::from_inputs(
            &begun.print_setup,
            &begun.template.sha256,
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
    });
    save_cover_config(&book_path, &approved).unwrap();
    let exports = cover_root(&book_path).join("exports");
    fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    fs::write(&destination, b"previous wrap").unwrap();

    // The merged back story oversets; the export is gated before commit.
    let workflow = production_workflow();
    let failure = export_wrap(&workflow, &book_path, 320)
        .expect_err("a merged overset must refuse the wrap export");
    assert_eq!(failure.code, "overset", "{}", failure.message);

    assert_eq!(
        fs::read(&destination).unwrap(),
        b"previous wrap",
        "a refused overset must keep the previous wrap"
    );
    assert_eq!(
        load_cover_config(&book_path).unwrap().expect("config"),
        approved,
        "a refused overset must keep the previous config and its snapshot"
    );
    let leftovers: Vec<_> = fs::read_dir(&exports)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        leftovers,
        vec!["wrap.pdf".to_string()],
        "a refused overset must not leave a staged artifact: {leftovers:?}"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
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
    let template = fixture_dir().join("E2E.designcraft");
    save_setup(&book_path, &input(Some(&template), "19.05", "5.0")).unwrap();
    assert!(cover.join(".write.lock").exists());
    let template_copy = cover.join("template.designcraft");
    assert!(template_copy.is_file());
    let config = iriebook::resource_access::cover_store::load_cover_config(&book_path)
        .unwrap()
        .expect("config");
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

fn magick_identify(path: &Path) -> String {
    let output = std::process::Command::new("magick")
        .args(["identify", "-format", "%wx%h", &path.to_string_lossy()])
        .output()
        .expect("ImageMagick must run");
    assert!(output.status.success(), "identify failed");
    String::from_utf8_lossy(&output.stdout).trim().to_string()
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
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn adoption_uses_the_approved_preview_or_refuses_a_stale_one() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "adopt-identity");
    let workflow = production_workflow();
    save_setup(
        &book_path,
        &input(Some(&fixture_dir().join("E2E.designcraft")), "19.05", "5.0"),
    )
    .unwrap();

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
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn adoption_refuses_a_stale_content_sha256() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "adopt-stale");
    let workflow = production_workflow();
    save_setup(
        &book_path,
        &input(Some(&fixture_dir().join("E2E.designcraft")), "19.05", "5.0"),
    )
    .unwrap();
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
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn adoption_writes_verified_bytes_after_the_preview_file_is_replaced() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "adopt-bytes");
    let workflow = production_workflow();
    save_setup(
        &book_path,
        &input(Some(&fixture_dir().join("E2E.designcraft")), "19.05", "5.0"),
    )
    .unwrap();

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
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn operator_page_count_change_alone_marks_the_export_stale_and_survives_reload() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "page-count");
    let workflow = production_workflow();
    save_setup(
        &book_path,
        &input(Some(&fixture_dir().join("E2E.designcraft")), "19.05", "5.0"),
    )
    .unwrap();
    export_wrap(&workflow, &book_path, 320).unwrap();

    let mut changed = input(None, "19.05", "5.0");
    changed.page_count = Some("321".into());
    let state = save_setup(&book_path, &changed).unwrap();
    assert_eq!(
        state.export_state, "out_of_date",
        "a page-count-only change must stale the export"
    );
    let setup = state.setup.expect("setup view");
    assert_eq!(setup.page_count, Some(321));

    // A fresh read (what a restart shows) keeps both facts.
    let reloaded = iriebook_ui_common::cover_panel::panel_state(&book_path).unwrap();
    assert_eq!(reloaded.export_state, "out_of_date");
    assert_eq!(reloaded.setup.expect("setup").page_count, Some(321));
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn a_failed_export_preserves_the_last_good_file() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "preserve");
    let workflow = production_workflow();
    save_setup(
        &book_path,
        &input(Some(&fixture_dir().join("E2E.designcraft")), "19.05", "5.0"),
    )
    .unwrap();
    export_wrap(&workflow, &book_path, 320).unwrap();
    let pdf = book_path
        .parent()
        .unwrap()
        .join(".iriebook/covers/exports/wrap.pdf");
    let good = fs::read(&pdf).unwrap();
    let cover = cover_bytes(&book_path);
    let config_path = iriebook::resource_access::cover_store::config_path(&book_path);
    let good_config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
    let good_snapshot = good_config["last_export"].clone();
    let sentinel = sentinel_bytes(&book_path);

    // Switching to an overset template (with the book-local blurb it merges) fails the next export.
    fs::write(book_path.parent().unwrap().join("blurb.md"), long_blurb()).unwrap();
    save_setup(
        &book_path,
        &input(
            Some(&fixture_dir().join("OVERSET.designcraft")),
            "19.05",
            "5.0",
        ),
    )
    .unwrap();
    let failure = export_wrap(&workflow, &book_path, 320)
        .expect_err("a print-only overset must refuse the export");
    assert_eq!(failure.code, "overset", "{}", failure.message);
    assert_eq!(
        fs::read(&pdf).unwrap(),
        good,
        "the last good export must survive"
    );
    let failed_config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
    assert_eq!(
        failed_config["last_export"], good_snapshot,
        "a failed export must keep the previous export snapshot"
    );
    assert_eq!(failed_config["last_export"]["snapshot"]["page_count"], 320);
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
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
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

    let failure = iriebook_ui_common::cover_panel::panel_state(&book_path)
        .expect_err("an invalid config must surface an error");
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
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn export_snapshot_keeps_version_facts_only_in_the_snapshot() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "snapshot-shape");
    let workflow = production_workflow();
    save_setup(
        &book_path,
        &input(Some(&fixture_dir().join("E2E.designcraft")), "19.05", "5.0"),
    )
    .unwrap();
    export_wrap(&workflow, &book_path, 320).unwrap();

    let config_path = iriebook::resource_access::cover_store::config_path(&book_path);
    let text = fs::read_to_string(&config_path).unwrap();
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    let last = &value["last_export"];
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

    // An older seeded config that repeats those fields at last_export still parses.
    let mut legacy = value.clone();
    legacy["last_export"]["pdf_standard"] = serde_json::json!("pdf_x_4");
    legacy["last_export"]["geometry_version"] = serde_json::json!(1);
    legacy["last_export"]["render_contract_version"] = serde_json::json!(1);
    fs::write(&config_path, serde_json::to_string_pretty(&legacy).unwrap()).unwrap();
    let loaded = iriebook::resource_access::cover_store::load_cover_config(&book_path)
        .unwrap()
        .expect("legacy config must parse");
    assert_eq!(loaded.last_export.unwrap().snapshot.page_count, 320);
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn cover_store_keeps_config_trackable_and_ignores_generated_files() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "gitignore");
    let workflow = production_workflow();
    save_setup(
        &book_path,
        &input(Some(&fixture_dir().join("E2E.designcraft")), "19.05", "5.0"),
    )
    .unwrap();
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
        listing.contains(".iriebook/covers/template.designcraft"),
        "{listing}"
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
            ".iriebook/covers/previews/front.png",
            ".iriebook/covers/.write.lock",
        ],
    );
    assert!(ignored.status.success(), "generated files must be ignored");
    let tracked = git(
        book,
        &[
            "check-ignore",
            ".iriebook/covers/config.json",
            ".iriebook/covers/template.designcraft",
        ],
    );
    assert!(
        !tracked.status.success(),
        "durable cover files must stay trackable"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn fixtures_inspect_as_contract_templates() {
    let cli = DesignCraftCli::new("/usr/bin/designcraft-cli");
    for (name, spine) in [("A", 36.0), ("B", 36.0), ("SAFE", 18.0)] {
        let inspection = cli
            .inspect_template(&fixture_dir().join(format!("{name}.designcraft")))
            .expect("inspect fixture");
        assert!(!inspection.facing_pages, "{name}: one non-facing wrap page");
        assert!(
            (inspection.page_width_pt - (2.0 * 432.0 + spine)).abs() < 0.01,
            "{name}: page width"
        );
        assert!(
            (inspection.page_height_pt - 648.0).abs() < 0.01,
            "{name}: page height"
        );
        assert_eq!(
            inspection.fold_guides_x_pt,
            vec![432.0, 432.0 + spine],
            "{name}: folds"
        );
        for role in [
            PanelRole::Background,
            PanelRole::Back,
            PanelRole::Front,
            PanelRole::Spine,
        ] {
            assert!(
                !inspection.panels_in_role(role).is_empty(),
                "{name}: missing {role:?}"
            );
        }
        let uses: Vec<(&str, u32)> = inspection
            .fields
            .iter()
            .map(|field| (field.name.as_str(), field.uses))
            .collect();
        assert_eq!(
            uses,
            vec![
                ("Title", 2),
                ("Series", 1),
                ("Volume", 1),
                ("Author", 2),
                ("Blurb", 1)
            ],
            "{name}: merge-field provenance"
        );
        assert!(
            inspection
                .links
                .iter()
                .all(|link| link.status.as_deref() == Some("embedded")),
            "{name}: artwork must be embedded"
        );
    }
    // SAFE exposes its named nested spine frames for the per-frame safety check.
    let safe = cli
        .inspect_template(&fixture_dir().join("SAFE.designcraft"))
        .unwrap();
    let names: Vec<&str> = safe
        .panels_in_role(PanelRole::Spine)
        .iter()
        .map(|panel| panel.name.as_str())
        .collect();
    assert!(
        names.contains(&"spine-title") && names.contains(&"spine-author"),
        "{names:?}"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn an_unnamed_spine_child_is_surfaced_and_checked() {
    let cli = DesignCraftCli::new("/usr/bin/designcraft-cli");
    let inspection = cli
        .inspect_template(&fixture_dir().join("HIDDEN.designcraft"))
        .expect("inspect hidden-descendant fixture");

    let spine_panels: Vec<_> = inspection.panels_in_role(PanelRole::Spine);
    let child = spine_panels
        .iter()
        .find(|panel| panel.name.starts_with("unnamed text frame #"))
        .expect("the wide unnamed child must be surfaced with a diagnostic name");
    assert!(
        child.bounds_pt.is_some(),
        "the diagnostic child must keep its bounds"
    );

    let geometry = calculate_paperback_wrap(&PaperbackWrapSpec {
        trim: PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        bleed: Bleed::all(points_to_mm(9.0)),
        fold_safety_mm: 5.0,
        minimum_spine_lettering_mm: 6.35,
        binding: PaperbackBinding::PerfectBound,
        spine: SpineWidth::Direct {
            width_mm: points_to_mm(54.0),
        },
    })
    .expect("wrap geometry");
    let frames: Vec<SpineFrame> = spine_panels
        .iter()
        .filter_map(|panel| {
            panel.bounds_pt.map(|b| SpineFrame {
                name: panel.name.clone(),
                rect: Rect {
                    left: points_to_mm(b[0]),
                    top: points_to_mm(b[1]),
                    right: points_to_mm(b[2]),
                    bottom: points_to_mm(b[3]),
                },
            })
        })
        .collect();
    let problems = check_spine_frames(&geometry, &frames);
    assert!(
        problems.iter().any(|problem| problem.frame == child.name),
        "the engine must report the unnamed wide child: {problems:?}"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn a_concurrent_setup_save_refuses_the_export_and_keeps_the_newer_setup() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "conflict");
    ensure_cover_store(&book_path).unwrap();
    let template = fixture_dir().join("E2E.designcraft");
    save_setup(&book_path, &input(Some(&template), "19.05", "5.0")).unwrap();

    // An approved export exists: publish its PDF and snapshot the config the manager would keep.
    let begun = load_cover_config(&book_path)
        .unwrap()
        .expect("seeded config");
    let mut approved = begun.clone();
    approved.interior_page_count = Some(320);
    approved.last_export = Some(CoverLastExport {
        path: COVER_EXPORT_PATH.to_string(),
        exported_at: "2026-12-01T00:00:00Z".to_string(),
        snapshot: CoverExportSnapshot::from_inputs(
            &begun.print_setup,
            &begun.template.sha256,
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
    });
    save_cover_config(&book_path, &approved).unwrap();
    let exports = cover_root(&book_path).join("exports");
    fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    fs::write(&destination, b"first wrap").unwrap();

    // A newer setup is saved while an export is in flight: the export's captured config is stale.
    let mut newer = approved.clone();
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
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn a_config_change_during_render_surfaces_export_conflict() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "export-conflict");
    ensure_cover_store(&book_path).unwrap();
    let template = fixture_dir().join("E2E.designcraft");
    save_setup(&book_path, &input(Some(&template), "19.05", "5.0")).unwrap();

    let cli = DesignCraftCli::new("/usr/bin/designcraft-cli");
    let workflow = CoverWorkflow::new(
        Arc::new(cli.clone()),
        Arc::new(cli.clone()),
        Arc::new(cli.clone()),
        Arc::new(ConflictWrap {
            cli: cli.clone(),
            book: book_path.clone(),
        }),
        Arc::new(OperatorInteriorFacts),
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
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn starter_template_creates_a_conformant_config_and_leaves_artwork() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "starter-create");
    let cover = fs::read(book_path.parent().unwrap().join("cover.jpg")).unwrap();
    let sentinel = sentinel_bytes(&book_path);

    let state = create_template(&book_path).expect("create the starter template");
    assert!(
        !state.can_create_starter,
        "the starter must no longer be available"
    );

    let cover_dir = cover_root(&book_path);
    assert!(
        cover_dir.join("template.designcraft").is_file(),
        "starter template must exist"
    );
    assert!(
        cover_dir.join("config.json").is_file(),
        "starter config must exist"
    );

    let config = load_cover_config(&book_path).unwrap().expect("config");
    assert_eq!(
        config.print_setup.trim_mm,
        PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6
        }
    );
    assert_eq!(config.print_setup.bleed_mm, Bleed::all(3.175));
    assert_eq!(
        config.print_setup.spine,
        SpineWidth::Direct { width_mm: 19.05 }
    );

    // The bundled starter binds all five merge fields: Title x2, Series x1, Volume x1,
    // Author x2, Blurb x1.
    let cli = DesignCraftCli::new("/usr/bin/designcraft-cli");
    let inspection = cli
        .inspect_template(&cover_dir.join("template.designcraft"))
        .expect("inspect the created starter template");
    let uses: Vec<_> = inspection
        .fields
        .iter()
        .map(|field| (field.name.as_str(), field.uses))
        .collect();
    assert_eq!(
        uses,
        [
            ("Title", 2),
            ("Series", 1),
            ("VolumeDisplay", 2),
            ("Author", 3),
            ("Blurb", 1),
        ],
        "the bundled starter must bind all five merge fields"
    );
    let fonts: Vec<_> = inspection
        .fonts
        .iter()
        .map(|font| (font.family.as_str(), font.style.as_str(), font.missing, font.style_missing))
        .collect();
    assert_eq!(
        fonts,
        [
            ("Cinzel", "Bold", false, false),
            ("Cinzel", "Regular", false, false),
            ("Noto Serif", "Regular", false, false),
            ("Playfair Display SC", "Regular", false, false),
        ],
        "the starter must use the Canva display fonts and resolve them exactly"
    );

    let preview = preview_front(&production_workflow(), &book_path).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));

    assert_eq!(
        fs::read(book_path.parent().unwrap().join("cover.jpg")).unwrap(),
        cover,
        "the starter must not touch cover.jpg"
    );
    assert_eq!(
        sentinel_bytes(&book_path),
        sentinel,
        "the starter must not touch printcover.jpg"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn starter_template_is_refused_and_writes_nothing_when_one_exists() {
    let root = tempfile::tempdir().unwrap();

    // A book with an existing config.
    let configured = book(root.path(), "starter-configured");
    save_setup(
        &configured,
        &input(Some(&fixture_dir().join("E2E.designcraft")), "19.05", "5.0"),
    )
    .unwrap();
    let cover_dir = cover_root(&configured);
    let config_before = fs::read(cover_dir.join("config.json")).unwrap();
    let template_before = fs::read(cover_dir.join("template.designcraft")).unwrap();
    let failure =
        create_template(&configured).expect_err("an existing config must refuse the starter");
    assert_eq!(failure.code, "template_exists", "{}", failure.message);
    assert_eq!(
        fs::read(cover_dir.join("config.json")).unwrap(),
        config_before
    );
    assert_eq!(
        fs::read(cover_dir.join("template.designcraft")).unwrap(),
        template_before
    );

    // A book with only a template.
    let templated = book(root.path(), "starter-templated");
    let tdir = cover_root(&templated);
    fs::create_dir_all(&tdir).unwrap();
    fs::copy(
        fixture_dir().join("E2E.designcraft"),
        tdir.join("template.designcraft"),
    )
    .unwrap();
    let failure =
        create_template(&templated).expect_err("an existing template must refuse the starter");
    assert_eq!(failure.code, "template_exists", "{}", failure.message);
    assert!(
        !tdir.join("config.json").exists(),
        "a refused starter must not write a config"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn refresh_template_registers_a_new_sha_without_changing_setup() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "starter-refresh");
    create_template(&book_path).expect("create the starter template");
    let before = load_cover_config(&book_path).unwrap().expect("config");

    // "Edit" the template: a different valid design at the same trim/spine/bleed.
    let edited = fs::read(fixture_dir().join("E2E.designcraft")).unwrap();
    fs::write(cover_root(&book_path).join("template.designcraft"), &edited).unwrap();
    let edited_sha = sha256_hex_bytes(&edited);

    refresh_template(&book_path).expect("register the edited template");
    let after = load_cover_config(&book_path).unwrap().expect("config");
    assert_eq!(
        after.template.sha256, edited_sha,
        "the edited sha must be registered"
    );
    assert_ne!(
        after.template.sha256, before.template.sha256,
        "the edit must change the sha"
    );
    assert_eq!(
        after.print_setup, before.print_setup,
        "refresh must not change the saved setup"
    );

    let workflow = production_workflow();
    let preview = preview_front(&workflow, &book_path).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));

    let manager = Arc::new(Mutex::new(BookUIManager::new(true)));
    adopt_front(&workflow, &manager, &book_path, Path::new(&preview.path)).unwrap();
    let adopted = image::open(book_path.parent().unwrap().join("cover.jpg")).unwrap();
    assert_eq!(
        (adopted.width(), adopted.height()),
        (864, 1296),
        "adoption must keep 864x1296"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn printer_bleed_controls_the_wrap_page_box() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "starter-bleed");
    create_template(&book_path).expect("create the starter template");
    let mut setup = input(None, "19.05", "0.0");
    setup.bleed_mm = "5.0".into();
    save_setup(&book_path, &setup).unwrap();

    let workflow = production_workflow();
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
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn cover_yaml_volume_display_and_scalars_reach_the_merge() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "cover-yaml-display");
    let folder = book_path.parent().unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "title: Synthetic cover title\nauthor: Cover Acceptance\nlanguage: ro\ngroup-position: 3\n",
    )
    .unwrap();
    fs::write(
        folder.join("cover.yaml"),
        "VolumeDisplay: CARTEA I\nTagline: Night\n",
    )
    .unwrap();

    let extras = iriebook::resource_access::file::load_cover_extras(&book_path).unwrap();
    assert_eq!(
        extras.get("VolumeDisplay").map(String::as_str),
        Some("CARTEA I")
    );
    assert_eq!(extras.get("Tagline").map(String::as_str), Some("Night"));

    let metadata = iriebook::resource_access::file::load_metadata(&book_path)
        .unwrap()
        .unwrap();
    let blurb = iriebook::resource_access::file::load_blurb(&book_path).unwrap();
    let merge = CoverMergeFields::from_metadata(&metadata, blurb).with_extras(extras);
    assert_eq!(
        merge.volume,
        Some("3".to_string()),
        "the raw volume stays available"
    );
    assert_eq!(
        merge.volume_display(),
        "CARTEA I",
        "VolumeDisplay wins the volume line"
    );
    assert_eq!(
        merge.extras.get("Tagline").map(String::as_str),
        Some("Night"),
        "an extra scalar reaches the merge"
    );

    // The starter template binds <<VolumeDisplay>>; the front still renders at 864x1296.
    create_template(&book_path).expect("create the starter setup");
    let workflow = production_workflow();
    let preview = preview_front(&workflow, &book_path).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn cover_yaml_absent_falls_back_to_the_raw_volume() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "cover-yaml-fallback");
    let folder = book_path.parent().unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "title: Synthetic cover title\nauthor: Cover Acceptance\nlanguage: ro\ngroup-position: 3\n",
    )
    .unwrap();

    let extras = iriebook::resource_access::file::load_cover_extras(&book_path).unwrap();
    assert!(extras.is_empty(), "no cover.yaml means no extras");
    let metadata = iriebook::resource_access::file::load_metadata(&book_path)
        .unwrap()
        .unwrap();
    let merge = CoverMergeFields::from_metadata(&metadata, None).with_extras(extras);
    assert_eq!(
        merge.volume_display(),
        "3",
        "without cover.yaml the raw volume is used"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn cover_yaml_reserved_nested_and_invalid_keys_refuse_without_writes() {
    let root = tempfile::tempdir().unwrap();
    let cases = [
        ("Title: Shadow\n", "reserved"),
        ("Tagline:\n  nested: value\n", "scalar"),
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

        let error = iriebook::resource_access::file::load_cover_extras(&book_path)
            .expect_err("an invalid cover.yaml must be refused");
        assert!(error.to_string().contains(needle), "{needle}: {error}");
        assert_eq!(
            fs::read(&fields).unwrap(),
            before,
            "a refusal must not rewrite cover.yaml"
        );

        // The panel path surfaces the same refusal and writes no preview artifact.
        let failure = preview_front(&production_workflow(), &book_path)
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
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn editing_cover_yaml_marks_the_export_out_of_date() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "cover-yaml-freshness");
    let folder = book_path.parent().unwrap();
    let cover_yaml = folder.join("cover.yaml");
    create_template(&book_path).expect("create the starter setup");
    let workflow = production_workflow();
    let state = || panel_state(&book_path).unwrap().export_state;

    fs::write(&cover_yaml, "VolumeDisplay: CARTEA I\nTagline: Night\n").unwrap();
    export_wrap(&workflow, &book_path, 320).expect("export the wrap");
    assert_eq!(state(), "current", "a fresh export must be current");

    fs::write(&cover_yaml, "VolumeDisplay: CARTEA II\nTagline: Night\n").unwrap();
    assert_eq!(state(), "out_of_date", "editing VolumeDisplay must stale the export");
    export_wrap(&workflow, &book_path, 320).unwrap();
    assert_eq!(state(), "current");

    fs::write(&cover_yaml, "VolumeDisplay: CARTEA II\nTagline: Dusk\n").unwrap();
    assert_eq!(state(), "out_of_date", "editing Tagline must stale the export");
    export_wrap(&workflow, &book_path, 320).unwrap();
    assert_eq!(state(), "current");

    fs::write(folder.join("blurb.md"), "A brand new back blurb.\n").unwrap();
    assert_eq!(state(), "out_of_date", "editing the blurb must stale the export");
    export_wrap(&workflow, &book_path, 320).unwrap();
    assert_eq!(state(), "current");

    fs::remove_file(&cover_yaml).unwrap();
    assert_eq!(state(), "out_of_date", "deleting cover.yaml must stale the export");
}

// ---- Cover output flow: one template, ebook plus independent print profiles ----

fn profile_input(
    page_count: &str,
    bleed_mm: &str,
    fold_safety_mm: &str,
    spine_width_mm: &str,
) -> CoverSetupInput {
    let mut setup = input(None, spine_width_mm, fold_safety_mm);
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

fn expected_media(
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

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn fresh_book_clones_the_starter_and_the_ebook_output_needs_no_profile() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "output-ebook-default");
    let workflow = production_workflow();

    // A fresh book has nothing yet.
    let empty = panel_state(&book_path).unwrap();
    assert!(empty.can_create_starter);
    assert!(empty.template.is_none());
    assert!(empty.setup.is_none());
    assert_eq!(empty.export_state, "never_exported");

    // Creating the book-local starter clones the bundled asset into the book.
    let created = create_template(&book_path).unwrap();
    assert!(!created.can_create_starter);
    let template_path = created.template.as_ref().unwrap().path.clone();
    let template_file = book_path.parent().unwrap().join(&template_path);
    assert!(template_file.is_file(), "starter template missing");
    assert!(
        template_path.starts_with(".iriebook/covers/"),
        "the template must be book-local: {template_path}"
    );

    // The EPUB output is usable with no profile selected: no profile artifacts, no
    // printer setup required.
    assert_eq!(created.export_state, "never_exported");
    for profile in PdfPageProfile::ALL {
        let state = profile_panel_state(&book_path, profile).unwrap();
        assert_eq!(
            state.template.as_ref().map(|template| template.path.as_str()),
            Some(template_path.as_str()),
            "every output must share the one book-local template"
        );
        assert!(
            state.setup.is_none(),
            "a profile with no saved wrap must not invent a print setup"
        );
        assert!(!profile_wrap_pdf(&book_path, profile).exists());
    }

    let legacy = cover_bytes(&book_path);
    let sentinel = sentinel_bytes(&book_path);
    let preview = preview_front(&workflow, &book_path).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));

    let manager = Arc::new(Mutex::new(BookUIManager::new(true)));
    let adopted =
        adopt_front(&workflow, &manager, &book_path, Path::new(&preview.path)).unwrap();
    assert_eq!(adopted.effective_cover, EffectiveEbookCover::BookRoot);
    assert_ne!(cover_bytes(&book_path), legacy, "adoption must change cover.jpg");
    assert_eq!(sentinel_bytes(&book_path), sentinel, "profile artwork is untouched");
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn draft2digital_and_bookbite_export_independent_pdfx4_wraps() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "output-two-profiles");
    create_template(&book_path).unwrap();
    let workflow = production_workflow();
    let template_sha_before = panel_state(&book_path).unwrap().template.unwrap().sha256;

    // Draft2Digital: the operator leaves trim blank and it is derived from the profile.
    let d2d = save_profile_setup(
        &book_path,
        PdfPageProfile::Draft2Digital,
        &profile_input("320", "3.175", "3.0", "19.05"),
    )
    .unwrap();
    let d2d_setup = d2d.setup.as_ref().expect("Draft2Digital setup");
    assert_eq!((d2d_setup.trim_width_mm, d2d_setup.trim_height_mm), (139.7, 215.9));
    assert_eq!(d2d_setup.page_count, Some(320));
    assert_eq!(d2d.export_state, "never_exported");

    let d2d_preview =
        preview_wrap_for(&workflow, &book_path, 320, Some(PdfPageProfile::Draft2Digital)).unwrap();
    assert_eq!(
        Path::new(&d2d_preview.path),
        cover_root(&book_path)
            .join("previews")
            .join("draft_2_digital")
            .join("wrap-preview.pdf")
    );
    assert!(Path::new(&d2d_preview.path).is_file());

    let d2d_state = export_profile_wrap(
        &workflow,
        &book_path,
        PdfPageProfile::Draft2Digital,
        320,
    )
    .unwrap();
    assert_eq!(d2d_state.export_state, "current");
    let d2d_pdf = profile_wrap_pdf(&book_path, PdfPageProfile::Draft2Digital);
    assert_eq!(
        d2d_state.last_export.as_ref().unwrap().path,
        d2d_pdf.display().to_string()
    );
    assert!(d2d_pdf.is_file());
    validate_pdf(&d2d_pdf);
    let (d2d_width, d2d_height) = pdf_media_size(&d2d_pdf);
    let (d2d_expected_width, d2d_expected_height) =
        expected_media(PdfPageProfile::Draft2Digital, 3.175, 19.05);
    assert!((d2d_width - d2d_expected_width).abs() < 0.05, "d2d width {d2d_width}");
    assert!((d2d_height - d2d_expected_height).abs() < 0.05, "d2d height {d2d_height}");
    let d2d_bytes = fs::read(&d2d_pdf).unwrap();

    // Bookbite: distinct bleed, fold safety, spine, and page count.
    let bookbite = save_profile_setup(
        &book_path,
        PdfPageProfile::Bookbite,
        &profile_input("210", "4.0", "2.5", "22.0"),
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
    assert_eq!(bookbite_state.export_state, "current");
    let bookbite_pdf = profile_wrap_pdf(&book_path, PdfPageProfile::Bookbite);
    assert_eq!(
        bookbite_state.last_export.as_ref().unwrap().path,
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
    let d2d_after = profile_panel_state(&book_path, PdfPageProfile::Draft2Digital).unwrap();
    assert_eq!(d2d_after.export_state, "current");
    assert_eq!(d2d_after.setup.unwrap().page_count, Some(320));

    // One template still backs both outputs.
    assert_eq!(
        panel_state(&book_path).unwrap().template.unwrap().sha256,
        template_sha_before
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn profile_freshness_survives_reopening_and_the_legacy_ebook_export_stays_reachable() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "output-freshness");
    create_template(&book_path).unwrap();
    let workflow = production_workflow();

    let d2d_input = profile_input("320", "3.175", "3.0", "19.05");
    let bookbite_input = profile_input("210", "4.0", "2.5", "22.0");
    save_profile_setup(&book_path, PdfPageProfile::Draft2Digital, &d2d_input).unwrap();
    save_profile_setup(&book_path, PdfPageProfile::Bookbite, &bookbite_input).unwrap();
    export_profile_wrap(&workflow, &book_path, PdfPageProfile::Draft2Digital, 320).unwrap();
    export_profile_wrap(&workflow, &book_path, PdfPageProfile::Bookbite, 210).unwrap();

    // Reading a fresh panel for each profile is the reopen path: both are current.
    let reopened_d2d = profile_panel_state(&book_path, PdfPageProfile::Draft2Digital).unwrap();
    let reopened_bookbite = profile_panel_state(&book_path, PdfPageProfile::Bookbite).unwrap();
    assert_eq!(reopened_d2d.export_state, "current");
    assert_eq!(reopened_bookbite.export_state, "current");
    assert_eq!(reopened_d2d.setup.as_ref().unwrap().trim_width_mm, 139.7);
    assert_eq!(reopened_bookbite.setup.as_ref().unwrap().trim_width_mm, 148.0);

    let d2d_pdf = profile_wrap_pdf(&book_path, PdfPageProfile::Draft2Digital);
    let bookbite_pdf = profile_wrap_pdf(&book_path, PdfPageProfile::Bookbite);
    let d2d_bytes = fs::read(&d2d_pdf).unwrap();
    let bookbite_bytes = fs::read(&bookbite_pdf).unwrap();

    // A count change in one profile stales only that profile.
    save_profile_setup(
        &book_path,
        PdfPageProfile::Draft2Digital,
        &profile_input("321", "3.175", "3.0", "19.05"),
    )
    .unwrap();
    assert_eq!(
        profile_panel_state(&book_path, PdfPageProfile::Draft2Digital)
            .unwrap()
            .export_state,
        "out_of_date"
    );
    assert_eq!(
        profile_panel_state(&book_path, PdfPageProfile::Bookbite)
            .unwrap()
            .export_state,
        "current"
    );
    assert_eq!(fs::read(&bookbite_pdf).unwrap(), bookbite_bytes);

    // Restoring the count makes the untouched artifact current again.
    save_profile_setup(&book_path, PdfPageProfile::Draft2Digital, &d2d_input).unwrap();
    assert_eq!(
        profile_panel_state(&book_path, PdfPageProfile::Draft2Digital)
            .unwrap()
            .export_state,
        "current"
    );

    // A missing profile artifact is reported as missing, not silently current.
    fs::remove_file(&d2d_pdf).unwrap();
    assert_eq!(
        profile_panel_state(&book_path, PdfPageProfile::Draft2Digital)
            .unwrap()
            .export_state,
        "missing"
    );
    assert_eq!(
        profile_panel_state(&book_path, PdfPageProfile::Bookbite)
            .unwrap()
            .export_state,
        "current"
    );
    export_profile_wrap(&workflow, &book_path, PdfPageProfile::Draft2Digital, 320).unwrap();
    assert_eq!(fs::read(&d2d_pdf).unwrap().len(), d2d_bytes.len());

    // The EPUB view still offers the legacy wrap export, independent of the profiles.
    let epub = export_wrap(&workflow, &book_path, 300).unwrap();
    assert_eq!(epub.export_state, "current");
    let legacy_pdf = cover_root(&book_path).join("exports").join("wrap.pdf");
    assert!(legacy_pdf.is_file(), "legacy EPUB wrap export missing");
    validate_pdf(&legacy_pdf);
    let epub_state = panel_state(&book_path).unwrap();
    assert_eq!(
        epub_state.last_export.as_ref().unwrap().path,
        legacy_pdf.display().to_string(),
        "the EPUB view must expose the legacy export path"
    );
    assert_eq!(epub_state.export_state, "current");
    // Both profile artifacts survive the legacy export.
    assert_eq!(fs::read(&bookbite_pdf).unwrap(), bookbite_bytes);
    assert_eq!(
        profile_panel_state(&book_path, PdfPageProfile::Bookbite)
            .unwrap()
            .export_state,
        "current"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn a_profile_wrap_with_the_wrong_trim_is_refused_without_a_write() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "output-bad-trim");
    create_template(&book_path).unwrap();

    let mut config = load_cover_config(&book_path).unwrap().expect("starter config");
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
            last_export: None,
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
