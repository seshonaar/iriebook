use super::*;
use image::{Rgb, RgbImage, Rgba, RgbaImage};
use iriebook::managers::printed_edges::PrintedEdgesExporter;
use iriebook::resource_access::cover_store::{
    load_cover_receipts, load_cover_state, save_cover_receipts,
};
use iriebook::resource_access::designcraft::{
    DesignCraftArchive, DesignCraftInspection, DesignCraftInspector, DesignCraftMergeSummary,
    DesignCraftPdfValidation, DesignCraftPngRender, DesignCraftPreflight,
    DesignCraftPreflightAccess, DesignCraftVersion, DesignCraftWrapRender, DesignCraftWrapRenderer,
    DesignCraftWrapWarning, DesignCraftWrapWarningKind,
};
use iriebook::resource_access::edge_artwork::StagedEdgeArtwork;
use iriebook::resource_access::printed_edges::{
    DesignCraftPrintedEdgesRenderer, PrintedEdgesRender,
};
use iriebook::utilities::cover_style::TextTransform;
use iriebook::utilities::cover_template::{
    FRONT_ARTWORK_FIELD, TemplatePanelFact, TemplatePlaceholderAnchor, TemplatePlaceholderFact,
    TemplatePlaceholderRole, WRAP_ARTWORK_FIELD,
};
use iriebook::utilities::error::IrieBookError;
use iriebook::utilities::print_cover::PanelRole;
use iriebook::utilities::printed_edges::PrintedEdgesPlan;
use std::path::PathBuf;
use tempfile::TempDir;

fn inspection() -> DesignCraftInspection {
    DesignCraftInspection {
        archive: DesignCraftArchive {
            format_version: 2,
            generator: None,
            placeholders: vec![],
        },
        version: DesignCraftVersion {
            major: 0,
            minor: 22,
            patch: 0,
        },
        page_count: 1,
        facing_pages: false,
        page_width_pt: 900.0,
        page_height_pt: 648.0,
        fold_guides_x_pt: vec![432.0, 468.0],
        panels: vec![
            TemplatePanelFact {
                id: Some(8),
                name: "background".into(),
                kind: "<rectangle>".into(),
                is_group: false,
                is_authored: true,
                role: Some(PanelRole::Background),
                bounds_pt: Some([-9.0, -9.0, 909.0, 657.0]),
            },
            TemplatePanelFact {
                id: Some(9),
                name: "Back Blurb".into(),
                kind: "<text frame>".into(),
                is_group: false,
                is_authored: true,
                role: Some(PanelRole::Back),
                bounds_pt: Some([45.0, 87.0, 387.0, 565.0]),
            },
            TemplatePanelFact {
                id: Some(10),
                name: "Front Title".into(),
                kind: "<text frame>".into(),
                is_group: false,
                is_authored: true,
                role: Some(PanelRole::Front),
                bounds_pt: Some([488.0, 472.0, 880.0, 570.0]),
            },
            TemplatePanelFact {
                id: Some(20),
                name: "Spine Title".into(),
                kind: "<text frame>".into(),
                is_group: false,
                is_authored: true,
                role: Some(PanelRole::Spine),
                bounds_pt: Some([444.0, 89.0, 456.0, 493.0]),
            },
        ],
        story_ids: vec![],
        fields: vec![
            iriebook::utilities::cover_template::TemplateField {
                name: "Title".into(),
                uses: 2,
            },
            iriebook::utilities::cover_template::TemplateField {
                name: "Author".into(),
                uses: 2,
            },
        ],
        placeholders: vec![
            TemplatePlaceholderFact {
                field: FRONT_ARTWORK_FIELD.to_string(),
                role: TemplatePlaceholderRole::Image,
                anchor: TemplatePlaceholderAnchor::Item {
                    id: 13,
                    bounds_pt: Some([490.0, 474.0, 878.0, 568.0]),
                },
            },
            TemplatePlaceholderFact {
                field: WRAP_ARTWORK_FIELD.to_string(),
                role: TemplatePlaceholderRole::Image,
                anchor: TemplatePlaceholderAnchor::Item {
                    id: 14,
                    bounds_pt: Some([-9.0, -9.0, 909.0, 657.0]),
                },
            },
        ],
        fonts: vec![],
        links: vec![],
    }
}

struct FakeInspector(DesignCraftInspection);
impl DesignCraftInspector for FakeInspector {
    fn executable_version(&self) -> Result<DesignCraftVersion, IrieBookError> {
        Ok(self.0.version)
    }
    fn inspect_template(&self, _template: &Path) -> Result<DesignCraftInspection, IrieBookError> {
        Ok(self.0.clone())
    }
}

struct FakePreflight;
impl DesignCraftPreflightAccess for FakePreflight {
    fn preflight_template(&self, _template: &Path) -> Result<DesignCraftPreflight, IrieBookError> {
        Ok(DesignCraftPreflight::default())
    }
}

struct FakeFront;
impl iriebook::resource_access::designcraft::DesignCraftFrontRenderer for FakeFront {
    fn render_front_png(
        &self,
        _template: &Path,
        output: &Path,
        _merge: &CoverMergeFields,
        _scale: u32,
    ) -> Result<DesignCraftPngRender, IrieBookError> {
        RgbaImage::from_pixel(1836, 1332, Rgba([10, 20, 30, 255]))
            .save(output)
            .unwrap();
        Ok(DesignCraftPngRender {
            path: output.to_path_buf(),
            width_px: 1836,
            height_px: 1332,
            merge: DesignCraftMergeSummary {
                records: 1,
                pages: 1,
                missing_images: vec![],
                overset_stories: 0,
                warnings: vec![],
            },
            staging_warnings: vec![],
        })
    }
}

struct FakeEdges;

impl DesignCraftPrintedEdgesRenderer for FakeEdges {
    fn render_printed_edges_pdf(
        &self,
        _images: &StagedEdgeArtwork,
        _plan: &PrintedEdgesPlan,
        _output: &std::path::Path,
        _title: &str,
        _author: &str,
    ) -> Result<PrintedEdgesRender, IrieBookError> {
        Err(IrieBookError::DesignCraftCommand(
            "no fake edge render configured".to_string(),
        ))
    }
}

struct FakeWrap {
    warnings: Vec<DesignCraftWrapWarning>,
}

impl DesignCraftWrapRenderer for FakeWrap {
    fn render_wrap_pdf(
        &self,
        _template: &Path,
        output: &Path,
        _merge: &CoverMergeFields,
        _inspection: &DesignCraftInspection,
        _plan: &iriebook::utilities::print_cover::WrapTransformPlan,
    ) -> Result<DesignCraftWrapRender, IrieBookError> {
        std::fs::write(output, b"%PDF-1.4\n").unwrap();
        Ok(DesignCraftWrapRender {
            path: output.to_path_buf(),
            pages: 1,
            overset_stories: 0,
            overset_details: vec![],
            warnings: self.warnings.clone(),
            validation: DesignCraftPdfValidation {
                standard: "PDF/X-1a:2003".into(),
                valid: true,
                issues: vec![],
                warnings: vec![],
            },
            staging_warnings: vec![],
        })
    }
}

fn workflow(workspace: &std::path::Path, wrap: FakeWrap) -> CoverWorkflow {
    CoverWorkflow::new(
        Arc::new(FakeInspector(inspection())),
        Arc::new(FakePreflight),
        Arc::new(FakeFront),
        Arc::new(wrap),
        Arc::new(iriebook::resource_access::barcode::PngBarcodeRenderer),
        Arc::new(iriebook::managers::cover_workflow::OperatorInteriorFacts),
        Arc::new(PrintedEdgesExporter::new(Arc::new(FakeEdges))),
        workspace.to_path_buf(),
    )
}

struct ReadyEdges;

impl DesignCraftPrintedEdgesRenderer for ReadyEdges {
    fn render_printed_edges_pdf(
        &self,
        _images: &StagedEdgeArtwork,
        _plan: &PrintedEdgesPlan,
        output: &std::path::Path,
        _title: &str,
        _author: &str,
    ) -> Result<PrintedEdgesRender, IrieBookError> {
        std::fs::write(output, b"%PDF-1.4\n").unwrap();
        Ok(PrintedEdgesRender {
            path: output.to_path_buf(),
            pages: 3,
            validation: DesignCraftPdfValidation {
                standard: "PDF/X-1a:2003".into(),
                valid: true,
                issues: vec![],
                warnings: vec![],
            },
        })
    }
}

fn workflow_with_ready_edges(workspace: &std::path::Path, wrap: FakeWrap) -> CoverWorkflow {
    CoverWorkflow::new(
        Arc::new(FakeInspector(inspection())),
        Arc::new(FakePreflight),
        Arc::new(FakeFront),
        Arc::new(wrap),
        Arc::new(iriebook::resource_access::barcode::PngBarcodeRenderer),
        Arc::new(iriebook::managers::cover_workflow::OperatorInteriorFacts),
        Arc::new(PrintedEdgesExporter::new(Arc::new(ReadyEdges))),
        workspace.to_path_buf(),
    )
}

