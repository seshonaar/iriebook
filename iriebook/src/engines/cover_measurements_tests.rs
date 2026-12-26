use super::*;
use crate::engines::print_cover::calculate_paperback_wrap;
use crate::engines::printed_edges::printed_edges_plan;
use crate::utilities::cover_storage::{CoverMetadataSnapshot, CoverPrintSetup};
use crate::utilities::print_cover::{
    Bleed, PaperTrim, PaperbackBinding, PaperbackWrapSpec, SpineWidth,
};
use crate::utilities::types::PdfPageProfile;

fn setup(spine: SpineWidth) -> CoverPrintSetup {
    CoverPrintSetup {
        binding: PaperbackBinding::PerfectBound,
        printer: "Printer".into(),
        interior_paper: "Cream 80gsm".into(),
        cover_stock: "Matte 300gsm".into(),
        cover_finish: "Matte".into(),
        trim_mm: PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        bleed_mm: Bleed::all(3.175),
        fold_safety_mm: 5.0,
        minimum_spine_lettering_mm: 6.35,
        spine,
        use_front_artwork_on_wrap: false,
    }
}

fn geometry(setup: &CoverPrintSetup, page_count: u32) -> PaperbackWrapGeometry {
    calculate_paperback_wrap(&PaperbackWrapSpec {
        trim: setup.trim_mm,
        bleed: setup.bleed_mm,
        fold_safety_mm: setup.fold_safety_mm,
        minimum_spine_lettering_mm: setup.minimum_spine_lettering_mm,
        binding: setup.binding,
        spine: setup.spine_for_page_count(page_count),
    })
    .unwrap()
}

fn baseline() -> TemplateBaseline {
    TemplateBaseline {
        trim: PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        page_width_mm: 322.4,
        page_height_mm: 228.6,
        fold_guides_x_mm: [152.4, 170.0],
        spine_width_mm: 17.6,
    }
}

fn metadata() -> CoverMetadataSnapshot {
    CoverMetadataSnapshot {
        title: "Synthetic Title".into(),
        series: "Synthetic Series".into(),
        volume: "2".into(),
        side_volume: "II".into(),
        author: "Synthetic Author".into(),
        isbn: "978-0-306-40615-7".into(),
        ..Default::default()
    }
}

