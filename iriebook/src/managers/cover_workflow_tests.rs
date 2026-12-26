use super::*;
use crate::managers::printed_edges::PrintedEdgesExporter;
use crate::resource_access::barcode::{BarcodeRenderError, BarcodeRenderer, PngBarcodeRenderer};
use crate::resource_access::cover_store::{
    config_path, cover_root, load_cover_state, save_cover_config,
};
use crate::resource_access::designcraft::{
    DesignCraftArchive, DesignCraftMergeSummary, DesignCraftPdfValidation, DesignCraftPngRender,
    DesignCraftPreflight, DesignCraftPreflightIssue, DesignCraftVersion, DesignCraftWrapRender,
    DesignCraftWrapWarning, DesignCraftWrapWarningKind,
};
use crate::resource_access::edge_artwork::StagedEdgeArtwork;
use crate::resource_access::printed_edges::DesignCraftPrintedEdgesRenderer;
use crate::resource_access::printed_edges::PrintedEdgesRender;
use crate::utilities::barcode::BarcodeTilePlan;
use crate::utilities::cover_storage::{
    COVER_GEOMETRY_VERSION, COVER_RENDER_CONTRACT_VERSION, CoverConfig, CoverDesignRef,
    CoverExportState, CoverMetadataSnapshot, CoverPrintSetup, cover_printed_edges_state,
};
use crate::utilities::cover_template::{
    FRONT_ARTWORK_FIELD, TemplatePanelFact, TemplatePlaceholderAnchor, TemplatePlaceholderFact,
    TemplatePlaceholderRole, WRAP_ARTWORK_FIELD,
};
use crate::utilities::error::IrieBookError;
use crate::utilities::print_cover::{Bleed, InteriorFacts, PanelRole, PaperTrim};
use crate::utilities::printed_edges::PrintedEdgesPlan;
use image::{Rgba, RgbaImage};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

struct FakeEdges;

impl DesignCraftPrintedEdgesRenderer for FakeEdges {
    fn render_printed_edges_pdf(
        &self,
        _images: &StagedEdgeArtwork,
        _plan: &PrintedEdgesPlan,
        _output: &Path,
        _title: &str,
        _author: &str,
    ) -> Result<PrintedEdgesRender, IrieBookError> {
        Err(IrieBookError::DesignCraftCommand(
            "no fake edge render configured".to_string(),
        ))
    }
}

fn edges_exporter() -> Arc<PrintedEdgesExporter> {
    Arc::new(PrintedEdgesExporter::new(Arc::new(FakeEdges)))
}

#[derive(Clone, Debug, Default)]
struct CapturedEdges {
    pages: usize,
    bleed_mm: f64,
    top_mm: f64,
    side_height_mm: f64,
}

#[derive(Default)]
struct FakeEdgeRender {
    fail: bool,
    captured: Arc<Mutex<Option<CapturedEdges>>>,
}

impl DesignCraftPrintedEdgesRenderer for FakeEdgeRender {
    fn render_printed_edges_pdf(
        &self,
        _images: &StagedEdgeArtwork,
        plan: &PrintedEdgesPlan,
        output: &Path,
        _title: &str,
        _author: &str,
    ) -> Result<PrintedEdgesRender, IrieBookError> {
        *self.captured.lock().unwrap() = Some(CapturedEdges {
            pages: plan.pages.len(),
            bleed_mm: plan.bleed_mm(),
            top_mm: plan.pages[0].height_mm,
            side_height_mm: plan.pages[1].height_mm,
        });
        if self.fail {
            return Err(IrieBookError::DesignCraftCommand(
                "edge render failed".to_string(),
            ));
        }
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

fn edges_exporter_with(render: FakeEdgeRender) -> Arc<PrintedEdgesExporter> {
    Arc::new(PrintedEdgesExporter::new(Arc::new(render)))
}

fn install_full_wrap_and_edges(book: &std::path::Path) {
    let root = std::path::Path::new(book).parent().unwrap();
    std::fs::write(root.join("cover-wrap.jpg"), b"wrap").unwrap();
    for (name, bytes) in [
        ("cover-edge-top.jpg", b"top".as_slice()),
        ("cover-edge-side.jpg", b"side".as_slice()),
        ("cover-edge-bottom.jpg", b"bottom".as_slice()),
    ] {
        std::fs::write(root.join(name), bytes).unwrap();
    }
}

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
                bounds_pt: Some([450.0, 89.0, 462.0, 493.0]),
            },
        ],
        story_ids: vec![],
        fields: vec![
            crate::utilities::cover_template::TemplateField {
                name: "Title".into(),
                uses: 2,
            },
            crate::utilities::cover_template::TemplateField {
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

#[derive(Default)]
struct FakePreflight {
    issues: Vec<DesignCraftPreflightIssue>,
}

impl DesignCraftPreflightAccess for FakePreflight {
    fn preflight_template(&self, _template: &Path) -> Result<DesignCraftPreflight, IrieBookError> {
        let count = |severity: &str| {
            self.issues
                .iter()
                .filter(|issue| issue.severity.eq_ignore_ascii_case(severity))
                .count() as u32
        };
        Ok(DesignCraftPreflight {
            errors: count("error"),
            warnings: count("warning"),
            issues: self.issues.clone(),
        })
    }
}

#[derive(Default)]
struct FakeFront {
    overset_stories: u32,
}

impl DesignCraftFrontRenderer for FakeFront {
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
                overset_stories: self.overset_stories,
                warnings: vec![],
            },
            staging_warnings: vec![],
        })
    }
}

