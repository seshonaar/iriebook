//! Real DesignCraft acceptance for the printed-edges PDF export.

#![cfg(unix)]

use image::{Rgb, RgbImage};
use iriebook::engines::print_cover::calculate_paperback_wrap;
use iriebook::engines::printed_edges::printed_edges_plan;
use iriebook::resource_access::DesignCraftCli;
use iriebook::resource_access::designcraft::DesignCraftInspector;
use iriebook::resource_access::printed_edges::DesignCraftPrintedEdgesRenderer;
use iriebook::utilities::print_cover::{
    Bleed, PaperTrim, PaperbackBinding, PaperbackWrapSpec, SpineWidth, mm_to_points,
};
use iriebook::utilities::printed_edges::{PrintedEdge, PrintedEdgeDigests};
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn write_edge_picture(path: &Path, width: u32, height: u32, seed: u8) {
    let image = RgbImage::from_fn(width, height, |x, y| {
        Rgb([
            seed.wrapping_add((x / 8) as u8),
            seed.wrapping_add((y / 8) as u8),
            120u8.wrapping_add(seed),
        ])
    });
    image.save(path).unwrap();
}

fn pdf_number(object: &lopdf::Object) -> f64 {
    match object {
        lopdf::Object::Real(value) => f64::from(*value),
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
        "{label}: expected {expected:.3} pt, found {actual:.3} pt"
    );
}

#[test]
fn real_designcraft_renders_validated_three_page_printed_edges_pdf() {
    let cli = DesignCraftCli::from_path();
    let version = cli.executable_version().unwrap();
    assert!(
        version.major > 0 || (version.major == 0 && version.minor >= 22),
        "acceptance requires designcraft-cli 0.22.0 or newer, found {version}"
    );

    let directory = TempDir::new().unwrap();
    let top = directory.path().join("edge-top.jpg");
    let side = directory.path().join("edge-side.jpg");
    let bottom = directory.path().join("edge-bottom.jpg");
    write_edge_picture(&top, 640, 160, 20);
    write_edge_picture(&side, 160, 640, 70);
    write_edge_picture(&bottom, 640, 160, 130);
    let images = iriebook::resource_access::edge_artwork::StagedEdgeArtwork {
        top,
        side,
        bottom,
        digests: PrintedEdgeDigests::default(),
    };

    let geometry = calculate_paperback_wrap(&PaperbackWrapSpec {
        trim: PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        bleed: Bleed::all(3.0),
        fold_safety_mm: 0.0,
        minimum_spine_lettering_mm: 0.0,
        binding: PaperbackBinding::PerfectBound,
        spine: SpineWidth::Direct { width_mm: 20.0 },
    })
    .unwrap();
    let plan = printed_edges_plan(&geometry).unwrap();
    let output = directory.path().join("printed_edges.pdf");

    let render = cli
        .render_printed_edges_pdf(
            &images,
            &plan,
            &output,
            "Synthetic Book",
            "Synthetic Author",
        )
        .expect("printed edges should render with the installed DesignCraft CLI");

    assert_eq!(render.path, output);
    assert_eq!(render.pages, 3);
    assert!(render.validation.valid, "{:?}", render.validation.issues);
    assert_eq!(render.validation.standard, "PDF/X-1a:2003");
    assert!(output.is_file());

    let document = lopdf::Document::load(&output).unwrap();
    let pages = document.get_pages();
    assert_eq!(pages.len(), 3);
    for (index, expected) in plan.pages.iter().enumerate() {
        let page_id = *pages.get(&(index as u32 + 1)).unwrap();
        let media = page_box(&document, page_id, b"MediaBox");
        let trim = page_box(&document, page_id, b"TrimBox");
        assert_near(
            media[2],
            mm_to_points(expected.media_width_mm()),
            "media width",
        );
        assert_near(
            media[3],
            mm_to_points(expected.media_height_mm()),
            "media height",
        );
        assert_near(trim[0], mm_to_points(expected.bleed.left_mm), "trim left");
        assert_near(trim[1], mm_to_points(expected.bleed.top_mm), "trim top");
        assert_near(
            trim[2],
            mm_to_points(expected.bleed.left_mm + expected.width_mm),
            "trim width",
        );
        assert_near(
            trim[3],
            mm_to_points(expected.bleed.top_mm + expected.height_mm),
            "trim height",
        );
    }
    assert_eq!(
        plan.pages.iter().map(|page| page.edge).collect::<Vec<_>>(),
        vec![PrintedEdge::Top, PrintedEdge::Side, PrintedEdge::Bottom]
    );

    println!(
        "designcraft-cli {}: validated 3-page printed edges PDF at {} bytes",
        version,
        fs::metadata(&output).unwrap().len()
    );
}