fn book(directory: &TempDir) -> PathBuf {
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    std::fs::write(
        directory.path().join("metadata.yaml"),
        "title: Synthetic Title\nauthor: Synthetic Author\n",
    )
    .unwrap();
    book
}

fn setup_input() -> CoverSetupInput {
    CoverSetupInput {
        binding: "perfect_bound".into(),
        printer: "Printer".into(),
        interior_paper: "Paper".into(),
        cover_stock: "Stock".into(),
        cover_finish: "Matte".into(),
        trim_width_mm: "152.4".into(),
        trim_height_mm: "228.6".into(),
        bleed_mm: "3.175".into(),
        fold_safety_mm: "5.0".into(),
        minimum_spine_lettering_mm: "6.35".into(),
        spine_mode: "given".into(),
        spine_width_mm: "19.05".into(),
        thickness_per_page_mm: String::new(),
        leaf_caliper_mm: String::new(),
        allowance_mm: String::new(),
        page_count: Some("320".into()),
        use_front_artwork_on_wrap: false,
    }
}

fn save_template_and_setup(book: &Path, directory: &TempDir) -> CoverPanelState {
    std::fs::write(directory.path().join("cover-art.jpg"), b"front").unwrap();
    std::fs::create_dir_all(directory.path().join("designs")).unwrap();
    std::fs::write(
        directory.path().join("designs/canonical.designcraft"),
        b"fixture",
    )
    .unwrap();
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });
    associate_design(&workflow, book, "canonical").unwrap();
    let input = setup_input();
    save_setup(book, directory.path(), &input).unwrap()
}

#[test]
fn panel_state_reports_observed_precedence_and_never_exported() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    std::fs::write(directory.path().join("cover.jpg"), b"root").unwrap();
    let state = save_template_and_setup(&book, &directory);

    assert_eq!(state.effective_cover, EffectiveEbookCover::BookRoot);
    assert_eq!(state.export_state, "never_exported");
    assert!(state.design.as_ref().unwrap().present);
    assert!(state.design.as_ref().unwrap().problem.is_none());
    assert_eq!(state.setup.as_ref().unwrap().spine_width_mm, Some(19.05));
    assert_eq!(state.setup.as_ref().unwrap().page_count, Some(320));
}

#[test]
fn saving_setup_without_a_design_is_a_no_design_failure() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);

    let failure = save_setup(&book, directory.path(), &setup_input()).unwrap_err();
    assert_eq!(failure.code, "no_design");
}

#[test]
fn invalid_setup_input_is_a_setup_failure() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });
    std::fs::create_dir_all(directory.path().join("designs")).unwrap();
    std::fs::write(
        directory.path().join("designs/canonical.designcraft"),
        b"fixture",
    )
    .unwrap();
    associate_design(&workflow, &book, "canonical").unwrap();
    let mut input = setup_input();
    input.trim_width_mm = "wide".into();

    let failure = save_setup(&book, directory.path(), &input).unwrap_err();
    assert_eq!(failure.code, "invalid_setup");
    assert!(failure.message.contains("trim width"));
}

#[test]
fn preview_front_requires_book_metadata() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    std::fs::remove_file(directory.path().join("metadata.yaml")).unwrap();
    save_template_and_setup(&book, &directory);

    let failure = preview_front(
        &workflow(directory.path(), FakeWrap { warnings: vec![] }),
        &book,
    )
    .unwrap_err();
    assert_eq!(failure.code, "missing_metadata");
}

#[test]
fn preview_and_adoption_use_the_existing_cover_boundary() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });
    std::fs::write(directory.path().join("cover.jpg"), b"old cover").unwrap();

    let preview = preview_front(&workflow, &book).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));
    assert!(Path::new(&preview.path).is_file());

    let manager = Arc::new(Mutex::new(BookUIManager::new(true)));
    let state = adopt_front(&workflow, &manager, &book, Path::new(&preview.path)).unwrap();
    assert_eq!(state.effective_cover, EffectiveEbookCover::BookRoot);
    assert!(directory.path().join("cover.jpg").is_file());
    assert!(directory.path().join("irie/cover.jpg.bak").is_file());
}

#[test]
fn overset_and_wrap_preview_surface_codes_without_recording_an_export() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);

    let clean = workflow(directory.path(), FakeWrap { warnings: vec![] });
    let preview = preview_wrap(&clean, &book, 320).unwrap();
    assert!(Path::new(&preview.path).is_file());
    assert!(
        load_cover_state(&book)
            .unwrap()
            .unwrap()
            .receipts
            .last_export
            .is_none()
    );

    let blocked = workflow(
        directory.path(),
        FakeWrap {
            warnings: vec![DesignCraftWrapWarning {
                kind: DesignCraftWrapWarningKind::Overset,
                message: "spine author does not fit".into(),
            }],
        },
    );
    let failure = export_wrap(&blocked, &book, 320).unwrap_err();
    assert_eq!(failure.code, "overset");
    assert!(
        load_cover_state(&book)
            .unwrap()
            .unwrap()
            .receipts
            .last_export
            .is_none()
    );
}

#[test]
fn export_records_freshness_and_saving_setup_preserves_it() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });

    let exported = export_wrap(&workflow, &book, 320).unwrap();
    assert_eq!(exported.panel.export_state, "current");
    let last = exported.panel.last_export.as_ref().unwrap();
    assert_eq!(last.page_count, 320);
    assert_eq!(last.metadata_title, "Synthetic Title");
    assert!(Path::new(&last.path).is_file());
    let measurements = last
        .measurements_path
        .as_deref()
        .expect("measurement sidecar");
    assert!(measurements.ends_with(".iriebook/covers/exports/wrap-measurements.txt"));
    assert!(Path::new(measurements).is_file());
    let report = std::fs::read_to_string(measurements).unwrap();
    assert!(report.contains("Cover schematic (unfolded back - spine - front)"));
    assert!(report.contains("Spine: 19.050 mm (54.000 pt)"));

    let mut change = setup_input();
    change.printer = "Another Printer".into();
    let saved = save_setup(&book, directory.path(), &change).unwrap();
    assert!(saved.last_export.is_some());
    assert_eq!(saved.export_state, "out_of_date");
}

#[test]
fn panel_reports_measurements_only_when_the_sidecar_exists() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });
    let exported = export_wrap(&workflow, &book, 320).unwrap();
    let measurements = exported
        .panel
        .last_export
        .unwrap()
        .measurements_path
        .expect("sidecar path");
    std::fs::remove_file(&measurements).unwrap();

    let refreshed = panel_state(&book, directory.path()).unwrap();
    assert!(refreshed.last_export.is_some());
    assert!(
        refreshed.last_export.unwrap().measurements_path.is_none(),
        "a missing sidecar must not be linked"
    );
}

#[test]
fn profile_artwork_does_not_override_the_book_root_cover() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    std::fs::write(directory.path().join("cover.jpg"), b"root").unwrap();
    save_template_and_setup(&book, &directory);
    let profile = file::get_pdf_profile_file(
        &book,
        iriebook::utilities::types::PdfPageProfile::default(),
        "cover.jpg",
    )
    .unwrap();
    std::fs::create_dir_all(profile.parent().unwrap()).unwrap();
    std::fs::write(&profile, b"profile").unwrap();

    let state = panel_state(&book, directory.path()).unwrap();
    assert_eq!(state.effective_cover, EffectiveEbookCover::BookRoot);
    assert_eq!(
        state.effective_cover_path.as_deref(),
        Some(
            file::get_book_folder(&book)
                .join("cover.jpg")
                .to_string_lossy()
                .as_ref()
        )
    );
}

#[test]
fn stored_page_count_for_calculated_spines_is_visible_in_the_view() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });
    std::fs::create_dir_all(directory.path().join("designs")).unwrap();
    std::fs::write(
        directory.path().join("designs/canonical.designcraft"),
        b"fixture",
    )
    .unwrap();
    associate_design(&workflow, &book, "canonical").unwrap();
    let mut input = setup_input();
    input.spine_mode = "leaf_caliper".into();
    input.leaf_caliper_mm = "0.12".into();
    input.allowance_mm = "1.0".into();
    let state = save_setup(&book, directory.path(), &input).unwrap();

    let setup = state.setup.unwrap();
    assert_eq!(setup.spine_mode, "leaf_caliper");
    assert_eq!(setup.page_count, Some(320));
    assert_eq!(setup.leaf_caliper_mm, Some(0.12));
}

#[test]
fn print_trim_changes_leave_the_ebook_front_at_its_authored_size() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });

    let mut mismatch = setup_input();
    mismatch.trim_width_mm = "140.0".into();
    let saved = save_setup(&book, directory.path(), &mismatch).unwrap();
    assert_eq!(saved.setup.unwrap().trim_width_mm, 140.0);
    let preview = preview_front(&workflow, &book).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));
    assert!(!directory.path().join("cover.jpg").exists());
}

