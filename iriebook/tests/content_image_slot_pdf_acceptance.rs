//! Independent real-publication PDF slot-layout acceptance for Slice 6B.
//!
//! Drives `EbookPublicationManager` with real manifests/images and real
//! Pandoc/XeLaTeX output. Verifies suppressed slot-image page display while
//! pages count, dedication blank replacement, before-chapter verso placement
//! with recto chapter opening, parity blank before image on mismatch, no double
//! or between-image-and-chapter blanks, non-target chapter behavior, and
//! preserved caption/dimension/anchor rendering. No-image baseline remains
//! covered by `pdf_frontmatter_blank_pages_acceptance.rs`.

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
use iriebook::resource_access::pandoc::PandocConverter;
use iriebook::resource_access::{
    archive::ZipArchiver, calibre::CalibreConverter, git::GitClient, publication_context,
    series_catalog::WorkspaceSeriesCandidateProvider,
};
use iriebook::utilities::types::PublicationOptions;
use std::fs;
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
const BOTTOM_MARGIN_CM: f64 = 1.8;

const SHORT_BOOK: &str = "\
### *For my family*

## Chapter 1

Chapter one prose.

## Chapter 2

Chapter two prose.
";

struct Published {
    _temp: TempDir,
    pdf: PathBuf,
}

fn cm_to_pt(cm: f64) -> f64 {
    cm * 72.0 / 2.54
}

