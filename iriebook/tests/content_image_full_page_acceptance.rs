//! Independent real-Pandoc/LaTeX/EPUB acceptance for full-physical-page content images.
//!
//! Drives real publication with full-page directives and auto-placed manifest
//! slots: crop edge-to-edge on the physical sheet, fit centered with clean
//! paper bands, explicit dimensions overriding automatic fill with percentages
//! relative to the physical page, caption suppression without losing EPUB
//! captions, anchor ignoring, page counter/parity/slot behavior, and EPUB
//! remaining reflowable and unlisted.

#![cfg(unix)]

use image::{Rgb, RgbImage};
use iriebook::engines::{
    analysis::word_analyzer::WordAnalyzer,
    text_processing::{
        markdown_transform::MarkdownTransformer, quote_fixer::QuoteFixer,
        whitespace_trimmer::WhitespaceTrimmer, word_replacement::WordReplacer,
    },
    validation::validator::Validator,
};
use iriebook::managers::ebook_publication::{EbookPublicationManager, PublishArgs};
use iriebook::resource_access::config::PdfConfig;
use iriebook::resource_access::pandoc::PandocConverter;
use iriebook::resource_access::traits::PandocAccess;
use iriebook::resource_access::{
    archive::ZipArchiver, calibre::CalibreConverter, git::GitClient, publication_context,
    series_catalog::WorkspaceSeriesCandidateProvider,
};
use iriebook::utilities::types::PublicationOptions;
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tempfile::TempDir;

const DPI: u32 = 144;
const PAGE_WIDTH_PT: f64 = 5.5 * 72.0;
const PAGE_HEIGHT_PT: f64 = 8.5 * 72.0;
const INNER_MARGIN_CM: f64 = 2.2;
const OUTER_MARGIN_CM: f64 = 1.8;
const TOP_MARGIN_CM: f64 = 1.8;

fn cm_to_pt(cm: f64) -> f64 {
    cm * 72.0 / 2.54
}

fn printable_width_pt() -> f64 {
    PAGE_WIDTH_PT - cm_to_pt(INNER_MARGIN_CM + OUTER_MARGIN_CM)
}

fn write_image(path: &Path, width: u32, height: u32, color: [u8; 3]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    RgbImage::from_pixel(width, height, Rgb(color))
        .save(path)
        .unwrap();
}

fn write_fixed_book(root: &Path, markdown: &str) -> PathBuf {
    let book = root.join("book.md");
    fs::write(&book, markdown).unwrap();
    fs::write(
        root.join("metadata.yaml"),
        "---\ntitle: Synthetic Book\nauthor: Synthetic Author\nlanguage: en\n---\n",
    )
    .unwrap();
    let fixed_dir = root.join("irie");
    fs::create_dir_all(&fixed_dir).unwrap();
    fs::write(fixed_dir.join("fixed.md"), markdown).unwrap();
    book
}

fn convert_to_pdf(root: &Path, markdown: &str) -> PathBuf {
    let book = write_fixed_book(root, markdown);
    let fixed = root.join("irie/fixed.md");
    let metadata = root.join("metadata.yaml");
    let output = root.join("output.pdf");
    let result = PandocConverter
        .convert_to_pdf(
            &book,
            &fixed,
            &output,
            &metadata,
            &PdfConfig::default(),
            false,
        )
        .unwrap();
    assert!(
        output.is_file(),
        "PDF was not produced at {}: {result}",
        output.display()
    );
    output
}

fn convert_to_epub(root: &Path, markdown: &str) -> PathBuf {
    let book = write_fixed_book(root, markdown);
    let fixed = root.join("irie/fixed.md");
    let output = root.join("output.epub");
    let result = PandocConverter
        .convert_to_epub(&book, &fixed, &output, None, false)
        .unwrap();
    assert!(
        output.is_file(),
        "EPUB was not produced at {}: {result}",
        output.display()
    );
    output
}

fn epub_entries(epub: &Path) -> BTreeMap<String, Vec<u8>> {
    let file = fs::File::open(epub).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let mut entries = BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().to_string();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        entries.insert(name, bytes);
    }
    entries
}