#[test]
fn pdf_profiles_save_and_export_independently() {
    use iriebook::utilities::types::PdfPageProfile::{Bookbite, Draft2Digital};

    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });
    let mut input = setup_input();
    input.printer = "First printer".into();
    let draft = save_profile_setup(&book, directory.path(), Draft2Digital, &input).unwrap();
    assert_eq!(draft.setup.unwrap().trim_width_mm, 139.7);
    let defaults = profile_panel_state(&book, directory.path(), Bookbite)
        .unwrap()
        .setup
        .unwrap();
    assert_eq!(defaults.printer, "Bookbite");
    assert_eq!(defaults.bleed_mm, 3.0);
    assert_eq!(defaults.page_count, None);
    let draft = export_profile_wrap(&workflow, &book, Draft2Digital, 320).unwrap();
    input.printer = "Second printer".into();
    let bookbite = save_profile_setup(&book, directory.path(), Bookbite, &input).unwrap();
    assert_eq!(bookbite.setup.unwrap().trim_width_mm, 148.0);
    let bookbite = export_profile_wrap(&workflow, &book, Bookbite, 240).unwrap();
    assert_eq!(draft.panel.export_state, "current");
    assert_eq!(bookbite.panel.export_state, "current");
    assert_ne!(
        draft.panel.last_export.unwrap().path,
        bookbite.panel.last_export.unwrap().path
    );
    assert_eq!(
        profile_panel_state(&book, directory.path(), Draft2Digital)
            .unwrap()
            .export_state,
        "current"
    );
    input.page_count = Some("250".into());
    assert_eq!(
        save_profile_setup(&book, directory.path(), Bookbite, &input)
            .unwrap()
            .export_state,
        "out_of_date"
    );
    assert_eq!(
        profile_panel_state(&book, directory.path(), Draft2Digital)
            .unwrap()
            .export_state,
        "current"
    );
    std::fs::write(directory.path().join("blurb.md"), "A new blurb").unwrap();
    assert_eq!(
        profile_panel_state(&book, directory.path(), Draft2Digital)
            .unwrap()
            .export_state,
        "out_of_date"
    );
}

#[test]
fn changing_the_final_page_count_invalidates_an_export() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });
    let exported = export_wrap(&workflow, &book, 320).unwrap();
    assert_eq!(exported.panel.export_state, "current");
    assert_eq!(exported.panel.setup.as_ref().unwrap().page_count, Some(320));

    let mut change = setup_input();
    change.page_count = Some("340".into());
    let saved = save_setup(&book, directory.path(), &change).unwrap();
    assert_eq!(saved.setup.as_ref().unwrap().page_count, Some(340));
    assert_eq!(saved.export_state, "out_of_date");
}

#[test]
fn adoption_refuses_a_preview_outside_the_book_previews_folder() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });
    let outside = directory.path().join("outside.png");
    std::fs::write(&outside, b"not a preview").unwrap();
    let manager = Arc::new(Mutex::new(BookUIManager::new(true)));

    let failure = adopt_front(&workflow, &manager, &book, &outside).unwrap_err();
    assert_eq!(failure.code, "resource_failure");
    assert!(!directory.path().join("cover.jpg").exists());
}

#[test]
fn adoption_uses_the_book_scoped_preview_content_identity() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });
    let preview = preview_front(&workflow, &book).unwrap();
    let path = Path::new(&preview.path);
    let mut image = image::open(path).unwrap().to_rgba8();
    image.put_pixel(0, 0, Rgba([7, 8, 9, 255]));
    image.save(path).unwrap();
    let approved =
        iriebook::resource_access::cover_artifacts::preview_content_sha256(path).unwrap();
    assert_ne!(preview.content_sha256, approved);

    let manager = Arc::new(Mutex::new(BookUIManager::new(true)));
    let failure =
        adopt_approved_front(&workflow, &manager, &book, &preview.content_sha256).unwrap_err();
    assert_eq!(failure.code, "resource_failure");
    assert!(failure.message.contains("preview changed"));
    assert!(!directory.path().join("cover.jpg").exists());

    let adopted = adopt_approved_front(&workflow, &manager, &book, &approved).unwrap();
    assert_eq!(adopted.effective_cover, EffectiveEbookCover::BookRoot);
    assert!(directory.path().join("cover.jpg").is_file());
}

#[test]
fn adoption_writes_verified_bytes_even_if_the_preview_path_changes() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });
    let preview = preview_front(&workflow, &book).unwrap();
    let approved = iriebook::resource_access::cover_artifacts::verified_front_preview_bytes(
        &book,
        Path::new(&preview.path),
        &preview.content_sha256,
    )
    .unwrap();

    let replacement = RgbaImage::from_pixel(864, 1296, Rgba([240, 10, 10, 255]));
    replacement.save(&preview.path).unwrap();

    workflow.adopt_ebook_front_bytes(&book, &approved).unwrap();
    let adopted = image::open(directory.path().join("cover.jpg"))
        .unwrap()
        .to_rgb8();
    let pixel = adopted.get_pixel(0, 0);
    assert!(
        pixel[0] < 100,
        "adopted bytes must be the approved image, got {pixel:?}"
    );
}

#[test]
fn cover_yaml_fields_and_standard_overrides_reach_the_merge() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    std::fs::write(
        directory.path().join("metadata.yaml"),
        "title: Synthetic Title\nauthor: Synthetic Author\ngroup-position: 1\n",
    )
    .unwrap();
    std::fs::write(
        directory.path().join("cover.yaml"),
        "Volume: CARTEA I\nSideVolume: I\nTagline: Night\nCount: 3\nTitle:\n  value: Custom Title\n  markdown: true\n",
    )
    .unwrap();

    let merge = merge_fields(&book).unwrap();
    assert_eq!(merge.title, "Custom Title");
    assert_eq!(merge.volume.as_deref(), Some("CARTEA I"));
    assert_eq!(merge.side_volume.as_deref(), Some("I"));
    assert_eq!(
        merge.extras.get("Tagline").map(String::as_str),
        Some("Night")
    );
    assert_eq!(merge.extras.get("Count").map(String::as_str), Some("3"));
    assert!(merge.field_formatting("Title").markdown);
}

#[test]
fn metadata_isbn_reaches_the_merge_and_changes_freshness() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    std::fs::write(
        directory.path().join("metadata.yaml"),
        "title: Synthetic Title\nauthor: Synthetic Author\nidentifier:\n  - scheme: ISBN-13\n    text: 978-0-306-40615-7\n",
    )
    .unwrap();

    let merge = merge_fields(&book).unwrap();
    assert_eq!(merge.isbn.as_deref(), Some("978-0-306-40615-7"));
    let first = CoverMetadataSnapshot::from(&merge).digest();

    std::fs::write(
        directory.path().join("metadata.yaml"),
        "title: Synthetic Title\nauthor: Synthetic Author\nidentifier:\n  - scheme: ISBN-13\n    text: 978-0-00-000000-2\n",
    )
    .unwrap();
    let changed = merge_fields(&book).unwrap();
    assert_eq!(changed.isbn.as_deref(), Some("978-0-00-000000-2"));
    assert_ne!(first, CoverMetadataSnapshot::from(&changed).digest());
}

#[test]
fn invalid_cover_yaml_is_an_actionable_failure() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    std::fs::write(
        directory.path().join("cover.yaml"),
        "ISBNBarcode: /tmp/override.png\n",
    )
    .unwrap();

    let failure = merge_fields(&book).unwrap_err();
    assert_eq!(failure.code, "resource_failure");
    assert!(failure.message.contains("reserved"), "{}", failure.message);

    let state = panel_state(&book, directory.path()).unwrap();
    assert!(state.custom_variables.is_empty());
    let problem = state.custom_variables_error.unwrap();
    assert!(problem.contains("reserved"), "{problem}");
    assert!(state.custom_variables_path.ends_with("cover.yaml"));
}

#[test]
fn panel_state_exposes_custom_variables_in_name_order() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    std::fs::write(
        directory.path().join("cover.yaml"),
        "Imprint: Cartea I\nTagline: |\n  A night that does not end\n  and a morning that never comes\n",
    )
    .unwrap();

    let state = panel_state(&book, directory.path()).unwrap();

    assert_eq!(
        state.custom_variables,
        vec![
            CoverVariableView {
                name: "Imprint".into(),
                value: "Cartea I".into(),
            },
            CoverVariableView {
                name: "Tagline".into(),
                value: "A night that does not end\nand a morning that never comes\n".into(),
            },
        ]
    );
    assert!(state.custom_variables_error.is_none());
}

#[test]
fn saving_custom_variables_writes_yaml_and_stales_the_stored_preview() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    let previews = cover_artifacts::preview_dir(&book).unwrap();
    std::fs::write(previews.join("front.png"), b"preview").unwrap();
    let design = CoverDesignLibrary::new(directory.path())
        .digest("canonical")
        .unwrap();
    let (artwork, _) = cover_artwork::digests(&book);
    let merge = merge_fields(&book).unwrap();
    cover_artifacts::write_preview_record(
        &book,
        &design,
        &artwork,
        &CoverMetadataSnapshot::from(&merge).digest(),
    )
    .unwrap();
    assert!(!panel_state(&book, directory.path()).unwrap().preview_stale);

    let state = save_custom_variables(
        &book,
        directory.path(),
        &[
            CoverVariableView {
                name: " Tagline ".into(),
                value: "A night that does not end\nand a morning that never comes".into(),
            },
            CoverVariableView {
                name: String::new(),
                value: String::new(),
            },
        ],
    )
    .unwrap();

    let stored = cover_fields::load(&book).unwrap();
    assert_eq!(
        stored
            .get("Tagline")
            .and_then(|entry| entry.value.as_deref()),
        Some("A night that does not end\nand a morning that never comes")
    );
    assert_eq!(
        state
            .custom_variables
            .iter()
            .find(|variable| variable.name == "Tagline")
            .map(|variable| variable.value.as_str()),
        Some("A night that does not end\nand a morning that never comes")
    );
    assert!(
        state.preview_stale,
        "changing a merge value must stale the stored front preview"
    );
}

