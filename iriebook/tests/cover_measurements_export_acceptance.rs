//! Independent real-publication acceptance for exported wrap measurements.
//!
//! Drives `CoverWorkflow` with the real `designcraft-cli`, the committed wrap
//! starter template, synthetic artwork and metadata. The exported `wrap.pdf`
//! boxes are read back with `lopdf` and compared against both the generated
//! `wrap-measurements.txt` report and independently recalculated wrap geometry.

#![cfg(unix)]

use image::{Rgb, RgbImage};
use iriebook::engines::print_cover::{authored_template_baseline, calculate_paperback_wrap};
use iriebook::engines::printed_edges::printed_edges_plan;
use iriebook::managers::cover_workflow::{CoverWorkflow, OperatorInteriorFacts};
use iriebook::managers::printed_edges::PrintedEdgesExporter;
use iriebook::resource_access::DesignCraftCli;
use iriebook::resource_access::barcode::PngBarcodeRenderer;
use iriebook::resource_access::cover_store::{
    cover_root, load_cover_state, save_cover_config, save_profile_wrap,
};
use iriebook::resource_access::designcraft::DesignCraftInspector;
use iriebook::utilities::cover_metadata::CoverMergeFields;
use iriebook::utilities::cover_storage::CoverPrintSetup;
use iriebook::utilities::hash::sha256_hex_bytes;
use iriebook::utilities::print_cover::{PaperbackWrapGeometry, PaperbackWrapSpec, mm_to_points};
use iriebook::utilities::print_defaults;
use iriebook::utilities::types::PdfPageProfile;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

fn starter_template() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/cover-starter.designcraft")
}

fn write_picture(path: &Path, width: u32, height: u32, seed: u8) {
    let image = RgbImage::from_fn(width, height, |x, y| {
        Rgb([
            seed.wrapping_add((x / 8) as u8),
            seed.wrapping_add((y / 8) as u8),
            120u8.wrapping_add(seed),
        ])
    });
    image.save(path).unwrap();
}

fn write_front_artwork(book_dir: &Path) {
    write_picture(&book_dir.join("cover-art.jpg"), 900, 1350, 15);
}

fn write_full_wrap_and_edges(book_dir: &Path) {
    write_picture(&book_dir.join("cover-wrap.jpg"), 1200, 846, 30);
    write_picture(&book_dir.join("cover-edge-top.jpg"), 640, 160, 55);
    write_picture(&book_dir.join("cover-edge-side.jpg"), 160, 640, 95);
    write_picture(&book_dir.join("cover-edge-bottom.jpg"), 640, 160, 135);
}

fn real_workflow(workspace: &Path) -> CoverWorkflow {
    let cli = DesignCraftCli::from_path();
    let edges = Arc::new(PrintedEdgesExporter::new(Arc::new(
        DesignCraftCli::from_path(),
    )));
    CoverWorkflow::new(
        Arc::new(cli.clone()),
        Arc::new(cli.clone()),
        Arc::new(cli.clone()),
        Arc::new(cli),
        Arc::new(PngBarcodeRenderer),
        Arc::new(OperatorInteriorFacts),
        edges,
        workspace.to_path_buf(),
    )
}

struct RealBook {
    _temp: TempDir,
    book: PathBuf,
    workflow: CoverWorkflow,
}

fn associated_book() -> RealBook {
    let cli = DesignCraftCli::from_path();
    let version = cli.executable_version().unwrap();
    assert!(
        version.major > 0 || (version.major == 0 && version.minor >= 23),
        "acceptance requires designcraft-cli 0.23.0 or newer, found {version}"
    );
    let temp = TempDir::new().unwrap();
    let workspace = temp.path().join("workspace");
    let folder = temp.path().join("synthetic-book");
    fs::create_dir_all(&workspace).unwrap();
    fs::create_dir_all(&folder).unwrap();
    let book = folder.join("manuscript.md");
    fs::write(&book, "# Synthetic Book\n\nOne short paragraph.\n").unwrap();
    let workflow = real_workflow(&workspace);
    workflow
        .import_design(&starter_template(), "synthetic-wrap")
        .expect("starter wrap template should import");
    workflow
        .associate_design(&book, "synthetic-wrap")
        .expect("starter template should associate with the synthetic book");
    RealBook {
        _temp: temp,
        book,
        workflow,
    }
}