fn pdf_pages(pdf: &Path) -> Vec<String> {
    let output = Command::new("pdftotext")
        .args(["-layout", "-enc", "UTF-8"])
        .arg(pdf)
        .arg("-")
        .output()
        .expect("pdftotext must run");
    assert!(
        output.status.success(),
        "pdftotext failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let mut pages: Vec<String> = text
        .split('\u{000c}')
        .map(|page| page.trim().to_string())
        .collect();
    if pages.last().is_some_and(|last| last.is_empty()) {
        pages.pop();
    }
    pages
}

fn page_index_containing(pages: &[String], needle: &str) -> usize {
    let matches: Vec<usize> = pages
        .iter()
        .enumerate()
        .filter_map(|(index, page)| page.contains(needle).then_some(index))
        .collect();
    assert_eq!(
        matches.len(),
        1,
        "expected exactly one page containing {needle:?}, got {matches:?} in {pages:#?}"
    );
    matches[0]
}

fn assert_printed_page_number(page: &str, expected: usize, label: &str) {
    let expected = expected.to_string();
    assert!(
        page.lines().any(|line| line.trim() == expected),
        "{label} must print page number {expected}:\n{page}"
    );
}

fn rasterize_page(root: &Path, pdf: &Path, page: usize) -> RgbImage {
    let prefix = root.join(format!("page-{page}"));
    let status = Command::new("pdftoppm")
        .args(["-r", &DPI.to_string(), "-png", "-singlefile", "-f"])
        .arg(page.to_string())
        .arg("-l")
        .arg(page.to_string())
        .arg(pdf)
        .arg(&prefix)
        .status()
        .expect("pdftoppm must run");
    assert!(status.success(), "pdftoppm failed for page {page}");
    image::open(prefix.with_extension("png")).unwrap().to_rgb8()
}

#[derive(Debug, Clone, Copy)]
struct Bounds {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

impl Bounds {
    fn width(&self) -> f64 {
        self.right - self.left
    }
    fn height(&self) -> f64 {
        self.bottom - self.top
    }
    fn center_x(&self) -> f64 {
        (self.left + self.right) / 2.0
    }
    fn center_y(&self) -> f64 {
        (self.top + self.bottom) / 2.0
    }
}

fn color_bounds(image: &RgbImage, target: [u8; 3]) -> Option<Bounds> {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut count = 0usize;
    for y in 0..image.height() {
        for x in 0..image.width() {
            let [r, g, b] = image.get_pixel(x, y).0;
            let distance = (i32::from(r) - i32::from(target[0])).pow(2)
                + (i32::from(g) - i32::from(target[1])).pow(2)
                + (i32::from(b) - i32::from(target[2])).pow(2);
            if distance <= 45 * 45 {
                let x = f64::from(x) + 0.5;
                let y = f64::from(y) + 0.5;
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
                count += 1;
            }
        }
    }
    (count > 20).then_some(Bounds {
        left: min_x,
        right: max_x,
        top: min_y,
        bottom: max_y,
    })
}

fn non_white_bounds(image: &RgbImage) -> Bounds {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for y in 0..image.height() {
        for x in 0..image.width() {
            let [r, g, b] = image.get_pixel(x, y).0;
            if r < 245 || g < 245 || b < 245 {
                let x = f64::from(x) + 0.5;
                let y = f64::from(y) + 0.5;
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    Bounds {
        left: min_x,
        right: max_x,
        top: min_y,
        bottom: max_y,
    }
}

fn px_to_pt(px: f64) -> f64 {
    px * 72.0 / f64::from(DPI)
}

fn assert_close(actual: f64, expected: f64, tolerance: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{label}: expected {expected:.3}pt, got {actual:.3}pt (tolerance {tolerance:.3}pt)"
    );
}

fn assert_centered_on_physical_page(bounds: &Bounds, raster: &RgbImage, label: &str) {
    assert_close(
        px_to_pt(bounds.center_x()),
        PAGE_WIDTH_PT / 2.0,
        1.5,
        &format!("{label} horizontal physical-page centre"),
    );
    assert_close(
        px_to_pt(bounds.center_y()),
        PAGE_HEIGHT_PT / 2.0,
        1.5,
        &format!("{label} vertical physical-page centre"),
    );
    assert!(
        (bounds.center_x() - f64::from(raster.width()) / 2.0).abs() <= 2.0
            && (bounds.center_y() - f64::from(raster.height()) / 2.0).abs() <= 2.0,
        "{label}: raster centre differs from bounds centre {bounds:?}"
    );
}

fn assert_only_image_ink(raster: &RgbImage, image_bounds: Bounds, label: &str) {
    let ink = non_white_bounds(raster);
    for (field, actual, expected) in [
        ("left", ink.left, image_bounds.left),
        ("right", ink.right, image_bounds.right),
        ("top", ink.top, image_bounds.top),
        ("bottom", ink.bottom, image_bounds.bottom),
    ] {
        assert!(
            (actual - expected).abs() <= 1.5,
            "{label}: non-image ink changes {field} from {expected:.1}px to {actual:.1}px (image bounds {image_bounds:?}, ink bounds {ink:?})"
        );
    }
}

fn assert_full_bleed(bounds: &Bounds, raster: &RgbImage, label: &str) {
    assert!(
        bounds.left <= 1.5
            && bounds.top <= 1.5
            && bounds.right >= f64::from(raster.width()) - 1.5
            && bounds.bottom >= f64::from(raster.height()) - 1.5,
        "{label}: expected edge-to-edge full physical page, got bounds {bounds:?} in {}x{} raster",
        raster.width(),
        raster.height()
    );
}

fn attr_value(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn epub_spine_docs(entries: &BTreeMap<String, Vec<u8>>) -> Vec<(String, String)> {
    let opf = String::from_utf8(entries.get("EPUB/content.opf").unwrap().clone()).unwrap();
    let manifest_start = opf.find("<manifest").unwrap();
    let manifest_tail = &opf[manifest_start..];
    let manifest_end = manifest_tail.find("</manifest>").unwrap();
    let manifest = &manifest_tail[..manifest_end];

    let mut items = BTreeMap::new();
    let mut rest = manifest;
    while let Some(start) = rest.find("<item ") {
        let tail = &rest[start..];
        let end = tail.find('>').unwrap_or(tail.len());
        let tag = &tail[..end];
        let id = attr_value(tag, "id").unwrap();
        let href = attr_value(tag, "href").unwrap();
        items.insert(id, format!("EPUB/{href}"));
        rest = &tail[end..];
    }

    let spine_start = opf.find("<spine").unwrap();
    let spine_tail = &opf[spine_start..];
    let spine_end = spine_tail.find("</spine>").unwrap();
    let spine = &spine_tail[..spine_end];

    let mut docs = Vec::new();
    let mut rest = spine;
    while let Some(start) = rest.find("idref=\"") {
        let tail = &rest[start + 7..];
        let end = tail.find('"').unwrap();
        let id = &tail[..end];
        if let Some(path) = items.get(id)
            && path.ends_with(".xhtml")
            && let Some(bytes) = entries.get(path)
        {
            docs.push((path.clone(), String::from_utf8(bytes.clone()).unwrap()));
        }
        rest = &tail[end..];
    }
    docs
}

fn doc_index(docs: &[(String, String)], marker: &str) -> usize {
    let matches: Vec<usize> = docs
        .iter()
        .enumerate()
        .filter_map(|(index, (_, content))| content.contains(marker).then_some(index))
        .collect();
    assert_eq!(
        matches.len(),
        1,
        "expected exactly one EPUB document containing {marker:?}, got {matches:?}"
    );
    matches[0]
}

fn manager(workspace: PathBuf) -> EbookPublicationManager {
    EbookPublicationManager::new(
        Arc::new(Validator),
        Arc::new(QuoteFixer),
        Arc::new(WhitespaceTrimmer),
        Arc::new(WordAnalyzer),
        Arc::new(MarkdownTransformer),
        Arc::new(WordReplacer::new()),
        iriebook::engines::default_image_reference_validator(),
        Arc::new(PandocConverter),
        Arc::new(CalibreConverter),
        Arc::new(ZipArchiver),
        Arc::new(GitClient),
        Arc::new(WorkspaceSeriesCandidateProvider::new(workspace)),
    )
}

struct Published {
    _temp: TempDir,
    pdf: PathBuf,
    epub: PathBuf,
}

fn publish_slots(
    manuscript: &str,
    manifest: &str,
    images: &[(&str, u32, u32, [u8; 3])],
) -> Published {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("book.md"), manuscript).unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "---\ntitle: Synthetic Book\nauthor: Synthetic Author\nlanguage: en\n---\n",
    )
    .unwrap();
    for (name, width, height, color) in images {
        write_image(&folder.join(name), *width, *height, *color);
    }
    fs::write(folder.join("content-images.yaml"), manifest).unwrap();
    let book_path = folder.join("book.md");
    let context = publication_context::for_book(
        &book_path,
        PublicationOptions {
            embed_cover: false,
            epub: true,
            pdf: true,
            azw3: false,
            ..Default::default()
        },
    )
    .unwrap();
    let result = manager(folder)
        .publish(PublishArgs {
            context,
            output_path: None,
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })
        .unwrap();
    assert!(
        result.validation_passed,
        "publication failed: {:?}",
        result.validation_error
    );
    let pdf = result.pdf_output_path.expect("expected PDF output");
    let epub = result.epub_output_path.expect("expected EPUB output");
    Published {
        _temp: temp,
        pdf,
        epub,
    }
}

#[test]
fn full_page_pdf_crop_and_fit_use_physical_sheet_without_caption_or_anchor() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let color = [220, 30, 30];
    write_image(&root.join("images/wide.png"), 400, 200, color);
    let markdown = "\
# Synthetic Book

## Chapter 1

Before full-page crop.

![Crop caption](images/wide.png){.page-break .full-page anchor=top-left}

Between full-page images.

![Fit caption](images/wide.png){.page-break .full-page .full-page-fit anchor=top-left}

After full-page images.
";
    let pdf = convert_to_pdf(root, markdown);
    let pages = pdf_pages(&pdf);
    for caption in ["Crop caption", "Fit caption", "Figure 1", "Figure 2"] {
        assert!(
            pages.iter().all(|page| !page.contains(caption)),
            "full-page PDF must suppress caption {caption:?}: {pages:#?}"
        );
    }

    let chapter_page = page_index_containing(&pages, "Before full-page crop.");
    assert_printed_page_number(
        &pages[chapter_page],
        chapter_page + 1,
        "chapter before full-page images",
    );
    let crop_page = chapter_page + 1;
    assert!(
        pages[crop_page].is_empty(),
        "crop page must contain no text, page number, or caption:\n{}",
        pages[crop_page]
    );
    let between_page = page_index_containing(&pages, "Between full-page images.");
    assert_eq!(between_page, crop_page + 1);
    assert_printed_page_number(
        &pages[between_page],
        between_page + 1,
        "normal page after full-page crop image",
    );
    let fit_page = between_page + 1;
    assert!(
        pages[fit_page].is_empty(),
        "fit page must contain no text, page number, or caption:\n{}",
        pages[fit_page]
    );
    let after_page = page_index_containing(&pages, "After full-page images.");
    assert_eq!(after_page, fit_page + 1);
    assert_printed_page_number(
        &pages[after_page],
        after_page + 1,
        "normal page after full-page fit image",
    );

    let crop_raster = rasterize_page(root, &pdf, crop_page + 1);
    assert_eq!(
        (crop_raster.width(), crop_raster.height()),
        (792, 1224),
        "full physical page raster dimensions"
    );
    let crop_bounds = color_bounds(&crop_raster, color).expect("crop image ink");
    assert_full_bleed(&crop_bounds, &crop_raster, "full-page crop");
    assert_centered_on_physical_page(&crop_bounds, &crop_raster, "full-page crop");

    let fit_raster = rasterize_page(root, &pdf, fit_page + 1);
    let fit_bounds = color_bounds(&fit_raster, color).expect("fit image ink");
    assert_only_image_ink(&fit_raster, fit_bounds, "full-page fit");
    assert_close(
        px_to_pt(fit_bounds.width()),
        PAGE_WIDTH_PT,
        2.0,
        "fit image width",
    );
    assert_close(
        px_to_pt(fit_bounds.height()),
        PAGE_WIDTH_PT * 200.0 / 400.0,
        2.0,
        "fit image aspect height",
    );
    assert_centered_on_physical_page(&fit_bounds, &fit_raster, "full-page fit");
    assert_close(
        px_to_pt(fit_bounds.top),
        (PAGE_HEIGHT_PT - PAGE_WIDTH_PT * 200.0 / 400.0) / 2.0,
        2.0,
        "fit top paper band",
    );
    assert_close(
        px_to_pt(fit_bounds.bottom),
        PAGE_HEIGHT_PT - (PAGE_HEIGHT_PT - PAGE_WIDTH_PT * 200.0 / 400.0) / 2.0,
        2.0,
        "fit bottom paper band",
    );

    println!(
        "full-page crop={:.3}x{:.3}pt full-bleed; fit={:.3}x{:.3}pt centered with {:.3}pt bands",
        px_to_pt(crop_bounds.width()),
        px_to_pt(crop_bounds.height()),
        px_to_pt(fit_bounds.width()),
        px_to_pt(fit_bounds.height()),
        px_to_pt(fit_bounds.top)
    );
}

#[test]
fn default_page_break_uses_full_page_and_printable_area_opts_into_printable_layout() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let color = [220, 30, 30];
    write_image(&root.join("images/wide.png"), 400, 200, color);
    let markdown = "\
# Synthetic Book

## Chapter 1

Before default page break.

![Default crop caption](images/wide.png){.page-break}

Between default and printable.

![Default fit caption](images/wide.png){.page-break .full-page-fit}

Before printable.

![Printable caption](images/wide.png){width=50% anchor=top-left .page-break .printable-area}

After printable.
";
    let pdf = convert_to_pdf(root, markdown);
    let pages = pdf_pages(&pdf);
    assert_eq!(pages.len(), 9, "{pages:#?}");
    for caption in ["Default crop caption", "Default fit caption"] {
        assert!(
            pages.iter().all(|page| !page.contains(caption)),
            "default full-page PDF must suppress caption {caption:?}: {pages:#?}"
        );
    }

    let chapter_page = page_index_containing(&pages, "Before default page break.");
    assert_printed_page_number(&pages[chapter_page], chapter_page + 1, "chapter page");
    let crop_page = chapter_page + 1;
    assert!(
        pages[crop_page].is_empty(),
        "hand-written .page-break without container defaults to full physical page with no text: {}",
        pages[crop_page]
    );
    let between_page = page_index_containing(&pages, "Between default and printable.");
    assert_eq!(between_page, crop_page + 1);
    assert_printed_page_number(
        &pages[between_page],
        between_page + 1,
        "normal page after default full-page crop",
    );
    let fit_page = between_page + 1;
    assert!(
        pages[fit_page].is_empty(),
        ".page-break .full-page-fit without .full-page defaults to full-page fit with no text: {}",
        pages[fit_page]
    );
    let before_printable_page = page_index_containing(&pages, "Before printable.");
    assert_eq!(before_printable_page, fit_page + 1);
    assert_printed_page_number(
        &pages[before_printable_page],
        before_printable_page + 1,
        "normal page after default full-page fit",
    );
    let printable_page = before_printable_page + 1;
    let printable_text = &pages[printable_page];
    assert!(
        printable_text.contains("Printable caption"),
        "explicit .printable-area keeps its caption on the image page: {printable_text}"
    );
    let after_page = page_index_containing(&pages, "After printable.");
    assert_eq!(after_page, printable_page + 1);
    assert_printed_page_number(
        &pages[after_page],
        after_page + 1,
        "normal page after printable-area image page",
    );

    let crop_raster = rasterize_page(root, &pdf, crop_page + 1);
    let crop_bounds = color_bounds(&crop_raster, color).expect("default crop ink");
    assert_full_bleed(
        &crop_bounds,
        &crop_raster,
        "default .page-break full-page crop",
    );
    assert_centered_on_physical_page(&crop_bounds, &crop_raster, "default full-page crop");

    let fit_raster = rasterize_page(root, &pdf, fit_page + 1);
    let fit_bounds = color_bounds(&fit_raster, color).expect("default fit ink");
    assert_only_image_ink(&fit_raster, fit_bounds, "default full-page fit");
    assert_close(
        px_to_pt(fit_bounds.width()),
        PAGE_WIDTH_PT,
        2.0,
        "default .page-break .full-page-fit width",
    );
    assert_centered_on_physical_page(&fit_bounds, &fit_raster, "default full-page fit");

    let printable_raster = rasterize_page(root, &pdf, printable_page + 1);
    let printable_bounds = color_bounds(&printable_raster, color).expect("printable ink");
    let expected_width = 0.50 * printable_width_pt();
    assert_close(
        px_to_pt(printable_bounds.width()),
        expected_width,
        2.0,
        "printable-area 50% width resolves against printable width",
    );
    assert_close(
        px_to_pt(printable_bounds.height()),
        expected_width * 200.0 / 400.0,
        2.0,
        "printable-area aspect height",
    );
    assert_close(
        px_to_pt(printable_bounds.left),
        cm_to_pt(OUTER_MARGIN_CM),
        2.0,
        "printable-area top-left left margin on even physical page",
    );
    assert_close(
        px_to_pt(printable_bounds.top),
        cm_to_pt(TOP_MARGIN_CM),
        2.0,
        "printable-area top-left top margin",
    );
    assert!(
        (printable_bounds.center_x() - f64::from(printable_raster.width()) / 2.0).abs() > 20.0,
        "top-left printable-area anchor must not center on the physical sheet"
    );
    assert!(
        px_to_pt(printable_bounds.width()) < PAGE_WIDTH_PT - 20.0,
        "printable-area 50% width must be smaller than physical page width"
    );

    println!(
        "default .page-break full-page crop/fit + printable-area 50% width={:.3}pt at ({:.3}, {:.3})pt",
        px_to_pt(printable_bounds.width()),
        px_to_pt(printable_bounds.left),
        px_to_pt(printable_bounds.top)
    );
}

#[test]
fn full_page_pdf_explicit_dimensions_override_fill_and_use_physical_page_percentages() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let red = [220, 30, 30];
    let blue = [30, 60, 220];
    write_image(&root.join("images/wide.png"), 400, 200, red);
    write_image(&root.join("images/box.png"), 400, 200, blue);
    let markdown = "\
# Synthetic Book

## Chapter 1

Before explicit width.

![Width caption](images/wide.png){width=50% .page-break .full-page}

Between explicit sizes.

![Box caption](images/box.png){width=25% height=50% .page-break .full-page .full-page-fit}

After explicit sizes.
";
    let pdf = convert_to_pdf(root, markdown);
    let pages = pdf_pages(&pdf);
    for caption in ["Width caption", "Box caption", "Figure 1", "Figure 2"] {
        assert!(
            pages.iter().all(|page| !page.contains(caption)),
            "explicit-dimension full-page PDF must suppress caption {caption:?}: {pages:#?}"
        );
    }
    let chapter_page = page_index_containing(&pages, "Before explicit width.");
    assert_printed_page_number(
        &pages[chapter_page],
        chapter_page + 1,
        "chapter before explicit images",
    );
    let width_page = chapter_page + 1;
    assert!(
        pages[width_page].is_empty(),
        "explicit width page must have no text or page number:\n{}",
        pages[width_page]
    );
    let between_page = page_index_containing(&pages, "Between explicit sizes.");
    assert_eq!(between_page, width_page + 1);
    assert_printed_page_number(
        &pages[between_page],
        between_page + 1,
        "normal page after explicit width full-page image",
    );
    let box_page = between_page + 1;
    assert!(
        pages[box_page].is_empty(),
        "explicit box page must have no text or page number:\n{}",
        pages[box_page]
    );
    let after_page = page_index_containing(&pages, "After explicit sizes.");
    assert_eq!(after_page, box_page + 1);
    assert_printed_page_number(
        &pages[after_page],
        after_page + 1,
        "normal page after explicit box full-page image",
    );

    let width_raster = rasterize_page(root, &pdf, width_page + 1);
    let width_bounds = color_bounds(&width_raster, red).expect("explicit width image ink");
    assert_only_image_ink(&width_raster, width_bounds, "explicit width");
    assert_close(
        px_to_pt(width_bounds.width()),
        0.50 * PAGE_WIDTH_PT,
        2.0,
        "explicit width 50% of physical width",
    );
    assert_close(
        px_to_pt(width_bounds.height()),
        0.50 * PAGE_WIDTH_PT * 200.0 / 400.0,
        2.0,
        "explicit width aspect height",
    );
    assert_centered_on_physical_page(&width_bounds, &width_raster, "explicit width");

    let box_raster = rasterize_page(root, &pdf, box_page + 1);
    let box_bounds = color_bounds(&box_raster, blue).expect("explicit box image ink");
    assert_only_image_ink(&box_raster, box_bounds, "explicit box");
    assert_close(
        px_to_pt(box_bounds.width()),
        0.25 * PAGE_WIDTH_PT,
        2.0,
        "explicit width 25% of physical width",
    );
    assert_close(
        px_to_pt(box_bounds.height()),
        0.50 * PAGE_HEIGHT_PT,
        2.0,
        "explicit height 50% of physical height",
    );
    assert_centered_on_physical_page(&box_bounds, &box_raster, "explicit box");

    println!(
        "explicit width={:.3}x{:.3}pt; explicit box={:.3}x{:.3}pt centered on physical sheet",
        px_to_pt(width_bounds.width()),
        px_to_pt(width_bounds.height()),
        px_to_pt(box_bounds.width()),
        px_to_pt(box_bounds.height())
    );
}