#[test]
fn saving_custom_variables_refuses_duplicates_and_reserved_names_without_writing() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let path = directory.path().join("cover.yaml");
    std::fs::write(&path, "Tagline: Night\n").unwrap();

    let duplicate = save_custom_variables(
        &book,
        directory.path(),
        &[
            CoverVariableView {
                name: "Tagline".into(),
                value: "Dusk".into(),
            },
            CoverVariableView {
                name: " Tagline ".into(),
                value: "Dawn".into(),
            },
        ],
    )
    .unwrap_err();
    assert_eq!(duplicate.code, "invalid_cover_fields");
    assert!(duplicate.message.contains("more than once"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "Tagline: Night\n");

    let standard = save_custom_variables(
        &book,
        directory.path(),
        &[CoverVariableView {
            name: "Title".into(),
            value: "Override".into(),
        }],
    )
    .unwrap_err();
    assert_eq!(standard.code, "invalid_cover_fields");
    assert!(standard.message.contains("standard cover variable"));

    let reserved = save_custom_variables(
        &book,
        directory.path(),
        &[CoverVariableView {
            name: "ISBNBarcode".into(),
            value: "override.png".into(),
        }],
    )
    .unwrap_err();
    assert_eq!(reserved.code, "invalid_cover_fields");
    assert!(reserved.message.contains("reserved"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "Tagline: Night\n");
}

#[test]
fn saving_custom_variables_preserves_standard_overrides_and_formatting() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let path = directory.path().join("cover.yaml");
    std::fs::write(
        &path,
        "Title:\n  value: Custom Title\n  markdown: true\n  style:\n    text-transform: uppercase\nTagline:\n  value: Old\n  markdown: true\n",
    )
    .unwrap();

    save_custom_variables(
        &book,
        directory.path(),
        &[CoverVariableView {
            name: "Tagline".into(),
            value: "New".into(),
        }],
    )
    .unwrap();

    let stored = cover_fields::load(&book).unwrap();
    let title = stored.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("Custom Title"));
    assert_eq!(title.markdown, Some(true));
    assert!(title.style.has_active_transform());
    let tagline = stored.get("Tagline").unwrap();
    assert_eq!(tagline.value.as_deref(), Some("New"));
    assert_eq!(tagline.markdown, Some(true));
}

#[test]
fn export_freshness_tracks_cover_yaml_and_blurb() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    std::fs::write(
        directory.path().join("cover.yaml"),
        "Volume: CARTEA I\nTagline: Night\n",
    )
    .unwrap();
    std::fs::write(directory.path().join("blurb.md"), "A blurb.").unwrap();
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });

    assert_eq!(
        export_wrap(&workflow, &book, 320)
            .unwrap()
            .panel
            .export_state,
        "current"
    );

    std::fs::write(
        directory.path().join("cover.yaml"),
        "Volume: CARTEA II\nTagline: Night\n",
    )
    .unwrap();
    assert_eq!(
        panel_state(&book, directory.path()).unwrap().export_state,
        "out_of_date"
    );

    assert_eq!(
        export_wrap(&workflow, &book, 320)
            .unwrap()
            .panel
            .export_state,
        "current"
    );
    std::fs::write(
        directory.path().join("cover.yaml"),
        "Volume: CARTEA II\nTitle:\n  style:\n    text-transform: uppercase\nTagline: Night\n",
    )
    .unwrap();
    assert_eq!(
        panel_state(&book, directory.path()).unwrap().export_state,
        "out_of_date",
        "changing a formatting toggle must stale the export"
    );

    assert_eq!(
        export_wrap(&workflow, &book, 320)
            .unwrap()
            .panel
            .export_state,
        "current"
    );
    std::fs::write(directory.path().join("blurb.md"), "A changed blurb.").unwrap();
    assert_eq!(
        panel_state(&book, directory.path()).unwrap().export_state,
        "out_of_date"
    );

    assert_eq!(
        export_wrap(&workflow, &book, 320)
            .unwrap()
            .panel
            .export_state,
        "current"
    );
    std::fs::remove_file(directory.path().join("cover.yaml")).unwrap();
    assert_eq!(
        panel_state(&book, directory.path()).unwrap().export_state,
        "out_of_date"
    );
}

#[test]
fn choosing_a_front_picture_installs_it_and_reports_it() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let source = directory.path().join("chosen.png");
    RgbaImage::from_pixel(24, 32, Rgba([10, 20, 30, 255]))
        .save(&source)
        .unwrap();

    let state = set_artwork(&book, directory.path(), CoverArtworkSlot::Front, &source).unwrap();

    let front = state.artwork.front.unwrap();
    assert_eq!(front.file_name, "cover-art.jpg");
    assert!(!front.fallback);
    assert_eq!((front.width_px, front.height_px), (24, 32));
    assert!(state.artwork.wrap.is_none());
    assert!(std::path::Path::new(&front.path).is_file());
}

#[test]
fn choosing_a_wrap_picture_is_reported_separately_from_the_front() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let source = directory.path().join("wrap.png");
    RgbaImage::from_pixel(64, 20, Rgba([200, 120, 60, 255]))
        .save(&source)
        .unwrap();

    let state = set_artwork(&book, directory.path(), CoverArtworkSlot::Wrap, &source).unwrap();

    assert!(state.artwork.front.is_none());
    assert_eq!(state.artwork.wrap.unwrap().file_name, "cover-wrap.jpg");
}

#[test]
fn choosing_all_three_edge_pictures_reports_them_without_touching_the_front() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let source = directory.path().join("edge.png");
    RgbaImage::from_pixel(64, 8, Rgba([200, 120, 60, 255]))
        .save(&source)
        .unwrap();

    set_artwork(&book, directory.path(), CoverArtworkSlot::EdgeTop, &source).unwrap();
    set_artwork(&book, directory.path(), CoverArtworkSlot::EdgeSide, &source).unwrap();
    let state = set_artwork(
        &book,
        directory.path(),
        CoverArtworkSlot::EdgeBottom,
        &source,
    )
    .unwrap();

    assert!(state.artwork.front.is_none());
    assert!(state.artwork.wrap.is_none());
    assert_eq!(
        state.artwork.edge_top.unwrap().file_name,
        "cover-edge-top.jpg"
    );
    assert_eq!(
        state.artwork.edge_side.unwrap().file_name,
        "cover-edge-side.jpg"
    );
    assert_eq!(
        state.artwork.edge_bottom.unwrap().file_name,
        "cover-edge-bottom.jpg"
    );

    let state = clear_artwork(&book, directory.path(), CoverArtworkSlot::EdgeTop).unwrap();
    assert!(state.artwork.edge_top.is_none());
    assert!(state.artwork.edge_side.is_some());
    assert!(state.artwork.edge_bottom.is_some());
}

#[test]
fn replacing_an_edge_picture_changes_its_thumbnail_revision() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let source = directory.path().join("edge.png");
    RgbaImage::from_pixel(64, 8, Rgba([200, 120, 60, 255]))
        .save(&source)
        .unwrap();

    let first = set_artwork(&book, directory.path(), CoverArtworkSlot::EdgeSide, &source)
        .unwrap()
        .artwork
        .edge_side
        .expect("side picture installed")
        .revision;
    assert_ne!(first, "0", "the installed picture must carry a revision");

    std::thread::sleep(std::time::Duration::from_millis(20));
    let replacement = directory.path().join("edge-replacement.png");
    RgbaImage::from_pixel(64, 12, Rgba([30, 60, 200, 255]))
        .save(&replacement)
        .unwrap();
    let second = set_artwork(
        &book,
        directory.path(),
        CoverArtworkSlot::EdgeSide,
        &replacement,
    )
    .unwrap()
    .artwork
    .edge_side
    .expect("side picture replaced")
    .revision;

    assert_ne!(
        first, second,
        "the same file path must get a new revision, so the tile reloads"
    );
}