#[derive(Default)]
struct FakeWrap {
    warnings: Vec<DesignCraftWrapWarning>,
    valid: bool,
    overset_stories: u32,
    overset_details: Vec<String>,
    captured: Arc<Mutex<Option<CapturedWrapMerge>>>,
}

#[derive(Clone, Debug, Default)]
struct CapturedWrapMerge {
    front: Option<std::path::PathBuf>,
    wrap: Option<std::path::PathBuf>,
    barcode_path: Option<std::path::PathBuf>,
    barcode_size: Option<(u32, u32)>,
}
impl DesignCraftWrapRenderer for FakeWrap {
    fn render_wrap_pdf(
        &self,
        _template: &Path,
        output: &Path,
        merge: &CoverMergeFields,
        _inspection: &DesignCraftInspection,
        _plan: &crate::utilities::print_cover::WrapTransformPlan,
    ) -> Result<DesignCraftWrapRender, IrieBookError> {
        let barcode_size = merge
            .isbn_barcode
            .as_ref()
            .and_then(|path| image::image_dimensions(path).ok());
        *self.captured.lock().unwrap() = Some(CapturedWrapMerge {
            front: merge.front_artwork.clone(),
            wrap: merge.wrap_artwork.clone(),
            barcode_path: merge.isbn_barcode.clone(),
            barcode_size,
        });
        std::fs::write(output, b"%PDF-1.4\n").unwrap();
        Ok(DesignCraftWrapRender {
            path: output.to_path_buf(),
            pages: 1,
            overset_stories: self.overset_stories,
            overset_details: self.overset_details.clone(),
            warnings: self.warnings.clone(),
            validation: DesignCraftPdfValidation {
                standard: "PDF/X-1a:2003".into(),
                valid: self.valid,
                issues: if self.valid {
                    vec![]
                } else {
                    vec!["invalid".into()]
                },
                warnings: vec![],
            },
            staging_warnings: vec![],
        })
    }
}

struct FailingBarcode;

impl BarcodeRenderer for FailingBarcode {
    fn render_tile(
        &self,
        _tile: &BarcodeTilePlan,
        _output: &Path,
    ) -> Result<(), BarcodeRenderError> {
        Err(BarcodeRenderError::Font("forced barcode failure".into()))
    }
}

struct UnavailableInspector;

impl DesignCraftInspector for UnavailableInspector {
    fn executable_version(&self) -> Result<DesignCraftVersion, IrieBookError> {
        Err(IrieBookError::DesignCraftUnavailable(
            "could not launch designcraft-cli".into(),
        ))
    }

    fn inspect_template(&self, _template: &Path) -> Result<DesignCraftInspection, IrieBookError> {
        Err(IrieBookError::DesignCraftUnavailable(
            "could not launch designcraft-cli".into(),
        ))
    }
}

#[test]
fn association_reports_a_missing_executable_distinctly() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    std::fs::create_dir_all(directory.path().join("designs")).unwrap();
    std::fs::write(
        directory.path().join("designs/canonical.designcraft"),
        b"design",
    )
    .unwrap();
    let workflow = CoverWorkflow::new(
        Arc::new(UnavailableInspector),
        Arc::new(FakePreflight::default()),
        Arc::new(FakeFront::default()),
        Arc::new(FakeWrap::default()),
        Arc::new(PngBarcodeRenderer),
        Arc::new(OperatorInteriorFacts),
        edges_exporter(),
        directory.path().to_path_buf(),
    );

    let error = workflow.associate_design(&book, "canonical").unwrap_err();
    assert_eq!(error.code(), "missing_executable", "{error}");
}

#[test]
fn preview_distinguishes_no_design_from_missing_design() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let workflow = workflow(directory.path(), FakeWrap::default());

    let error = workflow.preview_ebook_front(&book, &merge).unwrap_err();
    assert_eq!(error.code(), "no_design", "{error}");

    let (book, _work) = setup(&directory);
    std::fs::remove_file(directory.path().join("designs/canonical.designcraft")).unwrap();
    let error = workflow.preview_ebook_front(&book, &merge).unwrap_err();
    assert_eq!(error.code(), "missing_design", "{error}");
    assert_eq!(
        error.to_string(),
        "The chosen cover design is missing from the workspace"
    );
}

fn setup(directory: &TempDir) -> (std::path::PathBuf, std::path::PathBuf) {
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let workspace = directory.path();
    std::fs::write(workspace.join("cover.jpg"), b"front").unwrap();
    std::fs::create_dir_all(workspace.join("designs")).unwrap();
    let design_bytes = b"fixture";
    std::fs::write(
        workspace.join("designs/canonical.designcraft"),
        design_bytes,
    )
    .unwrap();
    let design = CoverDesignRef {
        name: "canonical".to_string(),
        sha256: crate::utilities::hash::sha256_hex_bytes(design_bytes),
    };
    let setup = CoverPrintSetup {
        binding: PaperbackBinding::PerfectBound,
        printer: "Printer".into(),
        interior_paper: "Paper".into(),
        cover_stock: "Stock".into(),
        cover_finish: "Matte".into(),
        trim_mm: PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        bleed_mm: Bleed::all(3.175),
        fold_safety_mm: 5.0,
        minimum_spine_lettering_mm: 6.35,
        spine: SpineWidth::Direct { width_mm: 19.05 },
        use_front_artwork_on_wrap: false,
    };
    save_cover_config(&book, &CoverConfig::new(design, setup)).unwrap();
    (book, directory.path().join("work"))
}