fn merge(title: &str) -> CoverMergeFields {
    CoverMergeFields::new(title, "Synthetic Author")
        .with_series("Synthetic Series")
        .with_volume("2")
        .with_isbn("978-0-306-40615-7")
}

fn save_legacy_setup(book: &Path, setup: CoverPrintSetup) {
    let mut config = iriebook::resource_access::cover_store::load_cover_config(book)
        .unwrap()
        .expect("associated config");
    config.print_setup = setup;
    save_cover_config(book, &config).unwrap();
}

fn pdf_number(object: &lopdf::Object) -> f64 {
    match object {
        lopdf::Object::Real(value) => *value,
        lopdf::Object::Integer(value) => *value as f64,
        other => panic!("expected a PDF number, found {other:?}"),
    }
}

fn page_box(document: &lopdf::Document, page_id: (u32, u16), key: &[u8]) -> [f64; 4] {
    let dictionary = document.get_dictionary(page_id).unwrap();
    let values = dictionary
        .get(key)
        .unwrap_or_else(|_| panic!("page is missing {:?}", String::from_utf8_lossy(key)))
        .as_array()
        .unwrap();
    assert_eq!(values.len(), 4, "{key:?} must have four numbers");
    [
        pdf_number(&values[0]),
        pdf_number(&values[1]),
        pdf_number(&values[2]),
        pdf_number(&values[3]),
    ]
}

fn assert_near(actual: f64, expected: f64, label: &str) {
    assert!(
        (actual - expected).abs() < 0.05,
        "{label}: expected {expected:.3}, found {actual:.3}"
    );
}

fn expected_geometry(book: &Path, page_count: u32) -> PaperbackWrapGeometry {
    let snapshot = load_cover_state(book)
        .unwrap()
        .unwrap()
        .receipts
        .last_export
        .unwrap()
        .snapshot;
    assert_eq!(snapshot.page_count, page_count);
    calculate_paperback_wrap(&PaperbackWrapSpec {
        trim: snapshot.setup.trim_mm,
        bleed: snapshot.setup.bleed_mm,
        fold_safety_mm: snapshot.setup.fold_safety_mm,
        minimum_spine_lettering_mm: snapshot.setup.minimum_spine_lettering_mm,
        binding: snapshot.setup.binding,
        spine: snapshot.setup.spine,
    })
    .unwrap()
}

fn report_pt_list(report: &str, prefix: &str) -> Vec<f64> {
    let line = report
        .lines()
        .find(|line| line.starts_with(prefix))
        .unwrap_or_else(|| panic!("report missing line starting with {prefix:?}\n{report}"));
    line.split('[')
        .nth(1)
        .unwrap_or_else(|| panic!("line missing bracketed list: {line}"))
        .split(']')
        .next()
        .unwrap()
        .split(',')
        .map(|value| value.trim().parse::<f64>().unwrap())
        .collect()
}

fn report_line<'a>(report: &'a str, label: &str) -> &'a str {
    report
        .lines()
        .find_map(|line| line.trim_start().strip_prefix(&format!("{label}: ")))
        .unwrap_or_else(|| panic!("report missing {label:?}\n{report}"))
}

fn size(value_width: f64, value_height: f64) -> String {
    format!(
        "{:.3} × {:.3} mm ({:.3} × {:.3} pt)",
        value_width,
        value_height,
        mm_to_points(value_width),
        mm_to_points(value_height)
    )
}

fn mm_pt(millimetres: f64) -> String {
    format!(
        "{:.3} mm ({:.3} pt)",
        millimetres,
        mm_to_points(millimetres)
    )
}

fn signed_mm_pt(millimetres: f64) -> String {
    let sign = if millimetres < -0.0005 { "-" } else { "+" };
    let magnitude = millimetres.abs();
    format!(
        "{sign}{:.3} mm ({sign}{:.3} pt)",
        magnitude,
        mm_to_points(magnitude)
    )
}

fn assert_no_html_artifacts(book_dir: &Path) {
    fn walk(path: &Path) {
        for entry in fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_dir() {
                walk(&path);
            } else {
                let extension = path
                    .extension()
                    .and_then(|value| value.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                assert!(
                    extension != "html" && extension != "htm",
                    "measurement export must not write an HTML artifact: {}",
                    path.display()
                );
            }
        }
    }
    let covers = book_dir.join(".iriebook/covers");
    if covers.is_dir() {
        walk(&covers);
    }
}