#[test]
fn a_profile_edge_record_is_read_from_that_profile() {
    use iriebook::utilities::cover_storage::{
        PrintedEdgesLastExport, PrintedEdgesSnapshot, cover_edges_path,
    };
    use iriebook::utilities::printed_edges::PrintedEdgeDigests;
    use iriebook::utilities::types::PdfPageProfile::Bookbite;

    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    save_profile_setup(&book, directory.path(), Bookbite, &setup_input()).unwrap();

    let config = load_cover_config(&book).unwrap().expect("config");
    let path = cover_edges_path(Some(Bookbite));
    let snapshot = PrintedEdgesSnapshot::from_inputs(
        &config.pdf_profiles[&Bookbite].print_setup,
        "",
        &PrintedEdgeDigests::default(),
        320,
        CoverMetadataSnapshot::default(),
    );
    let mut receipts = load_cover_receipts(&book).unwrap();
    receipts
        .pdf_profiles
        .entry(Bookbite)
        .or_default()
        .last_printed_edges = Some(PrintedEdgesLastExport {
        path: path.clone(),
        exported_at: "now".into(),
        snapshot,
    });
    save_cover_receipts(&book, &receipts).unwrap();
    let absolute = iriebook::resource_access::file::get_book_folder(&book).join(&path);
    std::fs::create_dir_all(absolute.parent().unwrap()).unwrap();
    std::fs::write(&absolute, b"%PDF-1.4\n").unwrap();

    let state = profile_panel_state(&book, directory.path(), Bookbite).unwrap();

    assert!(state.printed_edges_path.is_some());
    assert_eq!(state.printed_edges_state, "out_of_date");
}

#[test]
fn a_changed_edge_picture_makes_a_profile_edge_export_out_of_date() {
    use iriebook::resource_access::design_library::CoverDesignLibrary;
    use iriebook::resource_access::edge_artwork;
    use iriebook::utilities::cover_metadata::CoverMergeFields;
    use iriebook::utilities::cover_storage::{
        PrintedEdgesLastExport, PrintedEdgesSnapshot, cover_edges_path,
    };
    use iriebook::utilities::types::PdfPageProfile::Bookbite;

    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    save_profile_setup(&book, directory.path(), Bookbite, &setup_input()).unwrap();
    for name in [
        "cover-edge-top.jpg",
        "cover-edge-side.jpg",
        "cover-edge-bottom.jpg",
    ] {
        std::fs::write(directory.path().join(name), b"old").unwrap();
    }

    let config = load_cover_config(&book).unwrap().expect("config");
    let design_sha256 = CoverDesignLibrary::new(directory.path())
        .digest("canonical")
        .unwrap_or_default();
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let snapshot = PrintedEdgesSnapshot::from_inputs(
        &config.pdf_profiles[&Bookbite].print_setup,
        &design_sha256,
        &edge_artwork::digests(&book),
        320,
        CoverMetadataSnapshot::from(&merge),
    );
    let path = cover_edges_path(Some(Bookbite));
    let mut receipts = load_cover_receipts(&book).unwrap();
    receipts
        .pdf_profiles
        .entry(Bookbite)
        .or_default()
        .last_printed_edges = Some(PrintedEdgesLastExport {
        path: path.clone(),
        exported_at: "now".into(),
        snapshot,
    });
    save_cover_receipts(&book, &receipts).unwrap();
    let absolute = iriebook::resource_access::file::get_book_folder(&book).join(&path);
    std::fs::create_dir_all(absolute.parent().unwrap()).unwrap();
    std::fs::write(&absolute, b"%PDF-1.4\n").unwrap();

    let current = profile_panel_state(&book, directory.path(), Bookbite).unwrap();
    assert_eq!(current.printed_edges_state, "current");
    assert!(current.printed_edges_path.is_some());

    std::fs::write(directory.path().join("cover-edge-side.jpg"), b"new").unwrap();
    let stale = profile_panel_state(&book, directory.path(), Bookbite).unwrap();
    assert_eq!(stale.printed_edges_state, "out_of_date");
    assert!(
        stale.printed_edges_path.is_some(),
        "the old file is still there"
    );
}

#[test]
fn printed_edges_are_never_exported_before_a_wrap_export() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let state = panel_state(&book, directory.path()).unwrap();

    assert_eq!(state.printed_edges_state, "never_exported");
    assert!(state.printed_edges_path.is_none());
}

#[test]
fn an_effective_cover_is_reported_as_the_fallback_front() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    RgbImage::from_pixel(12, 16, Rgb([1, 2, 3]))
        .save(directory.path().join("cover.jpg"))
        .unwrap();

    let state = panel_state(&book, directory.path()).unwrap();

    let front = state.artwork.front.unwrap();
    assert_eq!(front.file_name, "cover.jpg");
    assert!(front.fallback);
}

#[test]
fn clearing_the_front_falls_back_to_the_effective_cover() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let source = directory.path().join("front.png");
    RgbaImage::from_pixel(12, 16, Rgba([1, 2, 3, 255]))
        .save(&source)
        .unwrap();
    RgbImage::from_pixel(20, 30, Rgb([9, 9, 9]))
        .save(directory.path().join("cover.jpg"))
        .unwrap();
    set_artwork(&book, directory.path(), CoverArtworkSlot::Front, &source).unwrap();

    let state = clear_artwork(&book, directory.path(), CoverArtworkSlot::Front).unwrap();

    let front = state.artwork.front.unwrap();
    assert_eq!(front.file_name, "cover.jpg");
    assert!(front.fallback);
    assert!(directory.path().join("cover.jpg").is_file());
}

#[test]
fn an_unreadable_picture_is_an_invalid_artwork_failure() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let source = directory.path().join("notes.png");
    std::fs::write(&source, b"not a picture").unwrap();

    let failure =
        set_artwork(&book, directory.path(), CoverArtworkSlot::Front, &source).unwrap_err();

    assert_eq!(failure.code, "invalid_artwork");
    assert!(!directory.path().join("cover-art.jpg").exists());
}

#[test]
fn replacing_the_front_picture_stales_the_stored_preview() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    let first = directory.path().join("first.png");
    let second = directory.path().join("second.png");
    RgbaImage::from_pixel(20, 30, Rgba([1, 2, 3, 255]))
        .save(&first)
        .unwrap();
    RgbaImage::from_pixel(20, 30, Rgba([90, 80, 70, 255]))
        .save(&second)
        .unwrap();
    set_artwork(&book, directory.path(), CoverArtworkSlot::Front, &first).unwrap();

    let previews = cover_artifacts::preview_dir(&book).unwrap();
    std::fs::create_dir_all(&previews).unwrap();
    std::fs::write(previews.join("front.png"), b"preview").unwrap();
    let design = CoverDesignLibrary::new(directory.path())
        .digest("canonical")
        .unwrap();
    let (artwork, _) = cover_artwork::digests(&book);
    let merge = merge_fields(&book).unwrap();
    cover_artifacts::write_preview_record(
        &book,
        &design,
        &artwork,
        &CoverMetadataSnapshot::from(&merge).digest(),
    )
    .unwrap();
    assert!(!panel_state(&book, directory.path()).unwrap().preview_stale);

    let state = set_artwork(&book, directory.path(), CoverArtworkSlot::Front, &second).unwrap();

    assert!(state.preview_stale);
}

#[test]
fn a_preview_record_without_metadata_identity_is_stale() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    let previews = cover_artifacts::preview_dir(&book).unwrap();
    std::fs::write(previews.join("front.png"), b"preview").unwrap();
    let design = CoverDesignLibrary::new(directory.path())
        .digest("canonical")
        .unwrap();
    let (artwork, _) = cover_artwork::digests(&book);
    std::fs::write(
        previews.join("front.json"),
        serde_json::json!({
            "design_sha256": design,
            "front_artwork_sha256": artwork,
        })
        .to_string(),
    )
    .unwrap();

    assert!(
        panel_state(&book, directory.path()).unwrap().preview_stale,
        "a record from before metadata identity existed cannot be adopted blindly"
    );
}

#[test]
fn a_stored_wrap_preview_is_matched_to_its_profile() {
    use iriebook::utilities::types::PdfPageProfile::{Bookbite, Draft2Digital};

    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    let profile_dir = cover_artifacts::profile_wrap_dir(&book, Draft2Digital, true).unwrap();
    let path = profile_dir.join("wrap-preview.pdf");
    std::fs::write(&path, b"pdf").unwrap();

    let matching = profile_panel_state(&book, directory.path(), Draft2Digital).unwrap();
    assert_eq!(
        matching.wrap_preview_path.as_deref(),
        Some(path.to_str().unwrap())
    );
    assert!(matching.wrap_preview_revision.is_some());
    let other = profile_panel_state(&book, directory.path(), Bookbite).unwrap();
    assert_eq!(other.wrap_preview_path, None);

    let legacy_path = cover_artifacts::preview_dir(&book)
        .unwrap()
        .join("wrap-preview.pdf");
    std::fs::write(&legacy_path, b"legacy").unwrap();
    let legacy = panel_state(&book, directory.path()).unwrap();
    assert_eq!(
        legacy.wrap_preview_path.as_deref(),
        Some(legacy_path.to_str().unwrap())
    );
    let profile_legacy = profile_panel_state(&book, directory.path(), Bookbite).unwrap();
    assert_eq!(profile_legacy.wrap_preview_path, None);
}

fn write_profile_isbn(
    directory: &TempDir,
    profile: iriebook::utilities::types::PdfPageProfile,
    isbn: &str,
) {
    let profile_dir = directory
        .path()
        .join("profiles")
        .join("pdf")
        .join(profile.path_key());
    std::fs::create_dir_all(&profile_dir).unwrap();
    let document = serde_json::json!({
        "id": profile,
        "label": "Bookbite",
        "page": { "width": "148mm", "height": "210mm" },
        "copyright": {
            "type": "biblioteca_nationala_romaniei",
            "author_heading": "Doe, Jane",
            "title": "Synthetic Title",
            "title_suffix": " / Synthetic Author",
            "isbn": isbn,
            "catalog_number": "821.0"
        },
        "identifier_display": "biblioteca_nationala_romaniei",
        "readonly": true
    });
    std::fs::write(profile_dir.join("profile.json"), document.to_string()).unwrap();
}