fn workflow(workspace: &std::path::Path, wrap: FakeWrap) -> CoverWorkflow {
    workflow_with(workspace, inspection(), wrap)
}

fn workflow_with(
    workspace: &std::path::Path,
    inspection: DesignCraftInspection,
    wrap: FakeWrap,
) -> CoverWorkflow {
    workflow_with_front(workspace, inspection, FakeFront::default(), wrap)
}

fn workflow_with_front(
    workspace: &std::path::Path,
    inspection: DesignCraftInspection,
    front: FakeFront,
    wrap: FakeWrap,
) -> CoverWorkflow {
    workflow_with_edges(workspace, inspection, front, wrap, edges_exporter())
}

fn workflow_with_edges(
    workspace: &std::path::Path,
    inspection: DesignCraftInspection,
    front: FakeFront,
    wrap: FakeWrap,
    edges: Arc<PrintedEdgesExporter>,
) -> CoverWorkflow {
    CoverWorkflow::new(
        Arc::new(FakeInspector(inspection)),
        Arc::new(FakePreflight::default()),
        Arc::new(front),
        Arc::new(wrap),
        Arc::new(PngBarcodeRenderer),
        Arc::new(OperatorInteriorFacts),
        edges,
        workspace.to_path_buf(),
    )
}

fn workflow_with_preflight(
    workspace: &std::path::Path,
    preflight: FakePreflight,
    wrap: FakeWrap,
) -> CoverWorkflow {
    CoverWorkflow::new(
        Arc::new(FakeInspector(inspection())),
        Arc::new(preflight),
        Arc::new(FakeFront::default()),
        Arc::new(wrap),
        Arc::new(PngBarcodeRenderer),
        Arc::new(OperatorInteriorFacts),
        edges_exporter(),
        workspace.to_path_buf(),
    )
}

#[test]
fn previews_and_adopts_a_cropped_front() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let workflow = workflow(
        directory.path(),
        FakeWrap {
            warnings: vec![],
            valid: true,
            ..Default::default()
        },
    );

    let preview = workflow.preview_ebook_front(&book, &merge).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));
    assert_eq!(image::image_dimensions(&preview.path).unwrap(), (864, 1296));

    let adopted = workflow.adopt_ebook_front(&book, &preview.path).unwrap();
    assert!(adopted.is_file());
    assert_eq!(adopted.file_name().unwrap(), "cover.jpg");
}

#[test]
fn the_ebook_crop_follows_the_authored_trim_and_bleed_not_the_printer_setup() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    // The printer wants more bleed than the template was authored with. The
    // ebook front is cropped from the authored document, so it must not shift.
    let mut config = load_cover_config(&book).unwrap().expect("config");
    config.print_setup.bleed_mm = Bleed::all(20.0);
    config.print_setup.trim_mm = PaperTrim {
        width_mm: 148.0,
        height_mm: 210.0,
    };
    save_cover_config(&book, &config).unwrap();

    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let workflow = workflow(
        directory.path(),
        FakeWrap {
            warnings: vec![],
            valid: true,
            ..Default::default()
        },
    );
    let preview = workflow.preview_ebook_front(&book, &merge).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));
}

#[test]
fn exports_a_wrap_and_keeps_last_good_on_failure() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let successful = workflow(
        directory.path(),
        FakeWrap {
            warnings: vec![],
            valid: true,
            ..Default::default()
        },
    );
    let result = successful.export_wrap(&book, &merge, Some(320)).unwrap();
    assert!(result.path.is_file());
    let first = std::fs::read(&result.path).unwrap();
    let state = load_cover_state(&book).unwrap().expect("state");
    let first_snapshot = state.receipts.last_export.unwrap().snapshot;

    let failing = workflow(
        directory.path(),
        FakeWrap {
            warnings: vec![DesignCraftWrapWarning {
                kind: DesignCraftWrapWarningKind::Overset,
                message: "page 1: the spine title does not fit".into(),
            }],
            valid: true,
            ..Default::default()
        },
    );
    let error = failing.export_wrap(&book, &merge, Some(320)).unwrap_err();
    assert_eq!(error.code(), "overset");
    assert_eq!(std::fs::read(&result.path).unwrap(), first);
    assert_eq!(
        load_cover_state(&book)
            .unwrap()
            .unwrap()
            .receipts
            .last_export
            .unwrap()
            .snapshot,
        first_snapshot
    );
    assert_eq!(first_snapshot.page_count, 320);
    assert_eq!(first_snapshot.geometry_version, COVER_GEOMETRY_VERSION);
    assert_eq!(
        first_snapshot.render_contract_version,
        COVER_RENDER_CONTRACT_VERSION
    );
    assert_eq!(first_snapshot.metadata, CoverMetadataSnapshot::from(&merge));
    assert!(config_path(&book).is_file());
}