#[test]
fn report_carries_job_setup_spine_and_wrap_geometry_in_mm_and_points() {
    let setup = setup(SpineWidth::Direct { width_mm: 19.05 });
    let geometry = geometry(&setup, 320);
    let baseline = baseline();
    let metadata = metadata();
    let report = render_cover_measurements(&CoverMeasurementInput {
        exported_at: "2026-12-26T12:00:00Z",
        export_path: ".iriebook/covers/exports/bookbite/wrap.pdf",
        measurements_path: ".iriebook/covers/exports/bookbite/wrap-measurements.txt",
        profile: Some(PdfPageProfile::Bookbite),
        design_name: "canonical",
        setup: &setup,
        page_count: 320,
        geometry: &geometry,
        baseline: &baseline,
        metadata: &metadata,
        pdf_standard: WrapPdfStandard::CURRENT,
        design_sha256: "design-sha",
        front_artwork_sha256: "",
        wrap_artwork_sha256: "wrap-sha",
        printed_edges: None,
    });

    for expected in [
        "Title: Synthetic Title",
        "Author: Synthetic Author",
        "Series: Synthetic Series",
        "Volume: 2",
        "ISBN: 978-0-306-40615-7",
        "Profile: Bookbite (bookbite)",
        "PDF standard: PDF/X-1a:2003 (pdf_x_1a)",
        "Binding: perfect_bound",
        "Printer: Printer",
        "Interior paper: Cream 80gsm",
        "Cover stock: Matte 300gsm",
        "Cover finish: Matte",
        "Final interior page count: 320",
        "Design: canonical",
        "Design SHA-256: design-sha",
        "Use front artwork on wrap: no",
        "Front artwork SHA-256: (not used)",
        "Wrap artwork SHA-256: wrap-sha",
        "Exported at: 2026-12-26T12:00:00Z",
        "Export PDF: .iriebook/covers/exports/bookbite/wrap.pdf",
        "Measurements file: .iriebook/covers/exports/bookbite/wrap-measurements.txt",
        "Trim: 152.400 × 228.600 mm (432.000 × 648.000 pt)",
        "Bleed top: 3.175 mm (9.000 pt)",
        "Bleed right: 3.175 mm (9.000 pt)",
        "Bleed bottom: 3.175 mm (9.000 pt)",
        "Bleed left: 3.175 mm (9.000 pt)",
        "Bleed uniform: yes",
        "Fold safety: 5.000 mm (14.173 pt)",
        "Minimum spine lettering: 6.350 mm (18.000 pt)",
        "Spine lettering allowed: yes",
        "Spine source: Printer-given width",
        "Given width: 19.050 mm (54.000 pt)",
        "Resolved spine: 19.050 mm (54.000 pt)",
        "Authored spine width: 17.600 mm (49.890 pt)",
        "Authored back/spine fold x: 152.400 mm (432.000 pt)",
        "Authored spine/front fold x: 170.000 mm (481.890 pt)",
        "Target spine delta: +1.450 mm (+4.110 pt)",
        "Wrap page (no bleed): 323.850 × 228.600 mm (918.000 × 648.000 pt)",
        "Media (with bleed): 330.200 × 234.950 mm (936.000 × 666.000 pt)",
        "Back/spine fold x: 152.400 mm (432.000 pt)",
        "Spine/front fold x: 171.450 mm (486.000 pt)",
        "Back panel: left 0.000 mm (0.000 pt), top 0.000 mm (0.000 pt), right 152.400 mm (432.000 pt), bottom 228.600 mm (648.000 pt); width 152.400 mm (432.000 pt), height 228.600 mm (648.000 pt)",
        "Spine panel: left 152.400 mm (432.000 pt), top 0.000 mm (0.000 pt), right 171.450 mm (486.000 pt), bottom 228.600 mm (648.000 pt); width 19.050 mm (54.000 pt), height 228.600 mm (648.000 pt)",
        "Front panel: left 171.450 mm (486.000 pt), top 0.000 mm (0.000 pt), right 323.850 mm (918.000 pt), bottom 228.600 mm (648.000 pt); width 152.400 mm (432.000 pt), height 228.600 mm (648.000 pt)",
        "Bleed bounds: left -3.175 mm (-9.000 pt), top -3.175 mm (-9.000 pt), right 327.025 mm (927.000 pt), bottom 231.775 mm (657.000 pt); width 330.200 mm (936.000 pt), height 234.950 mm (666.000 pt)",
        "Spine safe area: left 157.400 mm (446.173 pt), top 0.000 mm (0.000 pt), right 166.450 mm (471.827 pt), bottom 228.600 mm (648.000 pt); width 9.050 mm (25.654 pt), height 228.600 mm (648.000 pt)",
        "Derived MediaBox / BleedBox: [0.000, 0.000, 936.000, 666.000] pt",
        "Derived TrimBox: [9.000, 9.000, 927.000, 657.000] pt",
    ] {
        assert!(report.contains(expected), "missing {expected:?}\n{report}");
    }
    assert!(!report.contains("Printed edges"));
}

#[test]
fn spine_formulas_show_per_page_and_leaf_caliper_inputs() {
    let per_page = setup(SpineWidth::PerPage {
        page_count: 0,
        thickness_per_page_mm: 0.1,
        allowance_mm: 0.5,
    });
    let per_page_geometry = geometry(&per_page, 400);
    let report = render_cover_measurements(&CoverMeasurementInput {
        exported_at: "now",
        export_path: "wrap.pdf",
        measurements_path: "wrap-measurements.txt",
        profile: None,
        design_name: "canonical",
        setup: &per_page,
        page_count: 400,
        geometry: &per_page_geometry,
        baseline: &baseline(),
        metadata: &metadata(),
        pdf_standard: WrapPdfStandard::CURRENT,
        design_sha256: "design-sha",
        front_artwork_sha256: "front-sha",
        wrap_artwork_sha256: "",
        printed_edges: None,
    });
    for expected in [
        "Profile: Legacy (no PDF profile)",
        "Use front artwork on wrap: no",
        "Front artwork SHA-256: front-sha",
        "Wrap artwork SHA-256: (not used)",
        "Spine source: Thickness per page",
        "Page count: 400",
        "Thickness per page: 0.100 mm (0.283 pt)",
        "Allowance: 0.500 mm (1.417 pt)",
        "Formula: 400 pages × 0.100 mm (0.283 pt) + 0.500 mm (1.417 pt) = 40.500 mm (114.803 pt)",
        "Resolved spine: 40.500 mm (114.803 pt)",
    ] {
        assert!(report.contains(expected), "missing {expected:?}\n{report}");
    }

    let caliper = setup(SpineWidth::LeafCaliper {
        page_count: 0,
        leaf_caliper_mm: 0.1334,
        allowance_mm: 1.0,
    });
    let caliper_geometry = geometry(&caliper, 400);
    let report = render_cover_measurements(&CoverMeasurementInput {
        exported_at: "now",
        export_path: "wrap.pdf",
        measurements_path: "wrap-measurements.txt",
        profile: None,
        design_name: "canonical",
        setup: &caliper,
        page_count: 400,
        geometry: &caliper_geometry,
        baseline: &baseline(),
        metadata: &metadata(),
        pdf_standard: WrapPdfStandard::CURRENT,
        design_sha256: "design-sha",
        front_artwork_sha256: "",
        wrap_artwork_sha256: "",
        printed_edges: None,
    });
    for expected in [
        "Spine source: Leaf caliper",
        "Leaf caliper: 0.133 mm (0.378 pt)",
        "Formula: 400 pages × (0.133 mm (0.378 pt) / 2) + 1.000 mm (2.835 pt) = 27.680 mm (78.463 pt)",
        "Resolved spine: 27.680 mm (78.463 pt)",
    ] {
        assert!(report.contains(expected), "missing {expected:?}\n{report}");
    }
}

