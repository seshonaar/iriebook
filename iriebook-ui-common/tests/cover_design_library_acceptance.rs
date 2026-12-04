//! Acceptance for the workspace cover design library: classes A and F.
//!
//! Promoted against the live ui-common seam. Class S (slots/artwork) stays in
//! the draft until the slot slice lands. These rows deliberately do not create
//! book artwork files: raw-artwork naming is still being decided.
//!
//! Fixtures come from `scripts/designcraft-design-library-fixture.py`
//! (`COVER_DESIGN_FIXTURE_DIR`, default `/tmp/opencode/dc-designs`). The suite
//! needs the real `designcraft-cli` except where a row is explicitly CLI-free.
//!
//! Run:
//! ```text
//! COVER_DESIGN_FIXTURE_DIR=/tmp/opencode/dc-designs \
//!   cargo test -p iriebook-ui-common --test cover_design_library_acceptance \
//!   -- --ignored --test-threads=1
//! ```

use iriebook::engines::print_cover::calculate_paperback_wrap;
use iriebook::managers::cover_workflow::CoverWorkflow;
use iriebook::utilities::hash::sha256_hex_bytes;
use iriebook::utilities::print_cover::{Bleed, PaperbackBinding, PaperbackWrapSpec, SpineWidth};
use iriebook::utilities::types::PdfPageProfile;
use iriebook_ui_common::cover_composition::{production_workflow, workflow_with_executable};
use iriebook_ui_common::cover_designs_panel::{
    CoverDesignsState, create_design, delete_design, designs_state, duplicate_design,
    open_design_path, rename_design,
};
use iriebook_ui_common::cover_panel::{
    CoverPanelFailure, CoverPanelState, CoverSetupInput, adopt_approved_front, associate_design,
    export_profile_wrap, export_wrap, panel_state, preview_front, preview_wrap,
    profile_panel_state, save_profile_setup, save_setup,
};
use iriebook_ui_common::managers::book_ui::BookUIManager;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

fn fixture_dir() -> PathBuf {
    std::env::var("COVER_DESIGN_FIXTURE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/opencode/dc-designs"))
}

fn fixture(name: &str) -> PathBuf {
    fixture_dir().join(name)
}

/// Workflow construction is isolated here: the pinned seam names
/// `CoverWorkflow::new(..., workspace)`, while the composition helper's
/// workspace argument is an implementation detail. At promotion this one
/// function is aligned to the committed shape (composition helper or explicit
/// `CoverWorkflow::new` with the real adapter ports).
fn workflow_for(workspace: &Path) -> CoverWorkflow {
    production_workflow(workspace)
}



fn design_path(workspace: &Path, name: &str) -> PathBuf {
    workspace
        .join("designs")
        .join(format!("{name}.designcraft"))
}

fn install_design(workspace: &Path, fixture_name: &str) -> String {
    fs::create_dir_all(workspace.join("designs")).unwrap();
    fs::copy(
        fixture(&format!("{fixture_name}.designcraft")),
        design_path(workspace, fixture_name),
    )
    .unwrap();
    fixture_name.to_string()
}

fn sha_file(path: &Path) -> String {
    sha256_hex_bytes(&fs::read(path).unwrap())
}

/// The raw front artwork uses the production-owner-confirmed name.
fn give_front_art(folder: &Path) {
    fs::copy(fixture("book-front.jpg"), folder.join("cover-art.jpg")).unwrap();
}

fn book_folder(workspace: &Path, name: &str) -> PathBuf {
    let folder = workspace.join(name);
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
    folder
}

fn manuscript(folder: &Path) -> PathBuf {
    folder.join("manuscript.md")
}





fn base_input(page_count: &str) -> CoverSetupInput {
    CoverSetupInput {
        binding: "perfect_bound".into(),
        printer: "Synthetic printer".into(),
        interior_paper: "Cream 80".into(),
        cover_stock: "Matte 300".into(),
        cover_finish: "Matte".into(),
        trim_width_mm: "152.4".into(),
        trim_height_mm: "228.6".into(),
        bleed_mm: "3.175".into(),
        fold_safety_mm: "0.0".into(),
        minimum_spine_lettering_mm: "0.0".into(),
        spine_mode: "given".into(),
        spine_width_mm: "19.05".into(),
        thickness_per_page_mm: String::new(),
        leaf_caliper_mm: String::new(),
        allowance_mm: String::new(),
        page_count: Some(page_count.into()),
        use_front_artwork_on_wrap: false,
    }
}

fn profile_input(page_count: &str, bleed_mm: &str, spine_width_mm: &str) -> CoverSetupInput {
    let mut input = base_input(page_count);
    input.bleed_mm = bleed_mm.into();
    input.spine_width_mm = spine_width_mm.into();
    input
}