fn write_metadata_isbn(directory: &TempDir, isbn: &str) {
    std::fs::write(
        directory.path().join("metadata.yaml"),
        format!(
            "title: Synthetic Title\nauthor: Synthetic Author\nidentifier:\n  - scheme: ISBN-13\n    text: {isbn}\n"
        ),
    )
    .unwrap();
}

#[test]
fn a_print_profile_isbn_wins_for_its_own_wrap_and_others_fall_back() {
    use iriebook::utilities::types::PdfPageProfile::{Bookbite, Draft2Digital};

    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    write_metadata_isbn(&directory, "978-0-306-40615-7");
    write_profile_isbn(&directory, Bookbite, "978-0-00-000000-2");

    assert_eq!(
        wrap_merge_fields(&book, Some(Bookbite))
            .unwrap()
            .isbn
            .as_deref(),
        Some("978-0-00-000000-2"),
        "the Bookbite wrap prints the Bookbite edition's own ISBN"
    );
    assert_eq!(
        wrap_merge_fields(&book, Some(Draft2Digital))
            .unwrap()
            .isbn
            .as_deref(),
        Some("978-0-306-40615-7"),
        "a profile without its own ISBN falls back to edition metadata"
    );
}

#[test]
fn an_invalid_print_profile_isbn_falls_back_to_metadata_silently() {
    use iriebook::utilities::types::PdfPageProfile::Bookbite;

    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    write_metadata_isbn(&directory, "978-0-306-40615-7");
    write_profile_isbn(&directory, Bookbite, "978-0-00-000000-0");

    assert_eq!(
        wrap_merge_fields(&book, Some(Bookbite))
            .unwrap()
            .isbn
            .as_deref(),
        Some("978-0-306-40615-7")
    );
}

#[test]
fn editing_the_print_profile_isbn_makes_its_wrap_export_out_of_date() {
    use iriebook::utilities::types::PdfPageProfile::Bookbite;

    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    save_profile_setup(&book, directory.path(), Bookbite, &setup_input()).unwrap();
    write_profile_isbn(&directory, Bookbite, "978-0-00-000000-2");
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });

    let exported = export_profile_wrap(&workflow, &book, Bookbite, 320).unwrap();
    assert_eq!(exported.panel.export_state, "current");

    write_profile_isbn(&directory, Bookbite, "978-0-00-000000-9");
    let state = profile_panel_state(&book, directory.path(), Bookbite).unwrap();
    assert_eq!(
        state.export_state, "out_of_date",
        "the printed ISBN is part of what the export recorded"
    );
}

#[test]
fn a_stored_front_preview_reports_its_content_identity() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    let previews = cover_artifacts::preview_dir(&book).unwrap();
    std::fs::create_dir_all(&previews).unwrap();
    let path = previews.join("front.png");
    RgbaImage::from_pixel(20, 30, Rgba([1, 2, 3, 255]))
        .save(&path)
        .unwrap();

    let state = panel_state(&book, directory.path()).unwrap();

    assert_eq!(state.preview_path.as_deref(), Some(path.to_str().unwrap()));
    assert!(state.preview_revision.is_some());
    assert_eq!(
        state.preview_content_sha256,
        Some(cover_artifacts::preview_content_sha256(&path).unwrap())
    );
}

fn write_pdf(path: &std::path::Path, pages: usize) {
    use lopdf::{Document, Object, dictionary};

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
    document.save(path).unwrap();
}

#[test]
fn an_unconfigured_profile_starts_from_industry_defaults() {
    use iriebook::utilities::types::PdfPageProfile::Bookbite;

    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);

    let setup = profile_panel_state(&book, directory.path(), Bookbite)
        .unwrap()
        .setup
        .unwrap();

    assert_eq!(setup.printer, "Bookbite");
    assert_eq!(setup.binding, "perfect_bound");
    assert!(setup.interior_paper.is_empty());
    assert!(setup.cover_stock.is_empty());
    assert!(setup.cover_finish.is_empty());
    assert_eq!(setup.trim_width_mm, 148.0);
    assert_eq!(setup.trim_height_mm, 210.0);
    assert_eq!(setup.bleed_mm, 3.0);
    assert_eq!(setup.fold_safety_mm, 2.5);
    assert_eq!(setup.minimum_spine_lettering_mm, 6.0);
    assert_eq!(setup.spine_mode, "leaf_caliper");
    assert_eq!(setup.leaf_caliper_mm, Some(0.1334));
    assert_eq!(setup.allowance_mm, Some(1.0));
    assert_eq!(setup.page_count, None);
}

#[test]
fn the_generated_profile_pdf_supplies_the_page_count() {
    use iriebook::utilities::types::PdfPageProfile::Bookbite;

    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    let path = iriebook::resource_access::file::get_profile_pdf_path(&book, Bookbite).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    write_pdf(&path, 17);

    let setup = profile_panel_state(&book, directory.path(), Bookbite)
        .unwrap()
        .setup
        .unwrap();

    assert_eq!(setup.page_count, Some(17));
    assert_eq!(setup.spine_mode, "leaf_caliper");
    assert_eq!(setup.leaf_caliper_mm, Some(0.1334));
}

#[test]
fn a_full_wrap_export_is_current_without_using_the_front_picture() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    std::fs::write(directory.path().join("cover-wrap.jpg"), b"wrap").unwrap();
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });

    let exported = export_wrap(&workflow, &book, 320).unwrap();
    assert_eq!(exported.panel.export_state, "current");

    let snapshot = load_cover_state(&book)
        .unwrap()
        .unwrap()
        .receipts
        .last_export
        .unwrap()
        .snapshot;
    assert!(
        snapshot.front_artwork_sha256.is_empty(),
        "the full-only wrap must not record the front digest"
    );
    assert_eq!(
        snapshot.wrap_artwork_sha256,
        iriebook::utilities::hash::sha256_hex_bytes(b"wrap")
    );
}

#[test]
fn the_profile_page_count_refreshes_without_saving_the_print_setup() {
    use iriebook::utilities::types::PdfPageProfile::Bookbite;

    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    let path = iriebook::resource_access::file::get_profile_pdf_path(&book, Bookbite).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    write_pdf(&path, 17);

    let first = profile_panel_state(&book, directory.path(), Bookbite).unwrap();
    assert_eq!(first.detected_page_count, Some(17));
    assert_eq!(first.setup.unwrap().page_count, Some(17));

    write_pdf(&path, 23);
    assert_eq!(read_profile_page_count(&book, Bookbite).unwrap(), Some(23));

    let refreshed = profile_panel_state(&book, directory.path(), Bookbite).unwrap();
    assert_eq!(refreshed.detected_page_count, Some(23));
    assert_eq!(refreshed.setup.unwrap().page_count, Some(23));
    assert_eq!(
        load_cover_config(&book)
            .unwrap()
            .unwrap()
            .interior_page_count,
        Some(320),
        "refreshing the environment value must not save the print setup"
    );
}

#[test]
fn a_profile_render_prefers_the_generated_pdf_count_over_a_stale_request() {
    use iriebook::utilities::types::PdfPageProfile::Bookbite;

    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    save_profile_setup(&book, directory.path(), Bookbite, &setup_input()).unwrap();
    let path = iriebook::resource_access::file::get_profile_pdf_path(&book, Bookbite).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    write_pdf(&path, 17);
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });

    let preview = preview_wrap_for(&workflow, &book, 320, Some(Bookbite)).unwrap();
    assert_eq!(preview.page_count, 17);
    assert_eq!(preview.detected_page_count, Some(17));

    let exported = export_profile_wrap(&workflow, &book, Bookbite, 320).unwrap();
    let state = load_cover_state(&book).unwrap().unwrap();
    let snapshot = state.receipts.pdf_profiles[&Bookbite]
        .last_export
        .as_ref()
        .unwrap()
        .snapshot
        .clone();

    assert_eq!(snapshot.page_count, 17);
    assert_eq!(exported.panel.setup.unwrap().page_count, Some(17));
}

#[test]
fn a_profile_preview_without_a_pdf_reports_the_requested_fallback() {
    use iriebook::utilities::types::PdfPageProfile::Bookbite;

    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    save_profile_setup(&book, directory.path(), Bookbite, &setup_input()).unwrap();
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });

    let preview = preview_wrap_for(&workflow, &book, 320, Some(Bookbite)).unwrap();

    assert_eq!(preview.page_count, 320);
    assert_eq!(
        preview.detected_page_count, None,
        "a fallback count must not be labelled as read from the PDF"
    );
}