fn text_width_pt() -> f64 {
    PAGE_WIDTH_PT - cm_to_pt(INNER_MARGIN_CM + OUTER_MARGIN_CM)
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

fn write_png(path: &Path, width: u32, height: u32, color: [u8; 3]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    RgbImage::from_pixel(width, height, Rgb(color))
        .save(path)
        .unwrap();
}

fn publish_pdf(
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
        write_png(&folder.join(name), *width, *height, *color);
    }
    fs::write(folder.join("content-images.yaml"), manifest).unwrap();
    let book_path = folder.join("book.md");
    let context = publication_context::for_book(
        &book_path,
        PublicationOptions {
            embed_cover: false,
            epub: false,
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
    Published { _temp: temp, pdf }
}

fn pdf_page_count(pdf: &Path) -> usize {
    let output = Command::new("pdfinfo")
        .arg(pdf)
        .output()
        .expect("pdfinfo must run");
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    text.lines()
        .find_map(|line| line.strip_prefix("Pages:"))
        .unwrap()
        .trim()
        .parse()
        .unwrap()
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

fn rasterize_page(root: &Path, pdf: &Path, page: usize) -> RgbImage {
    let prefix = root.join(format!("page-{page}"));
    let status = Command::new("pdftoppm")
        .args([
            "-r",
            &DPI.to_string(),
            "-png",
            "-singlefile",
            "-f",
            &page.to_string(),
            "-l",
            &page.to_string(),
        ])
        .arg(pdf)
        .arg(&prefix)
        .status()
        .expect("pdftoppm must run");
    assert!(status.success(), "pdftoppm failed for page {page}");
    image::open(prefix.with_extension("png")).unwrap().to_rgb8()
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

fn non_white_pixel_count(image: &RgbImage) -> usize {
    image
        .pixels()
        .filter(|pixel| {
            let [r, g, b] = pixel.0;
            r < 245 || g < 245 || b < 245
        })
        .count()
}

fn assert_blank_page(pdf: &Path, page_index: usize, text: &str, label: &str) {
    assert!(
        text.is_empty(),
        "{label}: blank PDF page {} contains text:\n{text}",
        page_index + 1
    );
    let temp = TempDir::new().unwrap();
    let raster = rasterize_page(temp.path(), pdf, page_index + 1);
    assert_eq!(
        non_white_pixel_count(&raster),
        0,
        "{label}: blank PDF page {} contains visible ink",
        page_index + 1
    );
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

fn caption_bounds(raster: &RgbImage, image: &Bounds, printable: &Bounds) -> Option<Bounds> {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut count = 0usize;
    for y in 0..raster.height() {
        for x in 0..raster.width() {
            let px = f64::from(x) + 0.5;
            let py = f64::from(y) + 0.5;
            if px < printable.left - 8.0 || px > printable.right + 8.0 {
                continue;
            }
            if py < image.bottom - 1.0 || py > printable.bottom + 2.0 {
                continue;
            }
            let [r, g, b] = raster.get_pixel(x, y).0;
            if r < 170 && g < 170 && b < 170 {
                min_x = min_x.min(px);
                max_x = max_x.max(px);
                min_y = min_y.min(py);
                max_y = max_y.max(py);
                count += 1;
            }
        }
    }
    (count > 10).then_some(Bounds {
        left: min_x,
        right: max_x,
        top: min_y,
        bottom: max_y,
    })
}

fn union_bounds(first: &Bounds, second: &Bounds) -> Bounds {
    Bounds {
        left: first.left.min(second.left),
        right: first.right.max(second.right),
        top: first.top.min(second.top),
        bottom: first.bottom.max(second.bottom),
    }
}

fn printable_text_bounds(raster: &RgbImage, page_index_zero_based: usize) -> Bounds {
    let page_number = page_index_zero_based + 1;
    let (left_margin_cm, right_margin_cm) = if page_number % 2 == 1 {
        (INNER_MARGIN_CM, OUTER_MARGIN_CM)
    } else {
        (OUTER_MARGIN_CM, INNER_MARGIN_CM)
    };
    let scale_x = f64::from(raster.width()) / PAGE_WIDTH_PT;
    let scale_y = f64::from(raster.height()) / PAGE_HEIGHT_PT;
    Bounds {
        left: cm_to_pt(left_margin_cm) * scale_x,
        right: (PAGE_WIDTH_PT - cm_to_pt(right_margin_cm)) * scale_x,
        top: cm_to_pt(TOP_MARGIN_CM) * scale_y,
        bottom: (PAGE_HEIGHT_PT - cm_to_pt(BOTTOM_MARGIN_CM)) * scale_y,
    }
}

fn assert_px_close(actual: f64, expected: f64, tolerance: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{label}: expected {expected:.2}px, got {actual:.2}px (tolerance {tolerance:.2}px)"
    );
}

fn assert_no_ink_outside_printable(raster: &RgbImage, printable: &Bounds, label: &str) {
    let tol = 2.5;
    for y in 0..raster.height() {
        for x in 0..raster.width() {
            let [r, g, b] = raster.get_pixel(x, y).0;
            if r >= 245 && g >= 245 && b >= 245 {
                continue;
            }
            let px = f64::from(x) + 0.5;
            let py = f64::from(y) + 0.5;
            assert!(
                px >= printable.left - tol
                    && px <= printable.right + tol
                    && py >= printable.top - tol
                    && py <= printable.bottom + tol,
                "{label}: ink at ({px:.1}, {py:.1}) falls outside printable area {printable:?} (visible header/footer/page number?)"
            );
        }
    }
}

fn assert_slot_page_has_only(
    pdf: &Path,
    page_index: usize,
    page_text: &str,
    caption_description: Option<&str>,
    color: [u8; 3],
    label: &str,
) -> (RgbImage, Bounds, Bounds) {
    match caption_description {
        None => assert!(
            page_text.is_empty(),
            "{label}: slot page {} without caption must suppress all text/headers/footers/page numbers, got:\n{page_text}",
            page_index + 1
        ),
        Some(description) => {
            let lines: Vec<&str> = page_text
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .collect();
            assert_eq!(
                lines.len(),
                1,
                "{label}: slot page {} must contain only its single caption line and no page number/header/footer:\n{page_text}",
                page_index + 1
            );
            assert!(
                lines[0].starts_with("Figure ") && lines[0].contains(description),
                "{label}: slot page caption {lines:?} must be the figure caption containing {description:?}"
            );
        }
    }
    let temp = TempDir::new().unwrap();
    let raster = rasterize_page(temp.path(), pdf, page_index + 1);
    let printable = printable_text_bounds(&raster, page_index);
    assert_no_ink_outside_printable(&raster, &printable, label);
    let image = color_bounds(&raster, color).unwrap_or_else(|| {
        panic!(
            "{label}: missing expected image pixels on page {}",
            page_index + 1
        )
    });
    assert!(
        image.left >= printable.left - 2.5
            && image.right <= printable.right + 2.5
            && image.top >= printable.top - 2.5
            && image.bottom <= printable.bottom + 2.5,
        "{label}: image {image:?} outside printable area {printable:?}"
    );
    (raster, image, printable)
}

#[test]
fn no_dedication_before_first_chapter_places_suppressed_image_on_verso_and_chapter_on_recto() {
    let manifest = "\
version: 1
images:
  images/before.png:
    width: 50%
    anchor: top-left
    page_break: true
    page_container: printable-area
    placement:
      slot: before-chapter
      chapter: 1
      title: Chapter 1
";
    let published = publish_pdf(
        "## Chapter 1\n\nChapter one prose.\n\n## Chapter 2\n\nChapter two prose.\n",
        manifest,
        &[("images/before.png", 160, 100, [40, 180, 80])],
    );
    let pages = pdf_pages(&published.pdf);
    assert_eq!(pdf_page_count(&published.pdf), pages.len());
    assert_eq!(pages.len(), 4, "{pages:#?}");
    assert!(pages[0].contains("SYNTHETIC BOOK") && pages[0].contains("SYNTHETIC AUTHOR"));
    assert_eq!(page_index_containing(&pages, "CHAPTER 1"), 2);
    assert!(pages[2].contains("Chapter one prose."));
    assert_printed_page_number(&pages[2], 3, "chapter 1 after slot image");
    assert_eq!(page_index_containing(&pages, "CHAPTER 2"), 3);
    assert!(pages[3].contains("Chapter two prose."));
    assert_printed_page_number(&pages[3], 4, "chapter 2 normal flow");
    let (raster, image, printable) = assert_slot_page_has_only(
        &published.pdf,
        1,
        &pages[1],
        None,
        [40, 180, 80],
        "before ch1",
    );
    assert_no_ink_outside_printable(&raster, &printable, "before ch1");
    assert_px_close(
        image.width(),
        0.50 * text_width_pt() * f64::from(DPI) / 72.0,
        5.0,
        "before ch1 image width from 50%",
    );
    assert_px_close(image.left, printable.left, 6.0, "before ch1 top-left");
    assert_px_close(image.top, printable.top, 6.0, "before ch1 top-left");
    // The image occupies physical page 2 (left/verso) and chapter 1 starts page 3 (right/recto).
    assert_eq!((1 + 1) % 2, 0, "image page 2 is even/left/verso");
    assert_eq!((2 + 1) % 2, 1, "chapter page 3 is odd/right/recto");
}

#[test]
fn dedication_after_dedication_image_replaces_first_blank_without_double_blank() {
    let manifest = "\
version: 1
images:
  images/after.png:
    description: After dedication
    width: 60%
    anchor: top-left
    page_break: true
    page_container: printable-area
    placement:
      slot: after-dedication
";
    let published = publish_pdf(
        SHORT_BOOK,
        manifest,
        &[("images/after.png", 180, 120, [190, 40, 40])],
    );
    let pages = pdf_pages(&published.pdf);
    assert_eq!(pdf_page_count(&published.pdf), pages.len());
    assert_eq!(pages.len(), 6, "{pages:#?}");
    assert!(pages[0].contains("SYNTHETIC BOOK"));
    assert!(pages[1].contains("For my family"));
    assert_eq!(page_index_containing(&pages, "After dedication"), 2);
    assert_blank_page(
        &published.pdf,
        3,
        &pages[3],
        "remaining blank after dedication image",
    );
    assert_eq!(page_index_containing(&pages, "CHAPTER 1"), 4);
    assert!(pages[4].contains("Chapter one prose."));
    assert_printed_page_number(&pages[4], 5, "chapter 1 after replaced dedication blank");
    assert_eq!(page_index_containing(&pages, "CHAPTER 2"), 5);
    assert_printed_page_number(&pages[5], 6, "chapter 2 normal flow");
    let (raster, image, printable) = assert_slot_page_has_only(
        &published.pdf,
        2,
        &pages[2],
        Some("After dedication"),
        [190, 40, 40],
        "after dedication",
    );
    let caption_bounds = caption_bounds(&raster, &image, &printable).expect("after caption ink");
    let block = union_bounds(&image, &caption_bounds);
    assert!(caption_bounds.top > image.bottom - 1.0);
    assert_px_close(
        image.width(),
        0.60 * text_width_pt() * f64::from(DPI) / 72.0,
        5.0,
        "after dedication image width from 60%",
    );
    assert_px_close(
        image.height(),
        image.width() * 120.0 / 180.0,
        5.0,
        "after aspect height",
    );
    assert_px_close(block.left, printable.left, 6.0, "after top-left block left");
    assert_px_close(block.top, printable.top, 6.0, "after top-left block top");
    assert_px_close(
        caption_bounds.left,
        image.left,
        6.0,
        "after caption left alignment",
    );
    // Only one blank page remains; image page replaces the first dedication blank.
    assert_eq!(pages.iter().filter(|page| page.is_empty()).count(), 1);
    assert_eq!((2 + 1) % 2, 1, "image page 3 is right/recto physical page");
    assert_eq!(
        (3 + 1) % 2,
        0,
        "remaining blank page 4 is left/verso physical page"
    );
    assert_eq!((4 + 1) % 2, 1, "chapter 1 page 5 is right/recto");
}

#[test]
fn dedication_before_first_chapter_places_parity_blank_before_image_and_chapter_on_recto() {
    let manifest = "\
version: 1
images:
  images/before.png:
    description: Before chapter one
    height: 2in
    anchor: bottom-right
    page_break: true
    page_container: printable-area
    placement:
      slot: before-chapter
      chapter: 1
      title: Chapter 1
";
    let published = publish_pdf(
        SHORT_BOOK,
        manifest,
        &[("images/before.png", 140, 160, [40, 190, 60])],
    );
    let pages = pdf_pages(&published.pdf);
    assert_eq!(pdf_page_count(&published.pdf), pages.len());
    assert_eq!(pages.len(), 6, "{pages:#?}");
    assert!(pages[0].contains("SYNTHETIC BOOK"));
    assert!(pages[1].contains("For my family"));
    assert_blank_page(
        &published.pdf,
        2,
        &pages[2],
        "baseline blank after dedication",
    );
    assert_eq!(page_index_containing(&pages, "Before chapter one"), 3);
    assert_eq!(page_index_containing(&pages, "CHAPTER 1"), 4);
    assert!(pages[4].contains("Chapter one prose."));
    assert_printed_page_number(&pages[4], 5, "chapter 1 right/recto");
    assert_eq!(page_index_containing(&pages, "CHAPTER 2"), 5);
    assert_printed_page_number(&pages[5], 6, "chapter 2 normal flow");
    let (raster, image, printable) = assert_slot_page_has_only(
        &published.pdf,
        3,
        &pages[3],
        Some("Before chapter one"),
        [40, 190, 60],
        "before chapter 1",
    );
    let caption_bounds = caption_bounds(&raster, &image, &printable).expect("before caption ink");
    let block = union_bounds(&image, &caption_bounds);
    assert!(caption_bounds.top > image.bottom - 1.0);
    let expected_height = 2.0 * 72.0 * f64::from(DPI) / 72.0;
    assert_px_close(
        image.height(),
        expected_height,
        5.0,
        "before height from 2in",
    );
    assert_px_close(
        image.width(),
        image.height() * 140.0 / 160.0,
        5.0,
        "before aspect width",
    );
    assert_px_close(
        block.right,
        printable.right,
        6.0,
        "before bottom-right block right",
    );
    assert_px_close(
        block.bottom,
        printable.bottom,
        6.0,
        "before bottom-right block bottom",
    );
    assert_px_close(
        caption_bounds.right,
        image.right,
        6.0,
        "before caption right alignment",
    );
    assert_eq!((2 + 1) % 2, 1, "blank page 3 is right/recto physical page");
    assert_eq!((3 + 1) % 2, 0, "image page 4 is left/verso physical page");
    assert_eq!(
        (4 + 1) % 2,
        1,
        "chapter 1 page 5 is right/recto physical page"
    );
}

#[test]
fn dedication_both_slots_place_two_suppressed_images_before_first_chapter_without_blank() {
    let manifest = "\
version: 1
images:
  images/after.png:
    description: After dedication
    width: 40%
    page_break: true
    page_container: printable-area
    placement:
      slot: after-dedication
  images/before.png:
    description: Before chapter one
    width: 40%
    page_break: true
    page_container: printable-area
    placement:
      slot: before-chapter
      chapter: 1
      title: Chapter 1
";
    let published = publish_pdf(
        SHORT_BOOK,
        manifest,
        &[
            ("images/after.png", 160, 100, [190, 40, 40]),
            ("images/before.png", 160, 100, [40, 80, 200]),
        ],
    );
    let pages = pdf_pages(&published.pdf);
    assert_eq!(pdf_page_count(&published.pdf), pages.len());
    assert_eq!(pages.len(), 6, "{pages:#?}");
    assert!(pages[0].contains("SYNTHETIC BOOK"));
    assert!(pages[1].contains("For my family"));
    assert_eq!(page_index_containing(&pages, "After dedication"), 2);
    assert_eq!(page_index_containing(&pages, "Before chapter one"), 3);
    assert_blank_page_absent(&pages, "combined slots must introduce no blank page");
    assert_eq!(page_index_containing(&pages, "CHAPTER 1"), 4);
    assert_printed_page_number(&pages[4], 5, "chapter 1 after both slot images");
    assert_eq!(page_index_containing(&pages, "CHAPTER 2"), 5);
    assert_printed_page_number(&pages[5], 6, "chapter 2 normal flow");
    assert_slot_page_has_only(
        &published.pdf,
        2,
        &pages[2],
        Some("After dedication"),
        [190, 40, 40],
        "combined after-dedication",
    );
    assert_slot_page_has_only(
        &published.pdf,
        3,
        &pages[3],
        Some("Before chapter one"),
        [40, 80, 200],
        "combined before-chapter",
    );
    assert_eq!((2 + 1) % 2, 1, "after image page 3 is right/recto");
    assert_eq!((3 + 1) % 2, 0, "before image page 4 is left/verso");
    assert_eq!((4 + 1) % 2, 1, "chapter 1 page 5 is right/recto");
}

fn assert_blank_page_absent(pages: &[String], label: &str) {
    assert!(
        pages.iter().all(|page| !page.is_empty()),
        "{label}: found blank pages:\n{pages:#?}"
    );
}

#[test]
fn dedication_before_second_chapter_uses_natural_verso_and_leaves_other_chapters_unnumbered_forced()
{
    let manuscript = "\
### *For my family*

## Chapter 1

Chapter one short prose.

## Chapter 2

Chapter two short prose.

## Chapter 3

Chapter three short prose.
";
    let manifest = "\
version: 1
images:
  images/before.png:
    description: Before chapter two
    width: 50%
    page_break: true
    page_container: printable-area
    placement:
      slot: before-chapter
      chapter: 2
      title: Chapter 2
";
    let published = publish_pdf(
        manuscript,
        manifest,
        &[("images/before.png", 160, 100, [40, 180, 80])],
    );
    let pages = pdf_pages(&published.pdf);
    assert_eq!(pdf_page_count(&published.pdf), pages.len());
    assert_eq!(pages.len(), 8, "{pages:#?}");
    assert!(pages[0].contains("SYNTHETIC BOOK"));
    assert!(pages[1].contains("For my family"));
    assert_blank_page(&published.pdf, 2, &pages[2], "dedication blank 1");
    assert_blank_page(&published.pdf, 3, &pages[3], "dedication blank 2");
    assert_eq!(page_index_containing(&pages, "CHAPTER 1"), 4);
    assert_printed_page_number(&pages[4], 5, "chapter 1 normal opening");
    assert_eq!(page_index_containing(&pages, "Before chapter two"), 5);
    assert_eq!(page_index_containing(&pages, "CHAPTER 2"), 6);
    assert!(pages[6].contains("Chapter two short prose."));
    assert_printed_page_number(&pages[6], 7, "chapter 2 forced recto");
    assert_eq!(page_index_containing(&pages, "CHAPTER 3"), 7);
    assert!(pages[7].contains("Chapter three short prose."));
    assert_printed_page_number(&pages[7], 8, "chapter 3 non-target normal left/even page");
    assert_slot_page_has_only(
        &published.pdf,
        5,
        &pages[5],
        Some("Before chapter two"),
        [40, 180, 80],
        "before chapter 2",
    );
    assert_eq!((5 + 1) % 2, 0, "image page 6 is left/verso");
    assert_eq!((6 + 1) % 2, 1, "chapter 2 page 7 is right/recto");
    assert_eq!(
        (7 + 1) % 2,
        0,
        "chapter 3 page 8 remains even/left; not forced recto"
    );
    assert!(
        pages[6].contains("CHAPTER 2") && pages[7].contains("CHAPTER 3"),
        "no blank between image and chapter 2 or chapter 2 and non-target chapter 3"
    );
}

fn long_chapter_one(paragraphs: usize) -> String {
    let mut book = String::from("### *For my family*\n\n## Chapter 1\n\n");
    for index in 1..=paragraphs {
        book.push_str(&format!(
            "Paragraph {index} LONG-CH1-BODY carries enough steady prose to fill a synthetic page across several wrapped lines without any unusual formatting or punctuation, and it keeps the chapter flowing for pagination verification.\n\n"
        ));
    }
    book.push_str("## Chapter 2\n\nChapter two prose.\n");
    book
}

#[test]
fn dedication_long_first_chapter_inserts_parity_blank_before_second_chapter_slot() {
    let manuscript = long_chapter_one(40);
    let manifest = "\
version: 1
images:
  images/before.png:
    description: Before chapter two
    width: 50%
    anchor: top-left
    page_break: true
    page_container: printable-area
    placement:
      slot: before-chapter
      chapter: 2
      title: Chapter 2
";
    let published = publish_pdf(
        &manuscript,
        manifest,
        &[("images/before.png", 160, 100, [40, 80, 200])],
    );
    let pages = pdf_pages(&published.pdf);
    assert_eq!(pdf_page_count(&published.pdf), pages.len());
    assert_eq!(pages.len(), 13, "{pages:#?}");
    assert!(pages[0].contains("SYNTHETIC BOOK"));
    assert!(pages[1].contains("For my family"));
    assert_blank_page(&published.pdf, 2, &pages[2], "dedication blank 1");
    assert_blank_page(&published.pdf, 3, &pages[3], "dedication blank 2");
    assert_eq!(page_index_containing(&pages, "CHAPTER 1"), 4);
    let first_body_page = pages
        .iter()
        .position(|page| page.contains("Paragraph 1 LONG-CH1-BODY"))
        .unwrap();
    let last_body_page = pages
        .iter()
        .rposition(|page| page.contains("LONG-CH1-BODY"))
        .unwrap();
    assert_eq!(first_body_page, 4, "chapter 1 starts page 5");
    assert_eq!(last_body_page, 9, "chapter 1 ends on page 10 (even/left)");
    assert_printed_page_number(&pages[4], 5, "chapter 1 first page");
    assert_printed_page_number(&pages[9], 10, "chapter 1 last page");
    assert_blank_page(
        &published.pdf,
        10,
        &pages[10],
        "clean parity blank before image on mismatch",
    );
    assert_eq!(page_index_containing(&pages, "Before chapter two"), 11);
    assert_eq!(page_index_containing(&pages, "CHAPTER 2"), 12);
    assert!(pages[12].contains("Chapter two prose."));
    assert_printed_page_number(
        &pages[12],
        13,
        "chapter 2 right/recto after parity blank+image",
    );
    assert_slot_page_has_only(
        &published.pdf,
        11,
        &pages[11],
        Some("Before chapter two"),
        [40, 80, 200],
        "parity-mismatch before chapter 2",
    );
    // Last chapter body page 10 is left/even -> next natural page 11 is right/recto:
    // blank p11 -> left/verso image p12 -> right/recto chapter 2 p13.
    assert_eq!((9 + 1) % 2, 0, "chapter 1 ends on page 10 even/left");
    assert_eq!((10 + 1) % 2, 1, "blank p11 is odd/right/recto");
    assert_eq!((11 + 1) % 2, 0, "image p12 is even/left/verso");
    assert_eq!((12 + 1) % 2, 1, "chapter 2 p13 is odd/right/recto");
}