fn assert_code<T>(result: Result<T, CoverPanelFailure>, code: &str) {
    let failure = result.err().expect("expected a refusal");
    assert_eq!(failure.code, code, "{}", failure.message);
}

fn design_of(state: &CoverPanelState) -> &iriebook_ui_common::cover_panel::CoverDesignView {
    state.design.as_ref().expect("panel must carry a design")
}

fn design_row<'a>(
    state: &'a CoverDesignsState,
    name: &str,
) -> &'a iriebook_ui_common::cover_designs_panel::CoverDesignRow {
    state
        .designs
        .iter()
        .find(|row| row.name == name)
        .unwrap_or_else(|| {
            panic!(
                "design {name} missing from {:?}",
                state.designs.iter().map(|r| &r.name).collect::<Vec<_>>()
            )
        })
}









fn validate_pdf(path: &Path) {
    let output = Command::new("designcraft-cli")
        .args(["validate-pdf", &path.to_string_lossy(), "--standard", "x1a"])
        .output()
        .expect("designcraft-cli must run");
    assert!(
        output.status.success(),
        "validate-pdf failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let start = stdout.find('{').expect("validate-pdf JSON");
    let end = stdout.rfind('}').expect("validate-pdf JSON");
    let value: serde_json::Value = serde_json::from_str(&stdout[start..=end]).unwrap();
    assert_eq!(value["valid"], true, "PDF/X-1a validation failed: {value}");
}

fn pdf_media_size(path: &Path) -> (f64, f64) {
    let output = Command::new("pdfinfo")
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



fn no_design_copied_under_book(folder: &Path) {
    let mut stack = vec![folder.to_path_buf()];
    while let Some(directory) = stack.pop() {
        for entry in fs::read_dir(&directory).unwrap().filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                assert!(
                    path.extension().and_then(|ext| ext.to_str()) != Some("designcraft"),
                    "a design must not be copied under the book: {}",
                    path.display()
                );
            }
        }
    }
}

// ---- A. Library and workspace ------------------------------------------------


fn assert_used_by(
    row: &iriebook_ui_common::cover_designs_panel::CoverDesignRow,
    expected: &[&str],
) {
    let mut actual = row.used_by.clone();
    actual.sort();
    let mut expected: Vec<String> = expected.iter().map(|name| name.to_string()).collect();
    expected.sort();
    assert_eq!(actual, expected, "used_by for {}", row.name);
}

fn associated_workspace() -> (tempfile::TempDir, PathBuf, String, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().to_path_buf();
    let name = install_design(&workspace, "BOTH_SLOTS");
    let folder = book_folder(&workspace, "book-a");
    give_front_art(&folder);
    let workflow = workflow_for(workspace.as_path());
    associate_design(&workflow, &manuscript(&folder), &name).unwrap();
    (root, workspace, name, folder)
}