#[test]
fn wrap_export_writes_measurement_sidecar_and_preview_does_not() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let initial = workflow(
        directory.path(),
        FakeWrap {
            valid: true,
            ..Default::default()
        },
    );
    let measurements = cover_root(&book).join("exports/wrap-measurements.txt");

    initial.preview_wrap(&book, &merge, Some(320)).unwrap();
    assert!(
        !measurements.exists(),
        "preview must not write the measurement sidecar"
    );

    let result = initial.export_wrap(&book, &merge, Some(320)).unwrap();
    assert!(result.path.is_file());
    assert!(measurements.is_file());
    let report = std::fs::read_to_string(&measurements).unwrap();
    for expected in [
        "Cover schematic (unfolded back - spine - front)",
        "Schematic key",
        " 1. Media width (with bleed): 330.200 mm (936.000 pt)",
        " 7. Spine width: 19.050 mm (54.000 pt)",
        "11. Spine safe area:",
        "Title: Synthetic Title",
        "Author: Synthetic Author",
        "Spine source: Printer-given width",
        "Spine: 19.050 mm (54.000 pt)",
        "Media (with bleed): 330.200 × 234.950 mm (936.000 × 666.000 pt)",
        "Derived MediaBox / BleedBox: [0.000, 0.000, 936.000, 666.000] pt",
        "Derived TrimBox: [9.000, 9.000, 927.000, 657.000] pt",
    ] {
        assert!(report.contains(expected), "missing {expected:?}\n{report}");
    }
    let last = load_cover_state(&book)
        .unwrap()
        .unwrap()
        .receipts
        .last_export
        .unwrap();
    assert!(report.contains(&format!("Exported at: {}", last.exported_at)));
    assert!(!report.contains("Printed edges"));
    let good = std::fs::read(&measurements).unwrap();

    let failing = workflow(
        directory.path(),
        FakeWrap {
            warnings: vec![DesignCraftWrapWarning {
                kind: DesignCraftWrapWarningKind::Overset,
                message: "spine title does not fit".into(),
            }],
            valid: true,
            ..Default::default()
        },
    );
    let error = failing.export_wrap(&book, &merge, Some(320)).unwrap_err();
    assert_eq!(error.code(), "overset");
    assert_eq!(
        std::fs::read(&measurements).unwrap(),
        good,
        "a failed export must leave the previous measurement sidecar untouched"
    );
}

#[test]
fn profile_wrap_export_writes_its_measurement_sidecar_with_printed_edges() {
    use crate::utilities::print_defaults;
    use crate::utilities::types::PdfPageProfile;

    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    install_full_wrap_and_edges(&book);
    let setup = print_defaults::for_profile(PdfPageProfile::Bookbite, Some(400));
    crate::resource_access::cover_store::save_profile_wrap(
        &book,
        PdfPageProfile::Bookbite,
        setup,
        Some(400),
    )
    .unwrap();
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let workflow = workflow_with_edges(
        directory.path(),
        inspection(),
        FakeFront::default(),
        FakeWrap {
            valid: true,
            ..Default::default()
        },
        edges_exporter_with(FakeEdgeRender::default()),
    );

    let result = workflow
        .export_wrap_for(&book, &merge, Some(400), Some(PdfPageProfile::Bookbite))
        .unwrap();
    assert!(result.path.ends_with("exports/bookbite/wrap.pdf"));
    let measurements = cover_root(&book).join("exports/bookbite/wrap-measurements.txt");
    assert!(measurements.is_file());
    let report = std::fs::read_to_string(&measurements).unwrap();
    for expected in [
        "Profile: Bookbite (bookbite)",
        "Export PDF: .iriebook/covers/exports/bookbite/wrap.pdf",
        "Measurements file: .iriebook/covers/exports/bookbite/wrap-measurements.txt",
        "Spine source: Leaf caliper",
        "Formula: 400 pages × (0.133 mm (0.378 pt) / 2) + 1.000 mm (2.835 pt) = 27.680 mm (78.463 pt)",
        "Printed edges",
        "Page order: top, side, bottom",
        "Top edge:",
        "  Face (trim): 148.000 × 27.680 mm (419.528 × 78.463 pt)",
        "  Derived MediaBox / BleedBox:",
    ] {
        assert!(report.contains(expected), "missing {expected:?}\n{report}");
    }
}

#[test]
fn a_full_wrap_with_all_three_edges_exports_printed_edges() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    install_full_wrap_and_edges(&book);
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let render = FakeEdgeRender::default();
    let captured = render.captured.clone();
    let workflow = workflow_with_edges(
        directory.path(),
        inspection(),
        FakeFront::default(),
        FakeWrap {
            valid: true,
            ..Default::default()
        },
        edges_exporter_with(render),
    );

    let result = workflow.export_wrap(&book, &merge, Some(320)).unwrap();

    assert!(result.path.is_file());
    assert!(result.printed_edges_error.is_none());
    let edges_path = result.printed_edges.expect("edges exported");
    assert!(edges_path.ends_with(".iriebook/covers/exports/printed_edges.pdf"));
    assert!(edges_path.is_file());
    let captured = captured.lock().unwrap().clone().expect("edge render ran");
    assert_eq!(captured.pages, 3);
    assert_eq!(captured.bleed_mm, 3.175);
    assert_eq!(captured.top_mm, 19.05);
    assert_eq!(captured.side_height_mm, 228.6);

    let state = load_cover_state(&book).unwrap().expect("state");
    let last = state.receipts.last_printed_edges.expect("edge record");
    assert_eq!(last.path, ".iriebook/covers/exports/printed_edges.pdf");
    assert_eq!(last.snapshot.page_count, 320);
    assert_eq!(
        last.snapshot.top_artwork_sha256,
        crate::resource_access::edge_artwork::digests(&book).top_sha256
    );
    assert_eq!(
        cover_printed_edges_state(Some(&last), &last.snapshot, true),
        CoverExportState::Current
    );
}