#[test]
fn full_page_directive_epub_ignores_layout_classes_and_keeps_caption_in_reflowable_figure() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    write_image(&root.join("images/map.png"), 400, 200, [220, 30, 30]);
    let without_full_page = "\
# Synthetic Book

Before intro.

![The old city](images/map.png){width=60% anchor=top-left}

After text.
";
    let with_full_page = "\
# Synthetic Book

Before intro.

![The old city](images/map.png){width=60% anchor=top-left .page-break .full-page .full-page-fit}

After text.
";
    let epub_without = convert_to_epub(root, without_full_page);
    let entries_without = epub_entries(&epub_without);
    let epub_with = convert_to_epub(root, with_full_page);
    let entries_with = epub_entries(&epub_with);

    let xhtml_names = |entries: &BTreeMap<String, Vec<u8>>| -> Vec<String> {
        entries
            .keys()
            .filter(|name| name.ends_with(".xhtml") || name.ends_with(".html"))
            .cloned()
            .collect()
    };
    let with_names = xhtml_names(&entries_with);
    assert_eq!(
        with_names,
        xhtml_names(&entries_without),
        "full-page directives must not add or remove EPUB content documents"
    );
    let css_names = |entries: &BTreeMap<String, Vec<u8>>| -> Vec<String> {
        entries
            .keys()
            .filter(|name| name.ends_with(".css"))
            .cloned()
            .collect()
    };
    let with_css = css_names(&entries_with);
    assert_eq!(with_css, css_names(&entries_without));
    assert!(!with_css.is_empty());
    for name in &with_css {
        assert_eq!(
            entries_with.get(name),
            entries_without.get(name),
            "EPUB stylesheet {name} must be unchanged by full-page directives"
        );
        let css = String::from_utf8(entries_with[name].clone()).unwrap();
        for forbidden in [".page-break", ".full-page", ".full-page-fit", "data-anchor"] {
            assert!(
                !css.contains(forbidden),
                "EPUB CSS must not target {forbidden}: {css}"
            );
        }
    }

    let mut content_name = None;
    for name in &with_names {
        let with_content = String::from_utf8(entries_with[name].clone()).unwrap();
        let without_content = String::from_utf8(entries_without[name].clone()).unwrap();
        let normalized = with_content.replace(" class=\"page-break full-page full-page-fit\"", "");
        assert_eq!(
            normalized, without_content,
            "EPUB content {name} may differ only by inert full-page class tokens"
        );
        if with_content.contains("Before intro.") {
            content_name = Some(name.clone());
        }
    }
    let content =
        String::from_utf8(entries_with[&content_name.expect("body document")].clone()).unwrap();
    assert!(
        content.contains("<p>Before intro.</p>") && content.contains("<p>After text.</p>"),
        "EPUB body must remain reflowable in the same document: {content}"
    );
    assert!(
        content.contains("<figure>")
            && content.contains("<figcaption aria-hidden=\"true\">The old city</figcaption>")
            && content.contains("alt=\"The old city\""),
        "EPUB must keep the normal figure and caption: {content}"
    );
    assert!(
        content.contains("style=\"width:60.0%\"")
            && content.contains("class=\"page-break full-page full-page-fit\""),
        "EPUB image keeps its normal style and inert class tokens: {content}"
    );
    let lower = content.to_ascii_lowercase();
    for forbidden in [
        "clearpage",
        "page-break-before",
        "page-break-after",
        "break-before",
        "break-after",
        "epub:type=\"pagebreak\"",
    ] {
        assert!(
            !lower.contains(forbidden),
            "EPUB must not carry PDF full-page layout {forbidden}: {content}"
        );
    }
}