#[test]
fn a_regenerated_profile_pdf_makes_the_export_out_of_date_without_saving() {
    use iriebook::utilities::types::PdfPageProfile::Bookbite;

    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    save_profile_setup(&book, directory.path(), Bookbite, &setup_input()).unwrap();
    let path = iriebook::resource_access::file::get_profile_pdf_path(&book, Bookbite).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    write_pdf(&path, 17);
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });
    let exported = export_profile_wrap(&workflow, &book, Bookbite, 17).unwrap();
    assert_eq!(exported.panel.export_state, "current");

    write_pdf(&path, 23);
    let refreshed = profile_panel_state(&book, directory.path(), Bookbite).unwrap();
    assert_eq!(refreshed.detected_page_count, Some(23));
    assert_eq!(
        load_cover_config(&book).unwrap().unwrap().pdf_profiles[&Bookbite].interior_page_count,
        Some(17),
        "freshness must notice the PDF change without a setup save"
    );
    assert_eq!(refreshed.export_state, "out_of_date");

    std::fs::remove_file(&path).unwrap();
    let fallback = profile_panel_state(&book, directory.path(), Bookbite).unwrap();
    assert_eq!(fallback.detected_page_count, None);
    assert_eq!(fallback.export_state, "current");
}

#[test]
fn generate_wrap_reports_a_disposable_edge_proof_beside_the_wrap() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    std::fs::write(directory.path().join("cover-wrap.jpg"), b"wrap").unwrap();
    for name in [
        "cover-edge-top.jpg",
        "cover-edge-side.jpg",
        "cover-edge-bottom.jpg",
    ] {
        std::fs::write(directory.path().join(name), b"edge").unwrap();
    }
    let workflow = workflow_with_ready_edges(directory.path(), FakeWrap { warnings: vec![] });

    let preview = preview_wrap(&workflow, &book, 320).unwrap();

    assert!(preview.printed_edges_error.is_none());
    let proof = preview.printed_edges_path.expect("edge proof rendered");
    assert!(proof.contains("previews/printed-edges-preview.pdf"));
    assert!(std::path::Path::new(&proof).is_file());

    let state = panel_state(&book, directory.path()).unwrap();
    assert_eq!(
        state.printed_edges_state, "never_exported",
        "a proof must not be mistaken for the exported artifact"
    );
    assert_eq!(
        state.wrap_edges_preview_path.as_deref(),
        Some(proof.as_str())
    );
    assert!(
        !directory
            .path()
            .join(".iriebook/covers/exports/printed_edges.pdf")
            .exists()
    );
}

#[test]
fn generate_wrap_reports_an_edge_proof_failure_without_losing_the_wrap() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    save_template_and_setup(&book, &directory);
    std::fs::write(directory.path().join("cover-wrap.jpg"), b"wrap").unwrap();
    for name in [
        "cover-edge-top.jpg",
        "cover-edge-side.jpg",
        "cover-edge-bottom.jpg",
    ] {
        std::fs::write(directory.path().join(name), b"edge").unwrap();
    }
    let workflow = workflow(directory.path(), FakeWrap { warnings: vec![] });

    let preview = preview_wrap(&workflow, &book, 320).unwrap();

    assert!(std::path::Path::new(&preview.path).is_file());
    assert!(preview.printed_edges_path.is_none());
    assert!(preview.printed_edges_error.is_some());
}

fn standard_field_inputs() -> Vec<CoverFieldInput> {
    STANDARD_COVER_FIELDS
        .iter()
        .map(|name| CoverFieldInput {
            name: (*name).to_string(),
            value: String::new(),
            formatting: CoverFieldFormattingChoice::default_for(name),
        })
        .collect()
}

fn set_field_value(fields: &mut [CoverFieldInput], name: &str, value: &str) {
    fields
        .iter_mut()
        .find(|field| field.name == name)
        .expect("standard field row")
        .value = value.to_string();
}

fn set_field_formatting(
    fields: &mut [CoverFieldInput],
    name: &str,
    formatting: CoverFieldFormattingChoice,
) {
    fields
        .iter_mut()
        .find(|field| field.name == name)
        .expect("standard field row")
        .formatting = formatting;
}

#[test]
fn panel_state_exposes_standard_rows_with_defaults_and_custom_rows() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    std::fs::write(
        directory.path().join("metadata.yaml"),
        "title: Synthetic Title\nauthor: Synthetic Author\nbelongs-to-collection: Synthetic Series\ngroup-position: 2\n",
    )
    .unwrap();
    std::fs::write(directory.path().join("blurb.md"), "A synthetic blurb.\n").unwrap();
    std::fs::write(
        directory.path().join("cover.yaml"),
        "Title: Override Title\nVolume: Cartea I\nTagline:\n  value: Night\n  markdown: true\nFormattingOnly:\n  markdown: true\n",
    )
    .unwrap();

    let state = panel_state(&book, directory.path()).unwrap();
    let rows: Vec<_> = state
        .fields
        .iter()
        .map(|row| {
            (
                row.name.as_str(),
                row.kind,
                row.value.as_str(),
                row.default_value.as_str(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (
                "Title",
                CoverFieldKind::Standard,
                "Override Title",
                "Synthetic Title"
            ),
            ("Series", CoverFieldKind::Standard, "", "Synthetic Series"),
            ("Volume", CoverFieldKind::Standard, "Cartea I", "2"),
            ("SideVolume", CoverFieldKind::Standard, "", "II"),
            ("Author", CoverFieldKind::Standard, "", "Synthetic Author"),
            ("Blurb", CoverFieldKind::Standard, "", "A synthetic blurb."),
            ("FormattingOnly", CoverFieldKind::Custom, "", ""),
            ("Tagline", CoverFieldKind::Custom, "Night", ""),
        ]
    );
    let formatting = |name: &str| {
        state
            .fields
            .iter()
            .find(|row| row.name == name)
            .expect("field row")
            .formatting
            .clone()
    };
    assert_eq!(
        formatting("Title"),
        CoverFieldFormattingView {
            choice: CoverFieldFormattingChoice::Literal,
            markdown: false,
            uppercase: false,
        }
    );
    assert_eq!(
        formatting("Blurb"),
        CoverFieldFormattingView {
            choice: CoverFieldFormattingChoice::Markdown,
            markdown: true,
            uppercase: false,
        },
        "Blurb defaults markdown on"
    );
    assert_eq!(
        formatting("Tagline").choice,
        CoverFieldFormattingChoice::Markdown
    );
    assert_eq!(
        state.new_custom_formatting,
        CoverFieldFormattingView {
            choice: CoverFieldFormattingChoice::Literal,
            markdown: false,
            uppercase: false,
        }
    );
}

#[test]
fn saving_editor_fields_writes_overrides_custom_rows_and_preserves_formatting_without_defaults() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    std::fs::write(
        directory.path().join("metadata.yaml"),
        "title: Synthetic Title\nauthor: Synthetic Author\nbelongs-to-collection: Synthetic Series\ngroup-position: 2\n",
    )
    .unwrap();
    std::fs::write(directory.path().join("blurb.md"), "A synthetic blurb.\n").unwrap();
    let path = directory.path().join("cover.yaml");
    std::fs::write(
        &path,
        "Title:\n  markdown: true\n  style:\n    text-transform: uppercase\nTagline:\n  value: Old\n  markdown: true\nObsolete: Gone\n",
    )
    .unwrap();

    let mut inputs = standard_field_inputs();
    set_field_value(&mut inputs, "Title", "New Title");
    set_field_formatting(&mut inputs, "Title", CoverFieldFormattingChoice::Uppercase);
    set_field_value(&mut inputs, "Volume", "Cartea II");
    set_field_value(&mut inputs, "Blurb", "Cover blurb override");
    inputs.push(CoverFieldInput {
        name: "Tagline".into(),
        value: "New Tagline".into(),
        formatting: CoverFieldFormattingChoice::Markdown,
    });
    inputs.push(CoverFieldInput {
        name: "Imprint".into(),
        value: "Editura".into(),
        formatting: CoverFieldFormattingChoice::Literal,
    });
    inputs.push(CoverFieldInput {
        name: String::new(),
        value: String::new(),
        formatting: CoverFieldFormattingChoice::Literal,
    });

    let state = save_fields(&book, directory.path(), &inputs).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    for default in [
        "Synthetic Title",
        "Synthetic Series",
        "Synthetic Author",
        "A synthetic blurb",
    ] {
        assert!(
            !text.contains(default),
            "saving cover fields must not copy default {default:?}: {text}"
        );
    }
    let stored = cover_fields::load(&book).unwrap();
    let title = stored.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("New Title"));
    assert_eq!(title.markdown, Some(true));
    assert!(title.style.has_active_transform());
    assert_eq!(stored.standard_override("Volume"), Some("Cartea II"));
    assert_eq!(
        stored.standard_override("Blurb"),
        Some("Cover blurb override")
    );
    assert_eq!(stored.standard_override("Series"), None);
    assert_eq!(stored.standard_override("SideVolume"), None);
    let tagline = stored.get("Tagline").unwrap();
    assert_eq!(tagline.value.as_deref(), Some("New Tagline"));
    assert_eq!(tagline.markdown, Some(true));
    assert_eq!(
        stored
            .get("Imprint")
            .and_then(|entry| entry.value.as_deref()),
        Some("Editura")
    );
    assert!(stored.get("Obsolete").is_none());
    let row = |name: &str| {
        state
            .fields
            .iter()
            .find(|row| row.name == name)
            .expect("refreshed field row")
    };
    assert_eq!(row("Title").value, "New Title");
    assert_eq!(row("Title").default_value, "Synthetic Title");
    assert_eq!(row("SideVolume").value, "");
    assert_eq!(row("SideVolume").default_value, "II");
    assert_eq!(row("Tagline").value, "New Tagline");
    assert_eq!(row("Imprint").value, "Editura");
    assert!(state.fields.iter().all(|row| row.name != "Obsolete"));
}