#[test]
fn a_wrap_preview_renders_a_disposable_edge_proof_without_recording_it() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    install_full_wrap_and_edges(&book);
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let render = FakeEdgeRender::default();
    let captured = render.captured.clone();
    let workflow = workflow_with_edges(
        directory.path(),
        inspection(),
        FakeFront::default(),
        FakeWrap {
            valid: true,
            ..Default::default()
        },
        edges_exporter_with(render),
    );

    let preview = workflow.preview_wrap(&book, &merge, Some(320)).unwrap();

    assert!(preview.path.is_file());
    assert!(preview.printed_edges_error.is_none());
    let proof = preview.printed_edges.expect("edge proof rendered");
    assert!(proof.ends_with(".iriebook/covers/previews/printed-edges-preview.pdf"));
    assert!(proof.is_file());
    assert!(
        captured.lock().unwrap().is_some(),
        "the proof renders the same three pages as the export"
    );

    let state = load_cover_state(&book).unwrap().expect("state");
    assert!(
        state.receipts.last_printed_edges.is_none(),
        "a proof is never recorded as the export"
    );
    assert!(
        !cover_root(&book).join("exports/printed_edges.pdf").exists(),
        "a proof never writes the exported artifact"
    );
}

#[test]
fn a_wrap_preview_drops_an_old_edge_proof_when_the_set_is_incomplete() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    install_full_wrap_and_edges(&book);
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let workflow = workflow_with_edges(
        directory.path(),
        inspection(),
        FakeFront::default(),
        FakeWrap {
            valid: true,
            ..Default::default()
        },
        edges_exporter_with(FakeEdgeRender::default()),
    );
    let proof_dir = cover_root(&book).join("previews");
    std::fs::create_dir_all(&proof_dir).unwrap();
    let stale_proof = proof_dir.join("printed-edges-preview.pdf");
    std::fs::write(&stale_proof, b"%PDF-1.4\n").unwrap();
    std::fs::remove_file(
        crate::resource_access::file::get_book_folder(&book).join("cover-edge-side.jpg"),
    )
    .unwrap();

    let preview = workflow.preview_wrap(&book, &merge, Some(320)).unwrap();

    assert!(preview.path.is_file());
    assert!(preview.printed_edges.is_none());
    assert!(preview.printed_edges_error.is_none());
    assert!(
        !stale_proof.exists(),
        "the old proof must not outlive its inputs"
    );
}

#[test]
fn an_edge_proof_failure_keeps_the_wrap_preview_and_reports_it() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    install_full_wrap_and_edges(&book);
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let workflow = workflow_with_edges(
        directory.path(),
        inspection(),
        FakeFront::default(),
        FakeWrap {
            valid: true,
            ..Default::default()
        },
        edges_exporter_with(FakeEdgeRender {
            fail: true,
            ..Default::default()
        }),
    );

    let preview = workflow.preview_wrap(&book, &merge, Some(320)).unwrap();

    assert!(preview.path.is_file());
    assert!(preview.printed_edges.is_none());
    assert!(preview.printed_edges_error.is_some());
    assert!(
        !cover_root(&book)
            .join("previews/printed-edges-preview.pdf")
            .exists()
    );
}

#[test]
fn an_edge_failure_keeps_the_wrap_and_reports_the_failure() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    install_full_wrap_and_edges(&book);
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let workflow = workflow_with_edges(
        directory.path(),
        inspection(),
        FakeFront::default(),
        FakeWrap {
            valid: true,
            ..Default::default()
        },
        edges_exporter_with(FakeEdgeRender {
            fail: true,
            ..Default::default()
        }),
    );

    let result = workflow.export_wrap(&book, &merge, Some(320)).unwrap();

    assert!(result.path.is_file(), "the wrap stays exported");
    assert!(result.printed_edges.is_none());
    assert!(result.printed_edges_error.is_some());
    assert!(!cover_root(&book).join("exports/printed_edges.pdf").exists());
    assert!(
        load_cover_state(&book)
            .unwrap()
            .unwrap()
            .receipts
            .last_printed_edges
            .is_none()
    );
}

#[test]
fn a_front_only_wrap_does_not_request_edges() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    let root = std::path::Path::new(&book).parent().unwrap();
    for (name, bytes) in [
        ("cover-edge-top.jpg", b"top".as_slice()),
        ("cover-edge-side.jpg", b"side".as_slice()),
        ("cover-edge-bottom.jpg", b"bottom".as_slice()),
    ] {
        std::fs::write(root.join(name), bytes).unwrap();
    }
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let render = FakeEdgeRender::default();
    let captured = render.captured.clone();
    let workflow = workflow_with_edges(
        directory.path(),
        inspection(),
        FakeFront::default(),
        FakeWrap {
            valid: true,
            ..Default::default()
        },
        edges_exporter_with(render),
    );

    let result = workflow.export_wrap(&book, &merge, Some(320)).unwrap();

    assert!(result.printed_edges.is_none());
    assert!(result.printed_edges_error.is_none());
    assert!(captured.lock().unwrap().is_none());
}

