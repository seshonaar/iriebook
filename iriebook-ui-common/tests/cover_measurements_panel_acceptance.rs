//! Independent UI-common acceptance for the cover measurement sidecar link seam.
//!
//! Drives real `CoverWorkflow` exports through the UI-common panel functions
//! with `designcraft-cli`, synthetic artwork/metadata, and real filesystem
//! state. Verifies legacy and profile sidecars become linked only when their
//! files exist and are removed from the panel view when missing.

#![cfg(unix)]

use image::{Rgb, RgbImage};
use iriebook::resource_access::designcraft::DesignCraftCli;
use iriebook::resource_access::designcraft::DesignCraftInspector;
use iriebook::utilities::types::PdfPageProfile;
use iriebook_ui_common::cover_panel::{
    CoverSetupInput, associate_design, export_profile_wrap, export_wrap, panel_state,
    production_workflow, profile_panel_state, save_profile_setup,
};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn starter_template() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../iriebook/resources/cover-starter.designcraft")
}

fn write_front_artwork(book_dir: &Path) {
    let image = RgbImage::from_fn(900, 1350, |x, y| {
        Rgb([
            25u8.wrapping_add((x / 12) as u8),
            45u8.wrapping_add((y / 12) as u8),
            110u8,
        ])
    });
    image.save(book_dir.join("cover-art.jpg")).unwrap();
}

fn profile_input() -> CoverSetupInput {
    CoverSetupInput {
        binding: "perfect_bound".into(),
        printer: "Synthetic printer".into(),
        interior_paper: "Cream 80".into(),
        cover_stock: "Matte 300".into(),
        cover_finish: "Matte".into(),
        trim_width_mm: "152.4".into(),
        trim_height_mm: "228.6".into(),
        bleed_mm: "3.0".into(),
        fold_safety_mm: "0.0".into(),
        minimum_spine_lettering_mm: "0.0".into(),
        spine_mode: "given".into(),
        spine_width_mm: "19.05".into(),
        thickness_per_page_mm: String::new(),
        leaf_caliper_mm: String::new(),
        allowance_mm: String::new(),
        page_count: Some("320".into()),
        use_front_artwork_on_wrap: false,
    }
}

fn setup_book() -> (TempDir, PathBuf, PathBuf) {
    let cli = DesignCraftCli::from_path();
    let version = cli.executable_version().unwrap();
    assert!(
        version.major > 0 || (version.major == 0 && version.minor >= 23),
        "acceptance requires designcraft-cli 0.23.0 or newer, found {version}"
    );
    let temp = TempDir::new().unwrap();
    let workspace = temp.path().join("workspace");
    let folder = temp.path().join("synthetic-book");
    fs::create_dir_all(workspace.join("designs")).unwrap();
    fs::create_dir_all(&folder).unwrap();
    fs::copy(
        starter_template(),
        workspace.join("designs/synthetic-wrap.designcraft"),
    )
    .unwrap();
    fs::write(
        folder.join("manuscript.md"),
        "# Synthetic Book\n\nOne short paragraph.\n",
    )
    .unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "title: Synthetic Cover Title\nauthor: Synthetic Author\nlanguage: en\n",
    )
    .unwrap();
    write_front_artwork(&folder);
    let book = folder.join("manuscript.md");
    (temp, workspace, book)
}

fn sidecar_path(book: &Path, profile: Option<PdfPageProfile>) -> PathBuf {
    let exports = book.parent().unwrap().join(".iriebook/covers/exports");
    match profile {
        Some(profile) => exports
            .join(profile.path_key())
            .join("wrap-measurements.txt"),
        None => exports.join("wrap-measurements.txt"),
    }
}

fn assert_linked(panel: &iriebook_ui_common::cover_panel::CoverPanelState, expected_path: &Path) {
    let last = panel
        .last_export
        .as_ref()
        .expect("panel must expose the last export");
    assert_eq!(
        last.measurements_path.as_deref(),
        Some(expected_path.to_str().unwrap()),
        "measurements link must point to the exported sidecar"
    );
    assert!(expected_path.is_file());
    let text = fs::read_to_string(expected_path).unwrap();
    assert!(text.starts_with("IrieBook cover wrap measurements\n"));
}