fn assert_schematic(report: &str) {
    assert!(report.starts_with("IrieBook cover wrap measurements\n"));
    assert!(report.ends_with('\n'));
    for expected in [
        "Cover schematic (unfolded back - spine - front)",
        "| BACK                  |: SPINE :| FRONT",
        "<-- 1",
        "<-- 3",
        "6 back",
        "8 front",
        "Schematic key",
        " 1. Media width (with bleed):",
        " 2. Bleed (top / right / bottom / left):",
        " 3. Wrap page width (without bleed):",
        " 4. Media height (with bleed):",
        " 5. Wrap page height / trim height (without bleed):",
        " 6. Back panel width:",
        " 7. Spine width:",
        " 8. Front panel width:",
        " 9. Back/spine fold guide x:",
        "10. Spine/front fold guide x:",
        "11. Spine safe area:",
    ] {
        assert!(report.contains(expected), "missing {expected:?}\n{report}");
    }
}

fn assert_geometry_matches_report_and_pdf(
    book: &Path,
    report: &str,
    geometry: &PaperbackWrapGeometry,
) -> [f64; 4] {
    let media = [
        0.0,
        0.0,
        mm_to_points(geometry.media_width_mm),
        mm_to_points(geometry.media_height_mm),
    ];
    let trim = [
        mm_to_points(geometry.bleed.left_mm),
        mm_to_points(geometry.bleed.top_mm),
        mm_to_points(geometry.bleed.left_mm + geometry.page_width_mm),
        mm_to_points(geometry.bleed.top_mm + geometry.page_height_mm),
    ];

    assert_eq!(
        report_line(report, "Trim"),
        size(geometry.trim.width_mm, geometry.trim.height_mm)
    );
    assert_eq!(
        report_line(report, "Wrap page (no bleed)"),
        size(geometry.page_width_mm, geometry.page_height_mm)
    );
    assert_eq!(
        report_line(report, "Media (with bleed)"),
        size(geometry.media_width_mm, geometry.media_height_mm)
    );
    assert_eq!(report_line(report, "Spine"), mm_pt(geometry.spine_width_mm));
    assert_eq!(
        report_line(report, "Back/spine fold x"),
        mm_pt(geometry.fold_guides_x_mm[0])
    );
    assert_eq!(
        report_line(report, "Spine/front fold x"),
        mm_pt(geometry.fold_guides_x_mm[1])
    );

    let reported_media = report_pt_list(report, "Derived MediaBox / BleedBox:");
    let reported_trim = report_pt_list(report, "Derived TrimBox:");
    assert_eq!(
        reported_media,
        media
            .iter()
            .map(|value| (value * 1000.0).round() / 1000.0)
            .collect::<Vec<_>>(),
        "report MediaBox must match geometry"
    );
    assert_eq!(
        reported_trim,
        trim.iter()
            .map(|value| (value * 1000.0).round() / 1000.0)
            .collect::<Vec<_>>(),
        "report TrimBox must match geometry"
    );

    let pdf_path = cover_root(book).join("exports/wrap.pdf");
    let document = lopdf::Document::load(&pdf_path).unwrap();
    let pages = document.get_pages();
    assert_eq!(pages.len(), 1, "wrap PDF must be one page");
    let page_id = *pages.get(&1).unwrap();
    let actual_media = page_box(&document, page_id, b"MediaBox");
    let actual_trim = page_box(&document, page_id, b"TrimBox");
    for (label, actual, expected) in [
        ("PDF media x0", actual_media[0], media[0]),
        ("PDF media y0", actual_media[1], media[1]),
        ("PDF media x1", actual_media[2], media[2]),
        ("PDF media y1", actual_media[3], media[3]),
        ("PDF trim x0", actual_trim[0], trim[0]),
        ("PDF trim y0", actual_trim[1], trim[1]),
        ("PDF trim x1", actual_trim[2], trim[2]),
        ("PDF trim y1", actual_trim[3], trim[3]),
    ] {
        assert_near(actual, expected, label);
    }
    actual_media
}