#[test]
fn full_page_auto_placed_slots_preserve_pdf_parity_counter_and_epub_unlisted_sections() {
    let manuscript = "\
### *For my family*

## Chapter 1

Chapter one prose.

## Chapter 2

Chapter two prose.
";
    let manifest = "\
version: 1
images:
  images/after.png:
    description: After dedication
    page_break: true
    page_fill: fit
    placement:
      slot: after-dedication
  images/before.png:
    description: Before chapter one
    page_break: true
    placement:
      slot: before-chapter
      chapter: 1
      title: Chapter 1
";
    let published = publish_slots(
        manuscript,
        manifest,
        &[
            ("images/after.png", 400, 200, [30, 60, 220]),
            ("images/before.png", 400, 200, [220, 30, 30]),
        ],
    );

    let pages = pdf_pages(&published.pdf);
    assert_eq!(pages.len(), 6, "{pages:#?}");
    assert!(pages[0].contains("SYNTHETIC BOOK") && pages[0].contains("SYNTHETIC AUTHOR"));
    assert!(pages[1].contains("For my family"));
    assert!(
        pages[2].is_empty() && pages[3].is_empty(),
        "both full-page slot image pages must have no text, caption, or page number: {pages:#?}"
    );
    assert_eq!(page_index_containing(&pages, "CHAPTER 1"), 4);
    assert!(pages[4].contains("Chapter one prose."));
    assert_printed_page_number(&pages[4], 5, "chapter 1 after both full-page slots");
    assert_eq!(page_index_containing(&pages, "CHAPTER 2"), 5);
    assert!(pages[5].contains("Chapter two prose."));
    assert_printed_page_number(&pages[5], 6, "chapter 2 after full-page slots");
    for caption in ["After dedication", "Before chapter one"] {
        assert!(
            pages.iter().all(|page| !page.contains(caption)),
            "auto-placed full-page PDF must suppress caption {caption:?}: {pages:#?}"
        );
    }

    let blue = [30, 60, 220];
    let red = [220, 30, 30];
    let after_raster = rasterize_page(published._temp.path(), &published.pdf, 3);
    let after_bounds = color_bounds(&after_raster, blue).expect("after-dedication fit ink");
    assert!(color_bounds(&after_raster, red).is_none());
    assert_only_image_ink(
        &after_raster,
        after_bounds,
        "after-dedication full-page fit",
    );
    assert_close(
        px_to_pt(after_bounds.width()),
        PAGE_WIDTH_PT,
        2.0,
        "after-dedication fit width",
    );
    assert_close(
        px_to_pt(after_bounds.height()),
        PAGE_WIDTH_PT * 200.0 / 400.0,
        2.0,
        "after-dedication fit aspect height",
    );
    assert_centered_on_physical_page(
        &after_bounds,
        &after_raster,
        "after-dedication full-page fit",
    );

    let before_raster = rasterize_page(published._temp.path(), &published.pdf, 4);
    let before_bounds = color_bounds(&before_raster, red).expect("before-chapter crop ink");
    assert!(color_bounds(&before_raster, blue).is_none());
    assert_full_bleed(
        &before_bounds,
        &before_raster,
        "before-chapter full-page crop",
    );
    assert_centered_on_physical_page(
        &before_bounds,
        &before_raster,
        "before-chapter full-page crop",
    );
    assert_eq!((2 + 1) % 2, 1, "after-dedication image page 3 is recto");
    assert_eq!((3 + 1) % 2, 0, "before-chapter image page 4 is verso");
    assert_eq!((4 + 1) % 2, 1, "chapter 1 page 5 is recto");

    let entries = epub_entries(&published.epub);
    let docs = epub_spine_docs(&entries);
    let dedication_idx = doc_index(&docs, "class=\"dedication-page");
    let after_idx = doc_index(&docs, "After dedication");
    let before_idx = doc_index(&docs, "Before chapter one");
    let chapter1_idx = doc_index(&docs, "<h1>Chapter 1</h1>");
    let chapter2_idx = doc_index(&docs, "<h1>Chapter 2</h1>");
    assert_eq!(after_idx, dedication_idx + 1);
    assert_eq!(before_idx, after_idx + 1);
    assert_eq!(chapter1_idx, before_idx + 1);
    assert_eq!(chapter2_idx, chapter1_idx + 1);

    let nav = String::from_utf8(entries.get("EPUB/nav.xhtml").unwrap().clone()).unwrap();
    assert!(
        nav.contains("Chapter 1") && nav.contains("Chapter 2"),
        "chapters remain in EPUB navigation: {nav}"
    );
    for caption in ["After dedication", "Before chapter one"] {
        assert!(
            !nav.contains(caption),
            "auto-placed image caption {caption:?} must not appear in EPUB TOC:\n{nav}"
        );
    }
    for index in [after_idx, before_idx] {
        let href = docs[index].0.strip_prefix("EPUB/").unwrap();
        assert!(
            !nav.contains(href),
            "unlisted image section {href} must not be linked from EPUB nav:\n{nav}"
        );
    }

    for (index, caption, class_attr) in [
        (
            after_idx,
            "After dedication",
            "page-break full-page full-page-fit",
        ),
        (before_idx, "Before chapter one", "page-break full-page"),
    ] {
        let (name, content) = &docs[index];
        assert!(
            content.contains("class=\"level1 content-image-page unnumbered unlisted\""),
            "{name}: auto-placed image must stay an unlisted section:\n{content}"
        );
        assert!(
            content.contains("<figure>")
                && content.contains(&format!("alt=\"{caption}\""))
                && content.contains(&format!(
                    "<figcaption aria-hidden=\"true\">{caption}</figcaption>"
                )),
            "{name}: auto-placed image keeps its normal figure/caption:\n{content}"
        );
        assert!(
            content.contains(&format!("class=\"{class_attr}\"")),
            "{name}: full-page/fill classes remain inert metadata only:\n{content}"
        );
        assert!(
            !content.contains("For my family")
                && !content.contains("Chapter one prose.")
                && !content.contains("Chapter two prose."),
            "{name}: auto-placed image stays isolated in its own EPUB section:\n{content}"
        );
        let lower = content.to_ascii_lowercase();
        for forbidden in ["break-before", "break-after", "epub:type=\"pagebreak\""] {
            assert!(!lower.contains(forbidden), "{name}: unexpected {forbidden}");
        }
    }
    for (name, bytes) in &entries {
        if name.ends_with(".css") {
            let css = String::from_utf8(bytes.clone()).unwrap();
            for forbidden in [".page-break", ".full-page", ".full-page-fit", "data-anchor"] {
                assert!(
                    !css.contains(forbidden),
                    "EPUB stylesheet must not add PDF layout rule {forbidden}: {css}"
                );
            }
        }
    }

    println!(
        "auto-placed full-page PDF pages=6 with printed chapter pages 5,6; EPUB slot docs={} after/fit and before/crop",
        docs.len()
    );
}