#[test]
fn printed_edges_are_reported_only_when_configured() {
    let setup = setup(SpineWidth::Direct { width_mm: 19.05 });
    let geometry = geometry(&setup, 320);
    let plan = printed_edges_plan(&geometry).unwrap();
    let printed_edges = Ok(plan);
    let report = render_cover_measurements(&CoverMeasurementInput {
        exported_at: "now",
        export_path: "wrap.pdf",
        measurements_path: "wrap-measurements.txt",
        profile: None,
        design_name: "canonical",
        setup: &setup,
        page_count: 320,
        geometry: &geometry,
        baseline: &baseline(),
        metadata: &metadata(),
        pdf_standard: WrapPdfStandard::CURRENT,
        design_sha256: "design-sha",
        front_artwork_sha256: "",
        wrap_artwork_sha256: "",
        printed_edges: Some(&printed_edges),
    });
    for expected in [
        "Printed edges",
        "Page order: top, side, bottom",
        "Bleed uniformly: 3.175 mm (9.000 pt)",
        "Top edge:",
        "  Face (trim): 152.400 × 19.050 mm (432.000 × 54.000 pt)",
        "  Page with bleed: 158.750 × 25.400 mm (450.000 × 72.000 pt)",
        "  Derived MediaBox / BleedBox: [0.000, 0.000, 450.000, 72.000] pt",
        "  Derived TrimBox: [9.000, 9.000, 441.000, 63.000] pt",
        "Side edge:",
        "  Face (trim): 19.050 × 228.600 mm (54.000 × 648.000 pt)",
        "  Page with bleed: 25.400 × 234.950 mm (72.000 × 666.000 pt)",
        "  Derived MediaBox / BleedBox: [0.000, 0.000, 72.000, 666.000] pt",
        "  Derived TrimBox: [9.000, 9.000, 63.000, 657.000] pt",
        "Bottom edge:",
    ] {
        assert!(report.contains(expected), "missing {expected:?}\n{report}");
    }

    let unavailable: Result<PrintedEdgesPlan, String> =
        Err("Printed edges need a uniform bleed".to_string());
    let error_report = render_cover_measurements(&CoverMeasurementInput {
        printed_edges: Some(&unavailable),
        ..CoverMeasurementInput {
            exported_at: "now",
            export_path: "wrap.pdf",
            measurements_path: "wrap-measurements.txt",
            profile: None,
            design_name: "canonical",
            setup: &setup,
            page_count: 320,
            geometry: &geometry,
            baseline: &baseline(),
            metadata: &metadata(),
            pdf_standard: WrapPdfStandard::CURRENT,
            design_sha256: "design-sha",
            front_artwork_sha256: "",
            wrap_artwork_sha256: "",
            printed_edges: None,
        }
    });
    assert!(error_report.contains("Unavailable: Printed edges need a uniform bleed"));
}

#[test]
fn empty_optional_fields_remain_explicit() {
    let setup = CoverPrintSetup {
        printer: String::new(),
        ..setup(SpineWidth::Direct { width_mm: 19.05 })
    };
    let geometry = geometry(&setup, 320);
    let metadata = CoverMetadataSnapshot::default();
    let report = render_cover_measurements(&CoverMeasurementInput {
        exported_at: "now",
        export_path: "wrap.pdf",
        measurements_path: "wrap-measurements.txt",
        profile: None,
        design_name: "",
        setup: &setup,
        page_count: 320,
        geometry: &geometry,
        baseline: &baseline(),
        metadata: &metadata,
        pdf_standard: WrapPdfStandard::CURRENT,
        design_sha256: "design-sha",
        front_artwork_sha256: "",
        wrap_artwork_sha256: "",
        printed_edges: None,
    });
    for expected in [
        "Title: (not set)",
        "Author: (not set)",
        "Series: (not set)",
        "Volume: (not set)",
        "ISBN: (not set)",
        "Printer: (not set)",
        "Design: (not set)",
    ] {
        assert!(report.contains(expected), "missing {expected:?}\n{report}");
    }
}