#[test]
fn panel_links_measurement_sidecars_only_when_present_for_legacy_and_profiles() {
    let (_temp, workspace, book) = setup_book();
    let workflow = production_workflow(&workspace);
    associate_design(&workflow, &book, "synthetic-wrap").unwrap();

    let initial = panel_state(&book, &workspace).unwrap();
    assert!(initial.last_export.is_none());
    assert_eq!(initial.export_state, "never_exported");

    // Legacy export creates and immediately links its sidecar.
    let legacy = export_wrap(&workflow, &book, 320).unwrap();
    assert!(legacy.printed_edges_error.is_none());
    let legacy_sidecar = sidecar_path(&book, None);
    assert_linked(&legacy.panel, &legacy_sidecar);
    assert_eq!(legacy.panel.export_state, "current");
    let legacy_pdf = legacy.panel.last_export.as_ref().unwrap().path.clone();
    assert!(Path::new(&legacy_pdf).is_file());
    assert_eq!(
        legacy_sidecar,
        book.parent()
            .unwrap()
            .join(".iriebook/covers/exports/wrap-measurements.txt")
    );

    // Removing the sidecar makes the panel omit the measurements path while the
    // PDF export itself remains linked and current.
    fs::remove_file(&legacy_sidecar).unwrap();
    let missing_sidecar = panel_state(&book, &workspace).unwrap();
    let legacy_view = missing_sidecar.last_export.as_ref().unwrap();
    assert_eq!(legacy_view.path, legacy_pdf);
    assert_eq!(legacy_view.measurements_path, None);
    assert_eq!(missing_sidecar.export_state, "current");

    // Prepare the Bookbite profile and export it independently of legacy.
    let profile = PdfPageProfile::Bookbite;
    save_profile_setup(&book, &workspace, profile, &profile_input()).unwrap();
    let before_profile = profile_panel_state(&book, &workspace, profile).unwrap();
    assert!(before_profile.last_export.is_none());

    let profile_export = export_profile_wrap(&workflow, &book, profile, 320).unwrap();
    assert!(profile_export.printed_edges_error.is_none());
    let profile_sidecar = sidecar_path(&book, Some(profile));
    assert_linked(&profile_export.panel, &profile_sidecar);
    assert_eq!(profile_export.panel.export_state, "current");
    assert_eq!(
        profile_sidecar,
        book.parent()
            .unwrap()
            .join(".iriebook/covers/exports/bookbite/wrap-measurements.txt")
    );
    assert!(Path::new(&profile_export.panel.last_export.as_ref().unwrap().path).is_file());
    // Profile export did not recreate or cross-link the removed legacy sidecar.
    assert!(!legacy_sidecar.exists());
    let after_profile_legacy = panel_state(&book, &workspace).unwrap();
    assert_eq!(
        after_profile_legacy
            .last_export
            .as_ref()
            .unwrap()
            .measurements_path,
        None
    );

    // Changing setup makes the recorded export out of date but leaves the old
    // sidecar beside the old PDF, so the panel keeps linking it until replaced.
    let mut changed = profile_input();
    changed.page_count = Some("321".into());
    save_profile_setup(&book, &workspace, profile, &changed).unwrap();
    let stale = profile_panel_state(&book, &workspace, profile).unwrap();
    assert_eq!(stale.export_state, "out_of_date");
    assert_linked(&stale, &profile_sidecar);

    // The next successful export replaces both the old sidecar and receipt.
    let replacement = export_profile_wrap(&workflow, &book, profile, 321).unwrap();
    assert_linked(&replacement.panel, &profile_sidecar);
    assert_eq!(replacement.panel.export_state, "current");
    assert!(
        fs::read_to_string(&profile_sidecar)
            .unwrap()
            .contains("Final interior page count: 321")
    );

    // Removing the sidecar makes the last export's link disappear too.
    fs::remove_file(&profile_sidecar).unwrap();
    let profile_missing_sidecar = profile_panel_state(&book, &workspace, profile).unwrap();
    assert_eq!(
        profile_missing_sidecar
            .last_export
            .as_ref()
            .unwrap()
            .measurements_path,
        None
    );
    // Legacy remains unlinked/missing sidecar and unaffected by profile changes.
    let legacy_unaffected = panel_state(&book, &workspace).unwrap();
    assert_eq!(
        legacy_unaffected
            .last_export
            .as_ref()
            .unwrap()
            .measurements_path,
        None
    );
}