#[test]
fn a_partial_edge_set_is_not_an_edge_export() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    let root = std::path::Path::new(&book).parent().unwrap();
    std::fs::write(root.join("cover-wrap.jpg"), b"wrap").unwrap();
    std::fs::write(root.join("cover-edge-top.jpg"), b"top").unwrap();
    std::fs::write(root.join("cover-edge-side.jpg"), b"side").unwrap();
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let render = FakeEdgeRender::default();
    let captured = render.captured.clone();
    let workflow = workflow_with_edges(
        directory.path(),
        inspection(),
        FakeFront::default(),
        FakeWrap {
            valid: true,
            ..Default::default()
        },
        edges_exporter_with(render),
    );

    let result = workflow.export_wrap(&book, &merge, Some(320)).unwrap();

    assert!(result.printed_edges.is_none());
    assert!(result.printed_edges_error.is_none());
    assert!(captured.lock().unwrap().is_none());
}

#[test]
fn spine_frames_outside_the_safe_area_block_a_finished_export() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let mut unsafe_inspection = inspection();
    unsafe_inspection.panels[3].bounds_pt = Some([435.0, 89.0, 465.0, 493.0]);
    let workflow = workflow_with(
        directory.path(),
        unsafe_inspection,
        FakeWrap {
            warnings: vec![],
            valid: true,
            ..Default::default()
        },
    );

    let error = workflow.export_wrap(&book, &merge, Some(320)).unwrap_err();
    assert_eq!(error.code(), "spine_safety");
    assert!(!cover_root(&book).join("exports/wrap.pdf").exists());
}

#[test]
fn wrap_preview_is_gated_but_never_records_an_export() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let workflow = workflow(
        directory.path(),
        FakeWrap {
            warnings: vec![],
            valid: true,
            ..Default::default()
        },
    );

    let preview = workflow.preview_wrap(&book, &merge, Some(320)).unwrap();
    assert!(preview.path.is_file());
    assert_eq!(preview.path.file_name().unwrap(), "wrap-preview.pdf");
    let state = load_cover_state(&book).unwrap().unwrap();
    assert!(state.receipts.last_export.is_none());

    let blocked = workflow_with(
        directory.path(),
        inspection(),
        FakeWrap {
            warnings: vec![DesignCraftWrapWarning {
                kind: DesignCraftWrapWarningKind::Overset,
                message: "spine author does not fit".into(),
            }],
            valid: true,
            ..Default::default()
        },
    );
    let error = blocked.preview_wrap(&book, &merge, Some(320)).unwrap_err();
    assert_eq!(error.code(), "overset");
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
fn placeholder_overset_in_the_unmerged_preflight_does_not_block_the_wrap() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let workflow = workflow_with_preflight(
        directory.path(),
        FakePreflight {
            issues: vec![DesignCraftPreflightIssue {
                severity: "error".into(),
                kind: "overset".into(),
                message: "Overset text: 11 characters".into(),
                item: Some(39),
                page: Some(0),
            }],
        },
        FakeWrap {
            valid: true,
            ..Default::default()
        },
    );

    let preview = workflow.preview_wrap(&book, &merge, Some(320)).unwrap();
    assert!(preview.path.is_file());
}

#[test]
fn preflight_resource_failures_still_block_the_wrap() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let workflow = workflow_with_preflight(
        directory.path(),
        FakePreflight {
            issues: vec![DesignCraftPreflightIssue {
                severity: "error".into(),
                kind: "font".into(),
                message: "Missing font".into(),
                item: None,
                page: None,
            }],
        },
        FakeWrap {
            valid: true,
            ..Default::default()
        },
    );

    let error = workflow.preview_wrap(&book, &merge, Some(320)).unwrap_err();
    assert_eq!(error.code(), "resource_failure");
}

#[test]
fn interior_trim_must_agree_with_the_saved_cover_trim() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    struct MismatchedFacts;
    impl InteriorFactsSource for MismatchedFacts {
        fn facts(
            &self,
            _trim: PaperTrim,
            page_count: Option<u32>,
        ) -> Result<InteriorFacts, String> {
            Ok(InteriorFacts {
                trim: PaperTrim {
                    width_mm: 140.0,
                    height_mm: 216.0,
                },
                page_count: page_count.unwrap_or(320),
            })
        }
    }
    let workflow = CoverWorkflow::new(
        Arc::new(FakeInspector(inspection())),
        Arc::new(FakePreflight::default()),
        Arc::new(FakeFront::default()),
        Arc::new(FakeWrap {
            warnings: vec![],
            valid: true,
            ..Default::default()
        }),
        Arc::new(PngBarcodeRenderer),
        Arc::new(MismatchedFacts),
        edges_exporter(),
        directory.path().to_path_buf(),
    );

    let error = workflow.export_wrap(&book, &merge, Some(320)).unwrap_err();
    assert_eq!(error.code(), "render_failed");
    assert!(error.to_string().contains("does not agree"));
    assert!(!cover_root(&book).join("exports/wrap.pdf").exists());
}

#[test]
fn print_only_overset_does_not_block_the_ebook_front() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let workflow = workflow_with_front(
        directory.path(),
        inspection(),
        FakeFront { overset_stories: 2 },
        FakeWrap {
            warnings: vec![DesignCraftWrapWarning {
                kind: DesignCraftWrapWarningKind::Overset,
                message: "the print spine title does not fit".into(),
            }],
            valid: true,
            ..Default::default()
        },
    );

    let preview = workflow.preview_ebook_front(&book, &merge).unwrap();
    assert_eq!((preview.width_px, preview.height_px), (864, 1296));
    let decoded = image::open(&preview.path).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (864, 1296));

    let error = workflow.export_wrap(&book, &merge, Some(320)).unwrap_err();
    assert_eq!(error.code(), "overset");
    assert!(!cover_root(&book).join("exports/wrap.pdf").exists());
}