#[test]
fn real_legacy_export_writes_measurements_matching_pdf_and_preview_or_failure_preserves_it() {
    let real = associated_book();
    let book = &real.book;
    write_front_artwork(book.parent().unwrap());
    let mut setup = iriebook::resource_access::cover_store::load_cover_config(book)
        .unwrap()
        .unwrap()
        .print_setup;
    setup.printer = "Synthetic Printer".into();
    setup.interior_paper = "Cream 80gsm".into();
    setup.cover_stock = "Matte 300gsm".into();
    setup.cover_finish = "Matte".into();
    setup.use_front_artwork_on_wrap = true;
    save_legacy_setup(book, setup);
    let export_merge = merge("Synthetic Printed Title");

    // Preview only: never writes the measurement sidecar.
    real.workflow
        .preview_wrap(book, &export_merge, Some(320))
        .expect("first preview should render with real designcraft-cli");
    let sidecar = cover_root(book).join("exports/wrap-measurements.txt");
    let wrap_pdf = cover_root(book).join("exports/wrap.pdf");
    assert!(!sidecar.exists(), "preview must not create measurements");
    assert!(!wrap_pdf.exists(), "preview must not create wrap.pdf");

    let export = real
        .workflow
        .export_wrap(book, &export_merge, Some(320))
        .expect("legacy wrap export should render");
    assert_eq!(export.path, wrap_pdf);
    assert!(export.printed_edges.is_none());
    assert!(export.printed_edges_error.is_none());
    assert!(wrap_pdf.is_file());
    assert!(sidecar.is_file());
    let report = fs::read_to_string(&sidecar).unwrap();
    assert!(report.ends_with('\n'));
    assert!(!report.contains('\r'));
    assert_schematic(&report);

    let geometry = expected_geometry(book, 320);
    let actual_media = assert_geometry_matches_report_and_pdf(book, &report, &geometry);

    let state = load_cover_state(book).unwrap().unwrap();
    let last = state.receipts.last_export.as_ref().unwrap();
    let snapshot = &last.snapshot;
    let front_sha =
        sha256_hex_bytes(&fs::read(book.parent().unwrap().join("cover-art.jpg")).unwrap());
    let design_sha = state.config.design.sha256.clone();
    assert_eq!(report_line(&report, "Title"), "Synthetic Printed Title");
    assert_eq!(report_line(&report, "Author"), "Synthetic Author");
    assert_eq!(report_line(&report, "Series"), "Synthetic Series");
    assert_eq!(report_line(&report, "Volume"), "2");
    assert_eq!(report_line(&report, "ISBN"), "978-0-306-40615-7");
    assert_eq!(report_line(&report, "Profile"), "Legacy (no PDF profile)");
    assert_eq!(
        report_line(&report, "PDF standard"),
        "PDF/X-1a:2003 (pdf_x_1a)"
    );
    assert_eq!(report_line(&report, "Binding"), "perfect_bound");
    assert_eq!(report_line(&report, "Printer"), "Synthetic Printer");
    assert_eq!(report_line(&report, "Interior paper"), "Cream 80gsm");
    assert_eq!(report_line(&report, "Cover stock"), "Matte 300gsm");
    assert_eq!(report_line(&report, "Cover finish"), "Matte");
    assert_eq!(report_line(&report, "Final interior page count"), "320");
    assert_eq!(report_line(&report, "Design"), "synthetic-wrap");
    assert_eq!(report_line(&report, "Design SHA-256"), design_sha);
    assert_eq!(report_line(&report, "Use front artwork on wrap"), "yes");
    assert_eq!(report_line(&report, "Front artwork SHA-256"), front_sha);
    assert_eq!(report_line(&report, "Wrap artwork SHA-256"), "(not used)");
    assert_eq!(report_line(&report, "Exported at"), last.exported_at);
    assert_eq!(
        report_line(&report, "Export PDF"),
        ".iriebook/covers/exports/wrap.pdf"
    );
    assert_eq!(
        report_line(&report, "Measurements file"),
        ".iriebook/covers/exports/wrap-measurements.txt"
    );
    assert_eq!(snapshot.front_artwork_sha256, front_sha);
    assert_eq!(snapshot.wrap_artwork_sha256, "");

    assert_eq!(
        report_line(&report, "Bleed top"),
        mm_pt(snapshot.setup.bleed_mm.top_mm)
    );
    assert_eq!(report_line(&report, "Bleed uniform"), "yes");
    assert_eq!(
        report_line(&report, "Fold safety"),
        mm_pt(snapshot.setup.fold_safety_mm)
    );
    assert_eq!(
        report_line(&report, "Minimum spine lettering"),
        mm_pt(snapshot.setup.minimum_spine_lettering_mm)
    );
    assert_eq!(report_line(&report, "Spine source"), "Printer-given width");
    assert_eq!(
        report_line(&report, "Given width"),
        mm_pt(geometry.spine_width_mm)
    );
    assert_eq!(
        report_line(&report, "Resolved spine"),
        mm_pt(geometry.spine_width_mm)
    );
    let inspection = DesignCraftCli::from_path()
        .inspect_template(&starter_template())
        .unwrap();
    let baseline = authored_template_baseline(&inspection.facts()).unwrap();
    assert_eq!(
        report_line(&report, "Authored trim"),
        size(baseline.trim.width_mm, baseline.trim.height_mm)
    );
    assert_eq!(
        report_line(&report, "Authored page size"),
        size(baseline.page_width_mm, baseline.page_height_mm)
    );
    assert_eq!(
        report_line(&report, "Authored spine width"),
        mm_pt(baseline.spine_width_mm)
    );
    assert_eq!(
        report_line(&report, "Authored back/spine fold x"),
        mm_pt(baseline.fold_guides_x_mm[0])
    );
    assert_eq!(
        report_line(&report, "Authored spine/front fold x"),
        mm_pt(baseline.fold_guides_x_mm[1])
    );
    assert_eq!(
        report_line(&report, "Target spine delta"),
        signed_mm_pt(geometry.spine_width_mm - baseline.spine_width_mm)
    );
    assert!(report.contains("Template baseline\n"));
    assert!(report.contains("Wrap geometry\n"));
    assert!(report.contains("Back panel:"));
    assert!(report.contains("Spine panel:"));
    assert!(report.contains("Front panel:"));
    assert!(report.contains("Bleed bounds:"));
    assert!(report.contains("Spine safe area:"));
    assert_eq!(snapshot.page_count, 320);

    // Verify MediaBox prefix from actual PDF agrees with report.
    assert_eq!(actual_media[0], 0.0);
    assert_eq!(actual_media[1], 0.0);

    let sidecar_bytes = fs::read(&sidecar).unwrap();
    let wrap_bytes = fs::read(&wrap_pdf).unwrap();
    assert_no_html_artifacts(book.parent().unwrap());

    // A failed preview leaves both export artifacts untouched too.
    let failing_preview_merge = merge("Failed Preview").with_isbn("not-an-isbn");
    let preview_error = real
        .workflow
        .preview_wrap(book, &failing_preview_merge, Some(410))
        .expect_err("invalid ISBN preview must fail");
    assert!(
        preview_error.to_string().to_lowercase().contains("isbn"),
        "unexpected preview failure: {preview_error}"
    );
    assert_eq!(fs::read(&sidecar).unwrap(), sidecar_bytes);
    assert_eq!(fs::read(&wrap_pdf).unwrap(), wrap_bytes);

    // A later preview of a changed page count/merge leaves both export artifacts untouched.
    let preview_merge = CoverMergeFields::new("Preview Only", "Another Author");
    real.workflow
        .preview_wrap(book, &preview_merge, Some(410))
        .expect("preview after export should render");
    assert_eq!(fs::read(&sidecar).unwrap(), sidecar_bytes);
    assert_eq!(fs::read(&wrap_pdf).unwrap(), wrap_bytes);

    // A failed export (invalid ISBN fails before rendering) also leaves both untouched.
    let failing_merge = merge("Failed Export").with_isbn("not-an-isbn");
    let error = real
        .workflow
        .export_wrap(book, &failing_merge, Some(410))
        .expect_err("invalid ISBN must fail the export");
    assert!(
        error.to_string().to_lowercase().contains("isbn"),
        "unexpected failure: {error}"
    );
    assert_eq!(fs::read(&sidecar).unwrap(), sidecar_bytes);
    assert_eq!(fs::read(&wrap_pdf).unwrap(), wrap_bytes);
    assert_eq!(
        report_line(
            &fs::read_to_string(&sidecar).unwrap(),
            "Final interior page count"
        ),
        "320"
    );
    assert_eq!(
        load_cover_state(book)
            .unwrap()
            .unwrap()
            .receipts
            .last_export
            .unwrap()
            .exported_at,
        last.exported_at
    );
}