fn edit_design(workspace: &Path, name: &str) -> String {
    // Replace the associated design with another valid design (different bytes,
    // same two-slot contract).
    fs::copy(
        fixture("CROP_MARKERS.designcraft"),
        design_path(workspace, name),
    )
    .unwrap();
    sha_file(&design_path(workspace, name))
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn l0_a_book_without_a_design_reports_no_design() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    install_design(workspace, "BOTH_SLOTS");
    let folder = book_folder(workspace, "book-a");
    let workflow = workflow_for(workspace);

    let panel = panel_state(&manuscript(&folder), workspace);
    match panel {
        Ok(state) => assert!(state.design.is_none(), "a fresh book has chosen no design"),
        Err(failure) => assert_eq!(failure.code, "no_design", "{}", failure.message),
    }
    assert_code(preview_front(&workflow, &manuscript(&folder)), "no_design");
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn l1_association_by_explicit_workspace_name_is_shared_and_not_copied() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let name = install_design(workspace, "BOTH_SLOTS");
    let digest = sha_file(&design_path(workspace, &name));
    let workflow = workflow_for(workspace);

    let book_a = book_folder(workspace, "book-a");
    let book_b = book_folder(workspace, "book-b");
    give_front_art(&book_a);
    give_front_art(&book_b);

    let state_a = associate_design(&workflow, &manuscript(&book_a), &name).unwrap();
    let state_b = associate_design(&workflow, &manuscript(&book_b), &name).unwrap();
    for (folder, state) in [(&book_a, &state_a), (&book_b, &state_b)] {
        let design = design_of(state);
        assert_eq!(design.name, name);
        assert!(design.present);
        assert!(!design.stale);
        assert_eq!(design.sha256, digest);
        assert_eq!(design.current_sha256, digest);
        assert_eq!(design.problem, None);
        no_design_copied_under_book(folder);
    }

    for folder in [&book_a, &book_b] {
        let preview = preview_front(&workflow, &manuscript(folder)).unwrap();
        assert_eq!((preview.width_px, preview.height_px), (864, 1296));
        assert_eq!(preview.design_sha256, digest);
    }

    let designs = designs_state(workspace).unwrap();
    let row = design_row(&designs, &name);
    assert_eq!(row.sha256, digest);
    assert_used_by(row, &["book-a", "book-b"]);
    assert_eq!(row.problem, None);
    assert!(
        row.thumbnail_path
            .as_ref()
            .is_some_and(|path| Path::new(path).is_file())
    );
    assert_eq!(
        open_design_path(workspace, &name).unwrap(),
        design_path(workspace, &name)
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn l2a_lone_book_workspace_is_the_book_folder() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("lone");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("manuscript.md"), "# One\n\nFirst.\n").unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "title: Synthetic cover title\nauthor: Cover Acceptance\nlanguage: ro\n",
    )
    .unwrap();

    give_front_art(&folder);

    // The lone book's workspace is its own folder, so designs/ sits beside it.
    let name = install_design(&folder, "BOTH_SLOTS");
    let workflow = workflow_for(folder.as_path());
    let state = associate_design(&workflow, &manuscript(&folder), &name).unwrap();
    assert!(design_of(&state).present);
    let preview = preview_front(&workflow, &manuscript(&folder)).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn l2b_nested_book_without_its_workspace_reports_missing_design() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let name = install_design(workspace, "BOTH_SLOTS");
    let folder = book_folder(workspace, "series/book-a");
    let workflow = workflow_for(workspace);
    associate_design(&workflow, &manuscript(&folder), &name).unwrap();

    // Usage is reported relative to the workspace, including nested books.
    let designs = designs_state(workspace).unwrap();
    assert_used_by(design_row(&designs, &name), &["series/book-a"]);

    // Passing only the nested book folder must not walk to the real workspace.
    let panel = panel_state(&manuscript(&folder), folder.as_path());
    match panel {
        Ok(state) => {
            let design = design_of(&state);
            assert!(
                !design.present,
                "the design must not be guessed from ancestors"
            );
            assert!(design.problem.is_some(), "a repair hint is required");
        }
        Err(failure) => assert_eq!(failure.code, "missing_design", "{}", failure.message),
    }

    let nested_workflow = workflow_for(folder.as_path());
    assert_code(
        preview_front(&nested_workflow, &manuscript(&folder)),
        "missing_design",
    );
}

#[test]
#[ignore = "no DesignCraft required"]
fn l3_library_names_are_unique() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let first = create_design(workspace, "irie").unwrap();
    let digest = design_row(&first, "irie").sha256.clone();
    assert!(design_path(workspace, "irie").is_file());

    assert_code(create_design(workspace, "irie"), "design_exists");
    assert_eq!(
        sha_file(&design_path(workspace, "irie")),
        digest,
        "a refused create must not rewrite the design"
    );

    let second = duplicate_design(workspace, "irie", "noir").unwrap();
    assert_eq!(design_row(&second, "noir").name, "noir");
    assert_code(
        duplicate_design(workspace, "irie", "noir"),
        "design_exists",
    );
    assert_code(
        rename_design(workspace, "irie", "noir"),
        "design_exists",
    );
    assert_eq!(sha_file(&design_path(workspace, "irie")), digest);
}