#[test]
fn saving_editor_fields_clears_blank_standard_overrides_but_preserves_formatting() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let path = directory.path().join("cover.yaml");
    std::fs::write(
        &path,
        "Title:\n  value: Old Title\n  markdown: true\n  style:\n    text-transform: uppercase\nSeries: Old Series\nTagline: Old Tagline\n",
    )
    .unwrap();

    let mut inputs = standard_field_inputs();
    set_field_formatting(&mut inputs, "Title", CoverFieldFormattingChoice::Uppercase);
    let state = save_fields(&book, directory.path(), &inputs).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("Old Title"), "{text}");
    assert!(!text.contains("Old Series"), "{text}");
    assert!(!text.contains("Old Tagline"), "{text}");
    assert!(text.contains("text-transform: uppercase"), "{text}");
    assert!(text.contains("markdown: true"), "{text}");
    let stored = cover_fields::load(&book).unwrap();
    let title = stored.get("Title").unwrap();
    assert_eq!(title.value, None);
    assert_eq!(title.markdown, Some(true));
    assert!(title.style.has_active_transform());
    assert_eq!(stored.standard_override("Series"), None);
    assert!(stored.get("Series").is_none());
    assert!(stored.custom_entries().next().is_none());
    let row = |name: &str| {
        state
            .fields
            .iter()
            .find(|row| row.name == name)
            .expect("refreshed field row")
    };
    assert_eq!(row("Title").value, "");
    assert_eq!(row("Title").default_value, "Synthetic Title");
    assert_eq!(
        row("Title").formatting.choice,
        CoverFieldFormattingChoice::Uppercase
    );
    assert_eq!(row("Series").value, "");
    assert_eq!(row("Series").default_value, "");
}

#[test]
fn format_toggles_use_core_policy_and_save_sparse_exact_uppercase() {
    assert_eq!(
        toggle_field_formatting(
            CoverFieldFormattingChoice::Uppercase,
            CoverFieldFormattingToggle::Uppercase,
        ),
        CoverFieldFormattingView {
            choice: CoverFieldFormattingChoice::Markdown,
            markdown: true,
            uppercase: false,
        },
        "turning uppercase off leaves markdown on"
    );
    assert_eq!(
        toggle_field_formatting(
            CoverFieldFormattingChoice::Markdown,
            CoverFieldFormattingToggle::Uppercase,
        ),
        CoverFieldFormattingView {
            choice: CoverFieldFormattingChoice::Uppercase,
            markdown: true,
            uppercase: true,
        },
        "enabling uppercase enables markdown"
    );
    assert_eq!(
        toggle_field_formatting(
            CoverFieldFormattingChoice::Uppercase,
            CoverFieldFormattingToggle::Markdown,
        ),
        CoverFieldFormattingView {
            choice: CoverFieldFormattingChoice::Literal,
            markdown: false,
            uppercase: false,
        },
        "turning markdown off also leaves uppercase"
    );

    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let path = directory.path().join("cover.yaml");
    let mut inputs = standard_field_inputs();
    set_field_value(&mut inputs, "Title", "Cover title");
    set_field_formatting(&mut inputs, "Title", CoverFieldFormattingChoice::Uppercase);
    set_field_formatting(&mut inputs, "Blurb", CoverFieldFormattingChoice::Uppercase);
    let state = save_fields(&book, directory.path(), &inputs).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("text-transform: uppercase"), "{text}");
    assert!(!text.contains("uppercase: true"), "{text}");
    let stored = cover_fields::load(&book).unwrap();
    let title = stored.get("Title").unwrap();
    assert_eq!(title.markdown, Some(true));
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));
    let blurb = stored.get("Blurb").unwrap();
    assert_eq!(blurb.markdown, None, "Blurb markdown on is the default");
    assert_eq!(blurb.style.text_transform, Some(TextTransform::Uppercase));
    let row = |name: &str| {
        state
            .fields
            .iter()
            .find(|row| row.name == name)
            .expect("refreshed field row")
            .formatting
            .clone()
    };
    assert_eq!(row("Title").choice, CoverFieldFormattingChoice::Uppercase);
    assert!(row("Title").markdown && row("Title").uppercase);
    assert_eq!(row("Blurb").choice, CoverFieldFormattingChoice::Uppercase);
    assert_eq!(row("Series").choice, CoverFieldFormattingChoice::Literal);

    set_field_value(&mut inputs, "Title", "");
    set_field_value(&mut inputs, "Blurb", "");
    set_field_formatting(
        &mut inputs,
        "Title",
        CoverFieldFormattingChoice::Uppercase.toggled(CoverFieldFormattingToggle::Uppercase),
    );
    set_field_formatting(
        &mut inputs,
        "Blurb",
        CoverFieldFormattingChoice::Uppercase.toggled(CoverFieldFormattingToggle::Uppercase),
    );
    let after = save_fields(&book, directory.path(), &inputs).unwrap();
    let stored = cover_fields::load(&book).unwrap();
    let title = stored.get("Title").unwrap();
    assert_eq!(title.value, None);
    assert_eq!(title.markdown, Some(true));
    assert_eq!(
        title.style.text_transform, None,
        "uppercase off leaves markdown on"
    );
    assert!(
        stored.get("Blurb").is_none(),
        "Blurb back to its default markdown stores no deviation"
    );
    let row = |name: &str| {
        after
            .fields
            .iter()
            .find(|row| row.name == name)
            .expect("refreshed field row")
            .formatting
            .clone()
    };
    assert_eq!(row("Title").choice, CoverFieldFormattingChoice::Markdown);
    assert!(row("Title").markdown && !row("Title").uppercase);
    assert_eq!(row("Blurb").choice, CoverFieldFormattingChoice::Markdown);

    set_field_formatting(&mut inputs, "Title", CoverFieldFormattingChoice::Literal);
    let literal = save_fields(&book, directory.path(), &inputs).unwrap();
    let stored = cover_fields::load(&book).unwrap();
    assert!(
        stored.get("Title").is_none(),
        "literal default Title keeps no formatting deviation"
    );
    assert_eq!(
        literal
            .fields
            .iter()
            .find(|row| row.name == "Title")
            .unwrap()
            .formatting
            .choice,
        CoverFieldFormattingChoice::Literal
    );
}

#[test]
fn saving_editor_fields_refuses_invalid_rows_without_writing() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let path = directory.path().join("cover.yaml");
    std::fs::write(&path, "Title: Existing\n").unwrap();
    let before = std::fs::read(&path).unwrap();

    let mut duplicate_standard = standard_field_inputs();
    duplicate_standard.push(CoverFieldInput {
        name: " Title ".into(),
        value: "Shadow".into(),
        formatting: CoverFieldFormattingChoice::Literal,
    });
    let failure = save_fields(&book, directory.path(), &duplicate_standard).unwrap_err();
    assert_eq!(failure.code, "invalid_cover_fields");
    assert!(
        failure.message.contains("standard cover field"),
        "{}",
        failure.message
    );
    assert!(
        failure.message.contains("more than once"),
        "{}",
        failure.message
    );

    let mut duplicate_custom = standard_field_inputs();
    duplicate_custom.push(CoverFieldInput {
        name: "Tagline".into(),
        value: "One".into(),
        formatting: CoverFieldFormattingChoice::Literal,
    });
    duplicate_custom.push(CoverFieldInput {
        name: " Tagline ".into(),
        value: "Two".into(),
        formatting: CoverFieldFormattingChoice::Literal,
    });
    let failure = save_fields(&book, directory.path(), &duplicate_custom).unwrap_err();
    assert_eq!(failure.code, "invalid_cover_fields");
    assert!(
        failure.message.contains("more than once"),
        "{}",
        failure.message
    );

    let mut reserved = standard_field_inputs();
    reserved.push(CoverFieldInput {
        name: "ISBNBarcode".into(),
        value: "override.png".into(),
        formatting: CoverFieldFormattingChoice::Literal,
    });
    let failure = save_fields(&book, directory.path(), &reserved).unwrap_err();
    assert_eq!(failure.code, "invalid_cover_fields");
    assert!(failure.message.contains("reserved"), "{}", failure.message);

    let mut missing_standard = standard_field_inputs();
    missing_standard.retain(|field| field.name != "Title");
    let failure = save_fields(&book, directory.path(), &missing_standard).unwrap_err();
    assert_eq!(failure.code, "invalid_cover_fields");
    assert!(
        failure.message.contains("Missing standard"),
        "{}",
        failure.message
    );

    assert_eq!(
        std::fs::read(&path).unwrap(),
        before,
        "a refused save must leave cover.yaml untouched"
    );
}