#[test]
fn real_profile_export_writes_profile_measurements_with_optional_printed_edges() {
    let real = associated_book();
    let book = &real.book;
    write_full_wrap_and_edges(book.parent().unwrap());
    let profile = PdfPageProfile::Bookbite;
    let setup = print_defaults::for_profile(profile, Some(400));
    save_profile_wrap(book, profile, setup.clone(), Some(400)).unwrap();
    let export_merge = merge("Profile Printed Title");

    real.workflow
        .preview_wrap_for(book, &export_merge, Some(400), Some(profile))
        .expect("profile preview should render");
    let profile_dir = cover_root(book).join("exports/bookbite");
    let sidecar = profile_dir.join("wrap-measurements.txt");
    let wrap_pdf = profile_dir.join("wrap.pdf");
    assert!(
        !sidecar.exists(),
        "profile preview must not create measurements"
    );
    assert!(
        !wrap_pdf.exists(),
        "profile preview must not create wrap.pdf"
    );
    assert!(
        !cover_root(book)
            .join("exports/wrap-measurements.txt")
            .exists()
    );

    let export = real
        .workflow
        .export_wrap_for(book, &export_merge, Some(400), Some(profile))
        .expect("profile wrap export should render");
    assert_eq!(export.path, wrap_pdf);
    assert!(
        export.printed_edges.is_some(),
        "{:?}",
        export.printed_edges_error
    );
    assert!(export.printed_edges_error.is_none());
    assert!(wrap_pdf.is_file());
    assert!(sidecar.is_file());
    assert_no_html_artifacts(book.parent().unwrap());
    assert!(
        !cover_root(book)
            .join("exports/wrap-measurements.txt")
            .exists(),
        "profile export must not write the legacy sidecar"
    );
    let report = fs::read_to_string(&sidecar).unwrap();
    assert_schematic(&report);

    let profile_geometry = calculate_paperback_wrap(&PaperbackWrapSpec {
        trim: setup.trim_mm,
        bleed: setup.bleed_mm,
        fold_safety_mm: setup.fold_safety_mm,
        minimum_spine_lettering_mm: setup.minimum_spine_lettering_mm,
        binding: setup.binding,
        spine: setup.spine_for_page_count(400),
    })
    .unwrap();
    assert_eq!(profile_geometry.trim, setup.trim_mm);
    let media = [
        0.0,
        0.0,
        mm_to_points(profile_geometry.media_width_mm),
        mm_to_points(profile_geometry.media_height_mm),
    ];
    let trim = [
        mm_to_points(profile_geometry.bleed.left_mm),
        mm_to_points(profile_geometry.bleed.top_mm),
        mm_to_points(profile_geometry.bleed.left_mm + profile_geometry.page_width_mm),
        mm_to_points(profile_geometry.bleed.top_mm + profile_geometry.page_height_mm),
    ];
    assert_eq!(report_line(&report, "Profile"), "Bookbite (bookbite)");
    assert_eq!(
        report_line(&report, "Export PDF"),
        ".iriebook/covers/exports/bookbite/wrap.pdf"
    );
    assert_eq!(
        report_line(&report, "Measurements file"),
        ".iriebook/covers/exports/bookbite/wrap-measurements.txt"
    );
    assert_eq!(
        report_line(&report, "PDF standard"),
        "PDF/X-1a:2003 (pdf_x_1a)"
    );
    assert_eq!(report_line(&report, "Binding"), "perfect_bound");
    assert_eq!(report_line(&report, "Printer"), profile.label());
    assert_eq!(report_line(&report, "Cover finish"), "(not set)");
    assert_eq!(report_line(&report, "Final interior page count"), "400");
    assert_eq!(report_line(&report, "Design"), "synthetic-wrap");
    assert_eq!(report_line(&report, "Series"), "Synthetic Series");
    assert_eq!(report_line(&report, "Volume"), "2");
    assert_eq!(report_line(&report, "ISBN"), "978-0-306-40615-7");
    assert_eq!(report_line(&report, "Use front artwork on wrap"), "no");
    assert_eq!(report_line(&report, "Front artwork SHA-256"), "(not used)");
    let wrap_sha =
        sha256_hex_bytes(&fs::read(book.parent().unwrap().join("cover-wrap.jpg")).unwrap());
    assert_eq!(report_line(&report, "Wrap artwork SHA-256"), wrap_sha);
    assert_eq!(
        report_line(&report, "Trim"),
        size(setup.trim_mm.width_mm, setup.trim_mm.height_mm)
    );
    assert_eq!(
        report_line(&report, "Bleed top"),
        mm_pt(setup.bleed_mm.top_mm)
    );
    assert_eq!(report_line(&report, "Bleed uniform"), "yes");
    assert_eq!(report_line(&report, "Spine source"), "Leaf caliper");
    assert_eq!(report_line(&report, "Page count"), "400");
    assert_eq!(
        report_line(&report, "Leaf caliper"),
        mm_pt(match setup.spine {
            iriebook::utilities::print_cover::SpineWidth::LeafCaliper {
                leaf_caliper_mm, ..
            } => leaf_caliper_mm,
            other => panic!("expected leaf caliper setup, found {other:?}"),
        })
    );
    let expected_spine = profile_geometry.spine_width_mm;
    assert_eq!(
        report_line(&report, "Formula"),
        format!(
            "400 pages × ({} / 2) + {} = {}",
            mm_pt(0.1334),
            mm_pt(1.0),
            mm_pt(expected_spine)
        )
    );
    assert_eq!(
        report_line(&report, "Resolved spine"),
        mm_pt(expected_spine)
    );
    assert_eq!(
        report_line(&report, "Media (with bleed)"),
        size(
            profile_geometry.media_width_mm,
            profile_geometry.media_height_mm
        )
    );
    assert_eq!(
        report_line(&report, "Wrap page (no bleed)"),
        size(
            profile_geometry.page_width_mm,
            profile_geometry.page_height_mm
        )
    );
    assert_eq!(
        report_pt_list(&report, "Derived MediaBox / BleedBox:"),
        media
            .iter()
            .map(|value| (value * 1000.0).round() / 1000.0)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        report_pt_list(&report, "Derived TrimBox:"),
        trim.iter()
            .map(|value| (value * 1000.0).round() / 1000.0)
            .collect::<Vec<_>>()
    );

    let document = lopdf::Document::load(&wrap_pdf).unwrap();
    let pages = document.get_pages();
    assert_eq!(pages.len(), 1);
    let page_id = *pages.get(&1).unwrap();
    let actual_media = page_box(&document, page_id, b"MediaBox");
    let actual_trim = page_box(&document, page_id, b"TrimBox");
    for (label, actual, expected) in [
        ("profile media x0", actual_media[0], media[0]),
        ("profile media y0", actual_media[1], media[1]),
        ("profile media x1", actual_media[2], media[2]),
        ("profile media y1", actual_media[3], media[3]),
        ("profile trim x0", actual_trim[0], trim[0]),
        ("profile trim y0", actual_trim[1], trim[1]),
        ("profile trim x1", actual_trim[2], trim[2]),
        ("profile trim y1", actual_trim[3], trim[3]),
    ] {
        assert_near(actual, expected, label);
    }

    // Printed edges configured with a full wrap and all three edge pictures.
    assert!(report.contains("\nPrinted edges\n"));
    assert_eq!(report_line(&report, "Page order"), "top, side, bottom");
    assert_eq!(
        report_line(&report, "Bleed uniformly"),
        mm_pt(profile_geometry.bleed.left_mm)
    );
    let edge_plan = printed_edges_plan(&profile_geometry).unwrap();
    for (title, next_title, page) in [
        (
            "Top edge",
            "Side edge",
            edge_plan.page(iriebook::utilities::printed_edges::PrintedEdge::Top),
        ),
        (
            "Side edge",
            "Bottom edge",
            edge_plan.page(iriebook::utilities::printed_edges::PrintedEdge::Side),
        ),
        (
            "Bottom edge",
            "",
            edge_plan.page(iriebook::utilities::printed_edges::PrintedEdge::Bottom),
        ),
    ] {
        let heading = format!("\n{title}:\n");
        assert!(report.contains(&heading), "missing {title}\n{report}");
        let section_start = report.find(&heading).unwrap() + heading.len();
        let section_end = if next_title.is_empty() {
            report.len()
        } else {
            report[section_start..]
                .find(&format!("\n{next_title}:\n"))
                .map(|offset| section_start + offset)
                .unwrap_or(report.len())
        };
        let section = &report[section_start..section_end].trim_start();
        assert_eq!(
            report_line(section, "Face (trim)"),
            size(page.width_mm, page.height_mm),
            "{title} face"
        );
        assert_eq!(
            report_line(section, "Page with bleed"),
            size(page.media_width_mm(), page.media_height_mm()),
            "{title} page with bleed"
        );
        // The report repeats the labels per edge; verify the exact derived boxes are present.
        let media_values = page
            .media_box_points()
            .iter()
            .map(|value| format!("{value:.3}"))
            .collect::<Vec<_>>()
            .join(", ");
        let trim_values = page
            .trim_box_points()
            .iter()
            .map(|value| format!("{value:.3}"))
            .collect::<Vec<_>>()
            .join(", ");
        assert!(
            section.contains(&format!("Derived MediaBox / BleedBox: [{media_values}] pt")),
            "missing {title} MediaBox\n{report}"
        );
        assert!(
            section.contains(&format!("Derived TrimBox: [{trim_values}] pt")),
            "missing {title} TrimBox\n{report}"
        );
    }

    let edges_pdf = profile_dir.join("printed_edges.pdf");
    assert!(edges_pdf.is_file());
    let edges_document = lopdf::Document::load(&edges_pdf).unwrap();
    let edge_pages = edges_document.get_pages();
    assert_eq!(edge_pages.len(), 3);
    for (index, page) in edge_plan.pages.iter().enumerate() {
        let page_id = *edge_pages.get(&((index + 1) as u32)).unwrap();
        let media_box = page_box(&edges_document, page_id, b"MediaBox");
        let trim_box = page_box(&edges_document, page_id, b"TrimBox");
        let expected_media = page.media_box_points();
        let expected_trim = page.trim_box_points();
        for i in 0..4 {
            assert_near(media_box[i], expected_media[i], "printed edges MediaBox");
            assert_near(trim_box[i], expected_trim[i], "printed edges TrimBox");
        }
    }
}