#[test]
fn merged_story_overset_blocks_the_export() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let workflow = workflow(
        directory.path(),
        FakeWrap {
            overset_stories: 1,
            overset_details: vec!["story 21: 20 character(s) do not fit".into()],
            valid: true,
            ..Default::default()
        },
    );

    let error = workflow.export_wrap(&book, &merge, Some(320)).unwrap_err();
    assert_eq!(error.code(), "overset");
    assert!(error.to_string().contains("story 21"));
    assert!(!cover_root(&book).join("exports/wrap.pdf").exists());
}

#[test]
fn export_conflict_has_a_distinct_stable_code() {
    let mapped = commit_error(IrieBookError::CoverExportConflict("config changed".into()));
    assert!(matches!(mapped, CoverWorkflowError::ExportConflict(_)));
    assert_eq!(mapped.code(), "export_conflict");
}

struct ConflictWrap {
    book: std::path::PathBuf,
}

impl DesignCraftWrapRenderer for ConflictWrap {
    fn render_wrap_pdf(
        &self,
        _template: &Path,
        output: &Path,
        _merge: &CoverMergeFields,
        _inspection: &DesignCraftInspection,
        _plan: &crate::utilities::print_cover::WrapTransformPlan,
    ) -> Result<DesignCraftWrapRender, IrieBookError> {
        std::fs::write(output, b"%PDF-1.4\nconflict\n").unwrap();
        let mut changed = load_cover_config(&self.book).unwrap().unwrap();
        changed.print_setup.printer = "Concurrent printer".to_string();
        save_cover_config(&self.book, &changed).unwrap();
        Ok(DesignCraftWrapRender {
            path: output.to_path_buf(),
            pages: 1,
            overset_stories: 0,
            overset_details: vec![],
            warnings: vec![],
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

#[test]
fn setup_saved_during_export_surfaces_export_conflict_and_preserves_last_good() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");

    let good = workflow(
        directory.path(),
        FakeWrap {
            warnings: vec![],
            valid: true,
            ..Default::default()
        },
    )
    .export_wrap(&book, &merge, Some(320))
    .unwrap();
    let good_pdf = std::fs::read(&good.path).unwrap();
    let good_snapshot = load_cover_state(&book)
        .unwrap()
        .unwrap()
        .receipts
        .last_export
        .unwrap()
        .snapshot;

    let conflicting = CoverWorkflow::new(
        Arc::new(FakeInspector(inspection())),
        Arc::new(FakePreflight::default()),
        Arc::new(FakeFront::default()),
        Arc::new(ConflictWrap { book: book.clone() }),
        Arc::new(PngBarcodeRenderer),
        Arc::new(OperatorInteriorFacts),
        edges_exporter(),
        directory.path().to_path_buf(),
    );
    let error = conflicting
        .export_wrap(&book, &merge, Some(320))
        .unwrap_err();
    assert_eq!(error.code(), "export_conflict");

    assert_eq!(std::fs::read(&good.path).unwrap(), good_pdf);
    let current = load_cover_state(&book).unwrap().unwrap();
    assert_eq!(current.config.print_setup.printer, "Concurrent printer");
    assert_eq!(
        current.receipts.last_export.unwrap().snapshot,
        good_snapshot
    );
    assert!(!cover_root(&book).join("exports/.wrap.pending").exists());
    assert!(
        !cover_root(&book)
            .join("exports/.wrap.previous.pdf")
            .exists()
    );
}

#[test]
fn importing_a_design_validates_then_writes_it_to_the_workspace() {
    let directory = TempDir::new().unwrap();
    setup(&directory);
    let workflow = workflow(
        directory.path(),
        FakeWrap {
            warnings: vec![],
            valid: true,
            overset_stories: 0,
            overset_details: vec![],
            ..Default::default()
        },
    );
    let source = directory.path().join("existing.designcraft");
    std::fs::write(&source, b"design bytes").unwrap();

    workflow.import_design(&source, "imported").unwrap();
    assert_eq!(
        std::fs::read(directory.path().join("designs/imported.designcraft")).unwrap(),
        b"design bytes"
    );

    let error = workflow.import_design(&source, "imported").unwrap_err();
    assert_eq!(error.code(), "design_exists");
}

#[test]
fn importing_a_missing_file_is_an_invalid_design() {
    let directory = TempDir::new().unwrap();
    setup(&directory);
    let workflow = workflow(
        directory.path(),
        FakeWrap {
            warnings: vec![],
            valid: true,
            overset_stories: 0,
            overset_details: vec![],
            ..Default::default()
        },
    );
    let error = workflow
        .import_design(&directory.path().join("absent.designcraft"), "absent")
        .unwrap_err();
    assert_eq!(error.code(), "invalid_design");
}

#[test]
fn a_full_wrap_prints_alone_unless_the_front_is_opted_in() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    std::fs::write(directory.path().join("cover-wrap.jpg"), b"wrap").unwrap();
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");
    let captured = Arc::new(Mutex::new(None));
    let workflow = workflow(
        directory.path(),
        FakeWrap {
            valid: true,
            captured: captured.clone(),
            ..Default::default()
        },
    );

    workflow.export_wrap(&book, &merge, Some(320)).unwrap();
    let snapshot = load_cover_state(&book)
        .unwrap()
        .unwrap()
        .receipts
        .last_export
        .unwrap()
        .snapshot;
    assert!(
        snapshot.front_artwork_sha256.is_empty(),
        "the unused front must not enter wrap freshness"
    );
    assert_eq!(
        snapshot.wrap_artwork_sha256,
        crate::utilities::hash::sha256_hex_bytes(b"wrap")
    );
    let first_merge = captured.lock().unwrap().clone().expect("captured merge");
    assert!(
        first_merge.front.is_none(),
        "the full wrap must print alone by default"
    );
    assert_eq!(first_merge.wrap.unwrap().file_name().unwrap(), "wrap.jpg");

    let mut config = load_cover_config(&book).unwrap().unwrap();
    config.print_setup.use_front_artwork_on_wrap = true;
    save_cover_config(&book, &config).unwrap();

    workflow.export_wrap(&book, &merge, Some(320)).unwrap();
    let second_merge = captured.lock().unwrap().clone().expect("captured merge");
    assert_eq!(
        second_merge.front.unwrap().file_name().unwrap(),
        "front.jpg"
    );
    assert_eq!(second_merge.wrap.unwrap().file_name().unwrap(), "wrap.jpg");
    let snapshot = load_cover_state(&book)
        .unwrap()
        .unwrap()
        .receipts
        .last_export
        .unwrap()
        .snapshot;
    assert_eq!(
        snapshot.front_artwork_sha256,
        crate::utilities::hash::sha256_hex_bytes(b"front")
    );
    assert_eq!(
        snapshot.wrap_artwork_sha256,
        crate::utilities::hash::sha256_hex_bytes(b"wrap")
    );
}

#[test]
fn wrap_renders_the_barcode_only_when_the_merge_has_an_isbn() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    let captured = Arc::new(Mutex::new(None));
    let workflow = workflow(
        directory.path(),
        FakeWrap {
            valid: true,
            captured: captured.clone(),
            ..Default::default()
        },
    );
    let merge = CoverMergeFields::new("Synthetic Title", "Synthetic Author");

    workflow.export_wrap(&book, &merge, Some(320)).unwrap();
    assert!(
        captured
            .lock()
            .unwrap()
            .clone()
            .unwrap()
            .barcode_path
            .is_none(),
        "a book without an ISBN must not gain a barcode"
    );

    let with_isbn = merge.clone().with_isbn("978-0-306-40615-7");
    workflow.export_wrap(&book, &with_isbn, Some(320)).unwrap();
    let captured = captured.lock().unwrap().clone().expect("captured merge");
    let path = captured.barcode_path.expect("barcode render input");
    assert_eq!(path.file_name().unwrap(), "isbn-barcode.png");
    assert_eq!(captured.barcode_size, Some((920, 480)));

    let snapshot = load_cover_state(&book)
        .unwrap()
        .unwrap()
        .receipts
        .last_export
        .unwrap()
        .snapshot;
    assert_eq!(snapshot.metadata.isbn, "978-0-306-40615-7");
}

#[test]
fn a_barcode_render_failure_keeps_the_previous_good_wrap() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    let merge =
        CoverMergeFields::new("Synthetic Title", "Synthetic Author").with_isbn("978-0-306-40615-7");