#[test]
#[ignore = "usage walk needs book configs, not DesignCraft"]
fn l4_rename_and_delete_guarded_while_a_book_names_the_design() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let name = install_design(workspace, "BOTH_SLOTS");
    duplicate_design(workspace, &name, "spare").unwrap();
    let folder = book_folder(workspace, "book-a");
    let workflow = workflow_for(workspace);
    associate_design(&workflow, &manuscript(&folder), &name).unwrap();

    assert_code(
        rename_design(workspace, &name, "renamed"),
        "design_in_use",
    );
    assert_code(delete_design(workspace, &name), "design_in_use");
    assert!(design_path(workspace, &name).is_file());

    // Move the book to the spare design, then the guard releases.
    associate_design(&workflow, &manuscript(&folder), "spare").unwrap();
    let renamed = rename_design(workspace, &name, "renamed").unwrap();
    assert!(design_row(&renamed, "renamed").used_by.is_empty());
    assert_code(delete_design(workspace, "spare"), "design_in_use");
    delete_design(workspace, "renamed").unwrap();
    assert!(!design_path(workspace, "renamed").exists());
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn l5_atomic_writes_and_the_workspace_design_wins_over_a_stale_book_template() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let name = install_design(workspace, "BOTH_SLOTS");
    let digest = sha_file(&design_path(workspace, &name));
    let folder = book_folder(workspace, "book-a");
    give_front_art(&folder);

    // A stale book-local template from the retired flow must never be read.
    fs::create_dir_all(folder.join(".iriebook/covers")).unwrap();
    fs::copy(
        fixture("NO_SLOTS.designcraft"),
        folder.join(".iriebook/covers/template.designcraft"),
    )
    .unwrap();

    let workflow = workflow_for(workspace);
    associate_design(&workflow, &manuscript(&folder), &name).unwrap();
    let preview = preview_front(&workflow, &manuscript(&folder)).unwrap();
    assert_eq!(
        preview.design_sha256, digest,
        "the workspace design, not the stale book template, must be used"
    );
    assert_eq!(
        sha_file(&design_path(workspace, &name)),
        digest,
        "the preview digest must match the design bytes"
    );

    // No staging leftovers in the library.
    for entry in fs::read_dir(workspace.join("designs"))
        .unwrap()
        .filter_map(Result::ok)
    {
        let file = entry.file_name().to_string_lossy().to_string();
        assert!(
            !file.contains(".stage") && !file.contains(".tmp"),
            "library write left a staging file: {file}"
        );
    }
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn l6_missing_design_fails_loudly_and_never_falls_back() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let name = install_design(workspace, "BOTH_SLOTS");
    // A fallback candidate that must not be chosen.
    fs::copy(
        fixture("CROP_MARKERS.designcraft"),
        design_path(workspace, "fallback"),
    )
    .unwrap();
    let folder = book_folder(workspace, "book-a");
    let workflow = workflow_for(workspace);
    associate_design(&workflow, &manuscript(&folder), &name).unwrap();

    fs::remove_file(design_path(workspace, &name)).unwrap();
    let panel = panel_state(&manuscript(&folder), workspace);
    match panel {
        Ok(state) => {
            let design = design_of(&state);
            assert!(!design.present);
            assert!(design.problem.is_some(), "a repair hint is required");
        }
        Err(failure) => assert_eq!(failure.code, "missing_design", "{}", failure.message),
    }
    assert_code(
        preview_front(&workflow, &manuscript(&folder)),
        "missing_design",
    );
    assert!(
        !folder.join(".iriebook/covers/previews/front.png").exists(),
        "a missing design must not write a preview"
    );
}

#[test]
#[ignore = "usage walk needs book configs, not DesignCraft"]
fn l7_usage_scan_reports_the_naming_books_only() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let a = install_design(workspace, "BOTH_SLOTS");
    duplicate_design(workspace, &a, "other").unwrap();
    let workflow = workflow_for(workspace);
    for name in ["book-a", "book-b"] {
        let folder = book_folder(workspace, name);
            associate_design(&workflow, &manuscript(&folder), &a).unwrap();
    }
    let third = book_folder(workspace, "book-c");
    associate_design(&workflow, &manuscript(&third), "other").unwrap();
    // Not a book: no config.
    fs::create_dir_all(workspace.join("notes")).unwrap();

    let designs = designs_state(workspace).unwrap();
    assert_used_by(design_row(&designs, &a), &["book-a", "book-b"]);
    assert_used_by(design_row(&designs, "other"), &["book-c"]);
}

// ---- B. Slots and artwork ----------------------------------------------------