#[test]
fn partial_edge_set_is_not_reported_as_printed_edges() {
    let real = associated_book();
    let book = &real.book;
    let root = book.parent().unwrap();
    write_front_artwork(root);
    write_picture(&root.join("cover-wrap.jpg"), 1200, 846, 30);
    write_picture(&root.join("cover-edge-top.jpg"), 640, 160, 55);
    write_picture(&root.join("cover-edge-side.jpg"), 160, 640, 95);
    // Missing cover-edge-bottom.jpg: partial sets are not an edge job.
    let mut setup = iriebook::resource_access::cover_store::load_cover_config(book)
        .unwrap()
        .unwrap()
        .print_setup;
    setup.spine = iriebook::utilities::print_cover::SpineWidth::PerPage {
        page_count: 320,
        thickness_per_page_mm: 0.1,
        allowance_mm: 0.5,
    };
    save_legacy_setup(book, setup);
    let export_merge = merge("Partial Edges");
    real.workflow
        .export_wrap(book, &export_merge, Some(320))
        .expect("legacy wrap export with partial edge pictures should still render");
    let sidecar = cover_root(book).join("exports/wrap-measurements.txt");
    let report = fs::read_to_string(&sidecar).unwrap();
    assert!(
        !report.contains("Printed edges"),
        "partial edge pictures must not configure printed edges:\n{report}"
    );
    assert_eq!(report_line(&report, "Spine source"), "Thickness per page");
    assert_eq!(report_line(&report, "Page count"), "320");
    assert_eq!(report_line(&report, "Thickness per page"), mm_pt(0.1));
    assert_eq!(report_line(&report, "Allowance"), mm_pt(0.5));
    assert_eq!(
        report_line(&report, "Formula"),
        format!(
            "320 pages × {} + {} = {}",
            mm_pt(0.1),
            mm_pt(0.5),
            mm_pt(32.5)
        )
    );
    assert_eq!(report_line(&report, "Resolved spine"), mm_pt(32.5));
    let wrap_sha = sha256_hex_bytes(&fs::read(root.join("cover-wrap.jpg")).unwrap());
    assert_eq!(report_line(&report, "Wrap artwork SHA-256"), wrap_sha);
    assert_eq!(report_line(&report, "Front artwork SHA-256"), "(not used)");
    assert!(!cover_root(book).join("exports/printed_edges.pdf").exists());
}
