//! Real DesignCraft 0.23.0 acceptance for paperback-wrap story results.

#![cfg(unix)]

use image::{Rgb, RgbImage};
use iriebook::managers::cover_workflow::CoverWorkflow;
use iriebook::managers::printed_edges::PrintedEdgesExporter;
use iriebook::resource_access::DesignCraftCli;
use iriebook::resource_access::barcode::PngBarcodeRenderer;
use iriebook::resource_access::cover_store::{load_cover_state, save_cover_config};
use iriebook::resource_access::designcraft::DesignCraftInspector;
use iriebook::utilities::cover_metadata::CoverMergeFields;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

fn starter_template() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/cover-starter.designcraft")
}

fn write_synthetic_artwork(book_dir: &Path) {
    let front = RgbImage::from_fn(450, 675, |x, y| {
        Rgb([
            (40 + x / 9) as u8,
            (70 + y / 9) as u8,
            (110 + (x + y) / 18) as u8,
        ])
    });
    front.save(book_dir.join("cover-art.jpg")).unwrap();

    let wrap = RgbImage::from_fn(1000, 705, |x, y| {
        Rgb([
            (30 + x / 20) as u8,
            (50 + y / 14) as u8,
            (90 + (x + y) / 28) as u8,
        ])
    });
    wrap.save(book_dir.join("cover-wrap.jpg")).unwrap();
}

fn assert_pdf(path: &Path) -> u64 {
    let bytes = fs::read(path).unwrap();
    assert!(
        bytes.starts_with(b"%PDF-"),
        "{} is not a PDF artifact",
        path.display()
    );
    let document = lopdf::Document::load(path).unwrap();
    assert_eq!(
        document.get_pages().len(),
        1,
        "{} should be one wrap page",
        path.display()
    );
    bytes.len() as u64
}

#[test]
fn real_designcraft_wrap_with_story_checks_previews_and_exports() {
    let cli = DesignCraftCli::from_path();
    let version = cli.executable_version().unwrap();
    assert!(
        version.major > 0 || (version.major == 0 && version.minor >= 23),
        "acceptance requires designcraft-cli 0.23.0 or newer, found {version}"
    );
    assert_eq!(
        (version.major, version.minor, version.patch),
        (0, 23, 0),
        "this regression was reported on designcraft-cli 0.23.0"
    );

    let starter = starter_template();
    let inspection = cli.inspect_template(&starter).unwrap();
    assert!(
        !inspection.story_ids.is_empty(),
        "wrap fixture must exercise story.get checks"
    );
    let story_count = inspection.story_ids.len();

    let temp = TempDir::new().unwrap();
    let workspace = temp.path().join("workspace");
    let book_dir = temp.path().join("synthetic-book");
    fs::create_dir_all(&workspace).unwrap();
    fs::create_dir_all(&book_dir).unwrap();
    let book = book_dir.join("book.md");
    fs::write(&book, "# Synthetic Book\n").unwrap();
    fs::write(
        book_dir.join("metadata.yaml"),
        "---\ntitle: \"Synthetic Book\"\nauthor: \"Synthetic Author\"\nlanguage: en\n---\n",
    )
    .unwrap();
    write_synthetic_artwork(&book_dir);

    let workflow = CoverWorkflow::new(
        Arc::new(DesignCraftCli::from_path()),
        Arc::new(DesignCraftCli::from_path()),
        Arc::new(DesignCraftCli::from_path()),
        Arc::new(DesignCraftCli::from_path()),
        Arc::new(PngBarcodeRenderer),
        Arc::new(iriebook::managers::cover_workflow::OperatorInteriorFacts),
        Arc::new(PrintedEdgesExporter::new(Arc::new(
            DesignCraftCli::from_path(),
        ))),
        workspace,
    );

    workflow
        .import_design(&starter, "synthetic-wrap")
        .expect("the synthetic wrap starter should validate");
    let mut config = workflow
        .associate_design(&book, "synthetic-wrap")
        .expect("the starter should associate with the synthetic book");
    assert_eq!(config.design.name, "synthetic-wrap");
    config.print_setup.use_front_artwork_on_wrap = true;
    save_cover_config(&book, &config).unwrap();

    let merge = CoverMergeFields::new("Synthetic Book", "Synthetic Author")
        .with_series("Synthetic Series")
        .with_volume("2")
        .with_blurb("A short synthetic blurb that fits the back panel.");

    let preview = workflow
        .preview_wrap(&book, &merge, Some(320))
        .expect("preview wrap should render with story checks on designcraft-cli 0.23.0");
    assert!(preview.path.ends_with("wrap-preview.pdf"));
    assert!(preview.printed_edges.is_none());
    assert!(preview.printed_edges_error.is_none());
    let preview_bytes = assert_pdf(&preview.path);
    let after_preview = load_cover_state(&book).unwrap().unwrap();
    assert!(
        after_preview.receipts.last_export.is_none(),
        "preview must not record an export"
    );

    let export = workflow
        .export_wrap(&book, &merge, Some(320))
        .expect("wrap export should render with story checks on designcraft-cli 0.23.0");
    assert!(export.path.ends_with("wrap.pdf"));
    assert!(export.printed_edges.is_none());
    assert!(export.printed_edges_error.is_none());
    let export_bytes = assert_pdf(&export.path);
    assert!(preview.path.exists(), "export must not remove the preview");

    let after_export = load_cover_state(&book).unwrap().unwrap();
    assert_eq!(after_export.config.interior_page_count, Some(320));
    let last_export = after_export
        .receipts
        .last_export
        .expect("wrap export should record its last export");
    assert_eq!(last_export.snapshot.page_count, 320);
    assert_eq!(last_export.snapshot.metadata.title, "Synthetic Book");
    assert_eq!(last_export.snapshot.design_sha256, config.design.sha256);

    println!(
        "designcraft-cli {version}: {story_count} story checks; wrap preview {preview_bytes} bytes, wrap export {export_bytes} bytes"
    );
}