#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn f1_a_design_edit_stales_the_epub_preview() {
    let (_root, workspace, name, folder) = associated_workspace();
    let workspace = workspace.as_path();
    let workflow = workflow_for(workspace);
    let book = manuscript(&folder);

    let preview = preview_front(&workflow, &book).unwrap();
    let original = preview.design_sha256.clone();
    let state = panel_state(&book, workspace).unwrap();
    assert!(!state.preview_stale);
    assert_eq!(design_of(&state).sha256, original);

    let manager = Arc::new(Mutex::new(BookUIManager::new(true)));
    adopt_approved_front(
        &workflow,
        &manager,
        &book,
        &preview.content_sha256,
    )
    .unwrap();
    let adopted = panel_state(&book, workspace).unwrap();
    assert_eq!(
        design_of(&adopted).sha256,
        original,
        "adoption records the design used for the approved preview"
    );

    let edited = edit_design(&workspace, &name);
    let stale = panel_state(&book, workspace).unwrap();
    assert!(
        stale.preview_stale,
        "an edited design must stale the front preview"
    );
    assert!(design_of(&stale).stale);
    assert_eq!(design_of(&stale).sha256, original);
    assert_eq!(design_of(&stale).current_sha256, edited);

    let fresh = preview_front(&workflow, &book).unwrap();
    assert_eq!(fresh.design_sha256, edited);
    assert!(
        !panel_state(&book, workspace)
            .unwrap()
            .preview_stale
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn f2_a_design_edit_marks_both_profile_wraps_design_changed() {
    let (_root, workspace, name, folder) = associated_workspace();
    let workspace = workspace.as_path();
    let workflow = workflow_for(workspace);
    let book = manuscript(&folder);
    save_profile_setup(
        &book,
        workspace,
        PdfPageProfile::Draft2Digital,
        &profile_input("320", "3.175", "19.05"),
    )
    .unwrap();
    save_profile_setup(
        &book,
        workspace,
        PdfPageProfile::Bookbite,
        &profile_input("210", "4.0", "22.0"),
    )
    .unwrap();
    export_profile_wrap(&workflow, &book, PdfPageProfile::Draft2Digital, 320).unwrap();
    export_profile_wrap(&workflow, &book, PdfPageProfile::Bookbite, 210).unwrap();
    for profile in PdfPageProfile::ALL {
        assert_eq!(
            profile_panel_state(&book, workspace, profile)
                .unwrap()
                .export_state,
            "current"
        );
    }
    let d2d_pdf = folder.join(".iriebook/covers/exports/draft_2_digital/wrap.pdf");
    let bookbite_pdf = folder.join(".iriebook/covers/exports/bookbite/wrap.pdf");
    assert!(d2d_pdf.is_file() && bookbite_pdf.is_file());

    edit_design(&workspace, &name);
    for profile in PdfPageProfile::ALL {
        let state = profile_panel_state(&book, workspace, profile).unwrap();
        assert_eq!(
            state.export_state,
            "design_changed",
            "a digest change is distinct freshness: {}",
            profile.label()
        );
    }
    assert!(
        d2d_pdf.is_file() && bookbite_pdf.is_file(),
        "artifacts stay on disk"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn f3_re_rendering_refreshes_each_output_independently() {
    let (_root, workspace, name, folder) = associated_workspace();
    let workspace = workspace.as_path();
    let workflow = workflow_for(workspace);
    let book = manuscript(&folder);
    save_profile_setup(
        &book,
        workspace,
        PdfPageProfile::Draft2Digital,
        &profile_input("320", "3.175", "19.05"),
    )
    .unwrap();
    save_profile_setup(
        &book,
        workspace,
        PdfPageProfile::Bookbite,
        &profile_input("210", "4.0", "22.0"),
    )
    .unwrap();
    export_profile_wrap(&workflow, &book, PdfPageProfile::Draft2Digital, 320).unwrap();
    export_profile_wrap(&workflow, &book, PdfPageProfile::Bookbite, 210).unwrap();
    edit_design(&workspace, &name);

    export_profile_wrap(&workflow, &book, PdfPageProfile::Draft2Digital, 320).unwrap();
    assert_eq!(
        profile_panel_state(&book, workspace, PdfPageProfile::Draft2Digital)
            .unwrap()
            .export_state,
        "current"
    );
    assert_eq!(
        profile_panel_state(&book, workspace, PdfPageProfile::Bookbite)
            .unwrap()
            .export_state,
        "design_changed"
    );

    export_profile_wrap(&workflow, &book, PdfPageProfile::Bookbite, 210).unwrap();
    assert_eq!(
        profile_panel_state(&book, workspace, PdfPageProfile::Bookbite)
            .unwrap()
            .export_state,
        "current"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn f4_profile_isolation_and_pdfx1a_carry_forward() {
    let (_root, workspace, _name, folder) = associated_workspace();
    let workspace = workspace.as_path();
    let workflow = workflow_for(workspace);
    let book = manuscript(&folder);

    let d2d = save_profile_setup(
        &book,
        workspace,
        PdfPageProfile::Draft2Digital,
        &profile_input("320", "3.175", "19.05"),
    )
    .unwrap();
    assert_eq!(
        (
            d2d.setup.as_ref().unwrap().trim_width_mm,
            d2d.setup.as_ref().unwrap().trim_height_mm
        ),
        (139.7, 215.9)
    );
    let bookbite = save_profile_setup(
        &book,
        workspace,
        PdfPageProfile::Bookbite,
        &profile_input("210", "4.0", "22.0"),
    )
    .unwrap();
    assert_eq!(
        (
            bookbite.setup.as_ref().unwrap().trim_width_mm,
            bookbite.setup.as_ref().unwrap().trim_height_mm
        ),
        (148.0, 210.0)
    );

    export_profile_wrap(&workflow, &book, PdfPageProfile::Draft2Digital, 320).unwrap();
    export_profile_wrap(&workflow, &book, PdfPageProfile::Bookbite, 210).unwrap();
    let d2d_pdf = folder.join(".iriebook/covers/exports/draft_2_digital/wrap.pdf");
    let bookbite_pdf = folder.join(".iriebook/covers/exports/bookbite/wrap.pdf");
    validate_pdf(&d2d_pdf);
    validate_pdf(&bookbite_pdf);
    for (pdf, profile, bleed, spine) in [
        (&d2d_pdf, PdfPageProfile::Draft2Digital, 3.175, 19.05),
        (&bookbite_pdf, PdfPageProfile::Bookbite, 4.0, 22.0),
    ] {
        let (width, height) = pdf_media_size(pdf);
        let (expected_width, expected_height) = expected_media(profile, bleed, spine);
        assert!(
            (width - expected_width).abs() < 0.05,
            "{} width {width}",
            profile.label()
        );
        assert!(
            (height - expected_height).abs() < 0.05,
            "{} height {height}",
            profile.label()
        );
    }
    let d2d_bytes = fs::read(&d2d_pdf).unwrap();
    assert_ne!(d2d_bytes, fs::read(&bookbite_pdf).unwrap());
    assert_eq!(
        profile_panel_state(&book, workspace, PdfPageProfile::Draft2Digital)
            .unwrap()
            .setup
            .unwrap()
            .page_count,
        Some(320)
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn f5_metadata_and_settings_freshness_carry_forward() {
    let (_root, workspace, _name, folder) = associated_workspace();
    let workspace = workspace.as_path();
    let workflow = workflow_for(workspace);
    let book = manuscript(&folder);
    let cover_yaml = folder.join("cover.yaml");
    let state = || {
        panel_state(&book, workspace)
            .unwrap()
            .export_state
    };

    fs::write(&cover_yaml, "Tagline: Night\n").unwrap();
    save_setup(&book, workspace, &base_input("320")).unwrap();
    export_wrap(&workflow, &book, 320).unwrap();
    assert_eq!(state(), "current");

    fs::write(&cover_yaml, "Tagline: Dusk\n").unwrap();
    assert_eq!(
        state(),
        "out_of_date",
        "a cover.yaml edit must stale the export"
    );
    export_wrap(&workflow, &book, 320).unwrap();
    assert_eq!(state(), "current");

    save_setup(&book, workspace, &base_input("321")).unwrap();
    assert_eq!(
        state(),
        "out_of_date",
        "a page-count change must stale the export"
    );
    save_setup(&book, workspace, &base_input("320")).unwrap();
    assert_eq!(state(), "current");

    let mut bleed = base_input("320");
    bleed.bleed_mm = "4.0".into();
    save_setup(&book, workspace, &bleed).unwrap();
    assert_eq!(
        state(),
        "out_of_date",
        "a bleed change must stale the export"
    );
    let mut restore = base_input("320");
    restore.bleed_mm = "3.175".into();
    save_setup(&book, workspace, &restore).unwrap();
    assert_eq!(state(), "current");

    fs::remove_file(folder.join(".iriebook/covers/exports/wrap.pdf")).unwrap();
    assert_eq!(state(), "missing");
    export_wrap(&workflow, &book, 320).unwrap();
    assert_eq!(state(), "current");
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn f6_one_design_edit_reaches_every_naming_book() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let name = install_design(workspace, "BOTH_SLOTS");
    let workflow = workflow_for(workspace);
    let mut books = Vec::new();
    for label in ["book-a", "book-b"] {
        let folder = book_folder(workspace, label);
        give_front_art(&folder);
        associate_design(&workflow, &manuscript(&folder), &name).unwrap();
        preview_front(&workflow, &manuscript(&folder)).unwrap();
        books.push(manuscript(&folder));
    }

    edit_design(workspace, &name);
    for book in &books {
        assert!(
            panel_state(book, workspace)
                .unwrap()
                .preview_stale
        );
    }

    preview_front(&workflow, &books[0]).unwrap();
    assert!(
        !panel_state(&books[0], workspace)
            .unwrap()
            .preview_stale
    );
    assert!(
        panel_state(&books[1], workspace)
            .unwrap()
            .preview_stale,
        "re-rendering one book must not refresh another"
    );

    let designs = designs_state(workspace).unwrap();
    assert_used_by(design_row(&designs, &name), &["book-a", "book-b"]);
}

// ---- S. Slots and artwork ----------------------------------------------------

fn workflow_without_cli(workspace: &Path, executable: &Path) -> CoverWorkflow {
    workflow_with_executable(workspace, executable)
}

/// Copies the book's full-page picture fixture. `cover-wrap.jpg` is the wrap artwork.
fn give_wrap_art(folder: &Path) {
    fs::copy(fixture("book-wrap.jpg"), folder.join("cover-wrap.jpg")).unwrap();
}

fn sample_rgb(path: &Path, x: u32, y: u32) -> (u8, u8, u8) {
    let output = Command::new("magick")
        .arg(path)
        .args(["-crop", &format!("1x1+{x}+{y}"), "-depth", "8", "txt:-"])
        .output()
        .expect("magick must run");
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().last().expect("magick pixel line");
    let start = line.find('(').expect("pixel tuple") + 1;
    let end = line[start..].find(')').expect("pixel tuple") + start;
    let channels: Vec<u8> = line[start..end]
        .split(',')
        .take(3)
        .map(|value| value.trim().parse().expect("channel"))
        .collect();
    (channels[0], channels[1], channels[2])
}

fn approx(actual: (u8, u8, u8), expected: (u8, u8, u8), tolerance: u8) -> bool {
    actual.0.abs_diff(expected.0) <= tolerance
        && actual.1.abs_diff(expected.1) <= tolerance
        && actual.2.abs_diff(expected.2) <= tolerance
}

/// True when the grid inside the rectangle hits `colour` within tolerance.
fn closer_to(actual: (u8, u8, u8), target: (u8, u8, u8), other: (u8, u8, u8)) -> bool {
    let distance = |a: (u8, u8, u8), b: (u8, u8, u8)| {
        let d = |x: u8, y: u8| (f64::from(x) - f64::from(y)).powi(2);
        (d(a.0, b.0) + d(a.1, b.1) + d(a.2, b.2)).sqrt()
    };
    distance(actual, target) < distance(actual, other)
}

fn region_has(
    path: &Path,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    colour: (u8, u8, u8),
    tolerance: u8,
) -> bool {
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            if approx(sample_rgb(path, x, y), colour, tolerance) {
                return true;
            }
            x += ((x1 - x0) / 6).max(1);
        }
        y += ((y1 - y0) / 6).max(1);
    }
    false
}

fn rasterize(pdf: &Path, prefix: &Path) -> PathBuf {
    let output = Command::new("pdftoppm")
        .args(["-png", "-r", "72", "-singlefile"])
        .arg(pdf)
        .arg(prefix)
        .output()
        .expect("pdftoppm must run");
    assert!(
        output.status.success(),
        "pdftoppm failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    prefix.with_extension("png")
}

fn config_path(folder: &Path) -> PathBuf {
    folder.join(".iriebook/covers/config.json")
}

fn assert_association_refused(fixture_name: &str) {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let name = install_design(workspace, fixture_name);
    let folder = book_folder(workspace, "book-a");
    give_front_art(&folder);
    give_wrap_art(&folder);
    let workflow = workflow_for(workspace);
    assert_code(
        associate_design(&workflow, &manuscript(&folder), &name),
        "invalid_design",
    );
    assert!(
        !config_path(&folder).exists(),
        "a failed association must not be persisted"
    );
}


#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn s1a_missing_slots_are_refused_at_association() {
    assert_association_refused("NO_WRAP");
    assert_association_refused("NO_FRONT");
    assert_association_refused("NO_SLOTS");
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn s1b_misplaced_front_slots_are_refused_at_association() {
    assert_association_refused("FRONT_IN_BACK");
    assert_association_refused("FRONT_FULL_PAGE");
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn s1c_misplaced_wrap_slots_are_refused_at_association() {
    assert_association_refused("WRAP_FRONT_ONLY");
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn s1d_duplicate_slots_are_refused_at_association() {
    assert_association_refused("FRONT_TWICE");
    assert_association_refused("WRAP_TWICE");
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn s1e_a_slot_with_the_text_role_is_refused() {
    assert_association_refused("FRONT_TEXT_ROLE");
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn s2_both_slots_substitute_absolute_book_paths() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let name = install_design(workspace, "BOTH_SLOTS");
    let digest = sha_file(&design_path(workspace, &name));
    // A path with a space proves the merge receives a usable absolute path.
    let folder = book_folder(workspace, "book with space");
    give_front_art(&folder);
    give_wrap_art(&folder);
    let workflow = workflow_for(workspace);
    associate_design(&workflow, &manuscript(&folder), &name).unwrap();
    save_setup(
        &manuscript(&folder),
        workspace,
        &base_input("320"),
    )
    .unwrap();

    let preview = preview_front(&workflow, &manuscript(&folder)).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));
    assert_eq!(preview.design_sha256, digest);
    let front = sample_rgb(Path::new(&preview.path), 432, 648);
    assert!(
        closer_to(front, (255, 0, 255), (255, 140, 0)),
        "the book front picture must replace the design sentinel: {front:?}"
    );

    // Default full-only wrap: the wrap picture fills both halves, so its own
    // green front region shows and the book front artwork is not sent.
    let wrap = preview_wrap(&workflow, &manuscript(&folder), 320).unwrap();
    let raster = rasterize(Path::new(&wrap.path), &root.path().join("wrap-s2-full"));
    let back = sample_rgb(&raster, 100, 300);
    let full_only_front = sample_rgb(&raster, 800, 300);
    assert!(
        approx(back, (220, 30, 30), 30),
        "back picture marker missing: {back:?}"
    );
    assert!(
        closer_to(full_only_front, (30, 190, 60), (255, 0, 255)),
        "a full-only wrap must show its own green front, saw {full_only_front:?}"
    );
    assert!(
        !region_has(&raster, 50, 100, 400, 600, (0, 255, 255), 30),
        "the cyan design wrap sentinel must be replaced"
    );

    // Opting back in composes the book front over the wrap's front half.
    let mut dual = base_input("320");
    dual.use_front_artwork_on_wrap = true;
    save_setup(&manuscript(&folder), workspace, &dual).unwrap();
    let wrap = preview_wrap(&workflow, &manuscript(&folder), 320).unwrap();
    let raster = rasterize(Path::new(&wrap.path), &root.path().join("wrap-s2-dual"));
    let magenta = sample_rgb(&raster, 800, 300);
    let red = sample_rgb(&raster, 100, 300);
    assert!(
        approx(red, (220, 30, 30), 30),
        "back picture marker missing with the opt-in: {red:?}"
    );
    assert!(
        closer_to(magenta, (255, 0, 255), (30, 190, 60)),
        "the opt-in front overlay is missing: {magenta:?}"
    );
    assert!(
        !region_has(&raster, 50, 100, 400, 600, (0, 255, 255), 30),
        "the cyan design wrap sentinel must be replaced"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn s3_a_blank_slot_stays_blank() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let name = install_design(workspace, "BOTH_SLOTS");
    let folder = book_folder(workspace, "front-only");
    give_front_art(&folder); // no cover-wrap.jpg
    let workflow = workflow_for(workspace);
    associate_design(&workflow, &manuscript(&folder), &name).unwrap();
    save_setup(
        &manuscript(&folder),
        workspace,
        &base_input("320"),
    )
    .unwrap();

    let wrap = preview_wrap(&workflow, &manuscript(&folder), 320).unwrap();
    let raster = rasterize(Path::new(&wrap.path), &root.path().join("wrap-s3"));
    // The intentional blank is white (no design background in the fixture). The
    // accompanying merge warning is informational; warnings must not be required
    // to be empty.
    let back = sample_rgb(&raster, 100, 300);
    assert!(
        approx(back, (255, 255, 255), 20),
        "a blank wrap slot must stay blank, saw {back:?}"
    );
    assert!(
        !region_has(&raster, 30, 80, 430, 620, (0, 255, 255), 30),
        "the cyan wrap sentinel must be blanked"
    );
    assert!(
        !region_has(&raster, 30, 80, 430, 620, (220, 30, 30), 30),
        "no wrap picture was supplied"
    );
    let front = sample_rgb(&raster, 800, 300);
    assert!(
        closer_to(front, (255, 0, 255), (255, 140, 0)),
        "front picture missing: {front:?}"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn s4_no_artwork_is_refused_before_the_cli_runs() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let name = install_design(workspace, "BOTH_SLOTS");
    let folder = book_folder(workspace, "empty");
    let workflow = workflow_for(workspace);
    associate_design(&workflow, &manuscript(&folder), &name).unwrap();

    let missing_cli = workflow_without_cli(
        workspace,
        &root.path().join("no-such-designcraft-cli"),
    );
    assert_code(
        preview_front(&missing_cli, &manuscript(&folder)),
        "missing_artwork",
    );
    save_setup(
        &manuscript(&folder),
        workspace,
        &base_input("320"),
    )
    .unwrap();
    assert_code(
        export_wrap(&missing_cli, &manuscript(&folder), 320),
        "missing_artwork",
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn s5_a_wrap_only_book_yields_the_front_crop_of_its_full_picture() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let name = install_design(workspace, "CROP_MARKERS");
    let folder = book_folder(workspace, "wrap-only");
    give_wrap_art(&folder); // no cover.jpg
    let workflow = workflow_for(workspace);
    associate_design(&workflow, &manuscript(&folder), &name).unwrap();

    let preview = preview_front(&workflow, &manuscript(&folder)).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));
    let pixels = Path::new(&preview.path);
    let front = sample_rgb(pixels, 432, 648);
    assert!(
        approx(front, (30, 190, 60), 25),
        "the front crop must be the front region of the wrap picture: {front:?}"
    );
    assert!(
        !region_has(pixels, 80, 200, 780, 1100, (220, 30, 30), 30),
        "the back marker must not leak into the front crop"
    );
    assert!(
        !region_has(pixels, 80, 200, 780, 1100, (255, 140, 0), 30),
        "the design front sentinel must be blank"
    );
}

// ---- C. Rendering and freshness ---------------------------------------------


#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn s0_missing_executable_is_distinct_from_invalid_design() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let name = install_design(workspace, "BOTH_SLOTS");
    let folder = book_folder(workspace, "book-a");
    give_front_art(&folder);
    give_wrap_art(&folder);

    let fake = workflow_without_cli(
        workspace,
        &root.path().join("no-such-designcraft-cli"),
    );
    assert_code(
        associate_design(&fake, &manuscript(&folder), &name),
        "missing_executable",
    );

    let workflow = workflow_for(workspace);
    associate_design(&workflow, &manuscript(&folder), &name).unwrap();
    assert_code(
        preview_front(&fake, &manuscript(&folder)),
        "missing_executable",
    );
}