    workflow(
        directory.path(),
        FakeWrap {
            valid: true,
            ..Default::default()
        },
    )
    .export_wrap(&book, &merge, Some(320))
    .unwrap();
    let destination = directory.path().join(".iriebook/covers/exports/wrap.pdf");
    let good_pdf = std::fs::read(&destination).unwrap();

    let captured = Arc::new(Mutex::new(None));
    let failing = CoverWorkflow::new(
        Arc::new(FakeInspector(inspection())),
        Arc::new(FakePreflight::default()),
        Arc::new(FakeFront::default()),
        Arc::new(FakeWrap {
            valid: true,
            captured: captured.clone(),
            ..Default::default()
        }),
        Arc::new(FailingBarcode),
        Arc::new(OperatorInteriorFacts),
        edges_exporter(),
        directory.path().to_path_buf(),
    );
    let error = failing.export_wrap(&book, &merge, Some(320)).unwrap_err();
    assert_eq!(error.code(), "render_failed", "{error}");
    assert!(captured.lock().unwrap().is_none());
    assert_eq!(
        std::fs::read(&destination).unwrap(),
        good_pdf,
        "a barcode failure must not replace the last good wrap"
    );
}

#[test]
fn an_invalid_merge_isbn_fails_before_the_wrap_renderer_runs() {
    let directory = TempDir::new().unwrap();
    let (book, _work) = setup(&directory);
    let captured = Arc::new(Mutex::new(None));
    let workflow = workflow(
        directory.path(),
        FakeWrap {
            valid: true,
            captured: captured.clone(),
            ..Default::default()
        },
    );
    let merge =
        CoverMergeFields::new("Synthetic Title", "Synthetic Author").with_isbn("not-an-isbn");

    let error = workflow.preview_wrap(&book, &merge, Some(320)).unwrap_err();
    assert_eq!(error.code(), "render_failed", "{error}");
    assert!(captured.lock().unwrap().is_none());
}
