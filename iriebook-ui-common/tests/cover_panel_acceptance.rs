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

use iriebook::utilities::cover_effective::{
    EffectiveEbookCover, LegacyProfileArtwork,
};
use iriebook::resource_access::cover_store::{cover_root, ensure_cover_store, save_cover_config};
use iriebook_ui_common::cover_panel::{
    adopt_front, export_wrap, preview_front, preview_wrap, production_workflow,
    save_setup, CoverSetupInput,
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

fn book(root: &Path, name: &str) -> PathBuf {
    let folder = root.join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("manuscript.md"), "# One\n\nFirst.\n\n# Two\n\nSecond.\n").unwrap();
    fs::write(folder.join("metadata.yaml"),
        "title: Synthetic cover title\nauthor: Cover Acceptance\nlanguage: ro\n").unwrap();
    let legacy = fs::read(Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/legacy-cover.jpg")).unwrap();
    fs::write(folder.join("cover.jpg"), legacy).unwrap();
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

fn png_size(path: &Path) -> (u32, u32) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
        "the front preview must be a PNG");
    (u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
     u32::from_be_bytes(bytes[20..24].try_into().unwrap()))
}

fn validate_pdf(path: &Path) {
    let output = std::process::Command::new("designcraft-cli")
        .args(["validate-pdf", &path.to_string_lossy(), "--standard", "x4"])
        .output()
        .expect("designcraft-cli must run");
    assert!(output.status.success(), "validate-pdf failed: {}",
        String::from_utf8_lossy(&output.stderr));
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
    assert!(template.is_file(), "fixture template missing: {}", template.display());

    let workflow = production_workflow();
    let legacy = cover_bytes(&book_path);

    let state = save_setup(&book_path, &input(Some(&template), "19.05", "5.0")).unwrap();
    assert_eq!(state.export_state, "never_exported");
    assert_eq!(state.effective_cover, EffectiveEbookCover::BookRoot);
    assert_eq!(state.legacy_profile_artwork, LegacyProfileArtwork::Absent);
    assert_eq!(cover_bytes(&book_path), legacy, "setup must not touch the cover");

    let preview = preview_front(&workflow, &book_path).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));
    assert!(Path::new(&preview.path).is_file());
    assert_eq!(cover_bytes(&book_path), legacy, "preview must not adopt");

    let manager = Arc::new(Mutex::new(BookUIManager::new(true)));
    let adopted = adopt_front(&workflow, &manager, &book_path).unwrap();
    assert_eq!(adopted.effective_cover, EffectiveEbookCover::BookRoot);
    let adopted_bytes = cover_bytes(&book_path);
    assert_ne!(adopted_bytes, legacy, "adoption must change cover.jpg");
    assert_eq!(&adopted_bytes[..2], &[0xFF, 0xD8], "the adopted cover must be a JPEG");

    let wrap = preview_wrap(&workflow, &book_path, 320).unwrap();
    assert!(Path::new(&wrap.path).is_file(), "wrap preview PDF missing");
    assert_eq!(cover_bytes(&book_path), adopted_bytes, "wrap preview must not adopt");

    let exported = export_wrap(&workflow, &book_path, 320).unwrap();
    assert_eq!(exported.export_state, "current");
    let pdf = book_path.parent().unwrap().join(".iriebook/covers/exports/wrap.pdf");
    assert!(pdf.is_file(), "exported wrap missing");
    assert_eq!(cover_bytes(&book_path), adopted_bytes, "export must not adopt");
    validate_pdf(&pdf);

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
    assert!(template.is_file(), "fixture template missing: {}", template.display());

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
    assert_eq!(cover_bytes(&book_path), legacy, "a refused export must not adopt");
    assert!(!book_path.parent().unwrap()
        .join(".iriebook/covers/exports/wrap.pdf").exists());
}

#[test]
#[ignore = "requires designcraft-cli and COVER_FIXTURE_DIR fixtures"]
fn print_only_overset_keeps_a_valid_front_and_refuses_the_wrap() {
    let root = tempfile::tempdir().unwrap();
    let book_path = book(root.path(), "overset");
    let template = fixture_dir().join("OVERSET.designcraft");
    assert!(template.is_file(), "fixture template missing: {}", template.display());

    let workflow = production_workflow();
    let legacy = cover_bytes(&book_path);
    save_setup(&book_path, &input(Some(&template), "19.05", "5.0")).unwrap();

    // The back blurb oversets, but the ebook front is a valid, decodable 864x1296 crop.
    let preview = preview_front(&workflow, &book_path).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));
    assert_eq!(png_size(Path::new(&preview.path)), (864, 1296));
    assert_eq!(cover_bytes(&book_path), legacy, "a print-only overset must not adopt");

    let failure = export_wrap(&workflow, &book_path, 320)
        .expect_err("overset must refuse the wrap export");
    assert_eq!(failure.code, "overset", "{}", failure.message);
    assert!(!book_path.parent().unwrap()
        .join(".iriebook/covers/exports/wrap.pdf").exists());
    assert_eq!(cover_bytes(&book_path), legacy);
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
        assert!(ignore.contains(rule), ".gitignore must ignore {rule}: {ignore}");
    }
    assert!(cover.join(".write.lock").exists(), "the writer lock must exist after first use");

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

    let leftovers: Vec<_> = fs::read_dir(&cover).unwrap().filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".tmp-"))
        .collect();
    assert!(leftovers.is_empty(), "atomic writes must not leave {leftovers:?}");
}
