//! Independent real-Pandoc/LaTeX/EPUB acceptance for content-image
//! `.page-break` publication layout.
//!
//! Drives `PandocConverter` with the configured PDF profile and real images:
//! PDF page placement and isolation for standalone/inline directives, caption
//! retention and horizontal/vertical centering of the image-plus-caption block,
//! explicit width/height and percentage dimensions, default fit scaling
//! uniformly to the printable page area in both directions, and EPUB remaining
//! a normal reflowable layout with no page-break styling or structural change.

#![cfg(unix)]

use image::{Rgb, RgbImage};
use iriebook::resource_access::config::PdfConfig;
use iriebook::resource_access::pandoc::PandocConverter;
use iriebook::resource_access::traits::PandocAccess;
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

const DPI: u32 = 144;
const PAGE_WIDTH_PT: f64 = 5.5 * 72.0;
const PAGE_HEIGHT_PT: f64 = 8.5 * 72.0;
const INNER_MARGIN_CM: f64 = 2.2;
const OUTER_MARGIN_CM: f64 = 1.8;
const TOP_MARGIN_CM: f64 = 1.8;
const BOTTOM_MARGIN_CM: f64 = 1.8;

fn cm_to_pt(cm: f64) -> f64 {
    cm * 72.0 / 2.54
}

fn text_width_pt() -> f64 {
    PAGE_WIDTH_PT - cm_to_pt(INNER_MARGIN_CM + OUTER_MARGIN_CM)
}

fn text_height_pt() -> f64 {
    PAGE_HEIGHT_PT - cm_to_pt(TOP_MARGIN_CM + BOTTOM_MARGIN_CM)
}

fn write_image(path: &Path, width: u32, height: u32, color: [u8; 3]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    RgbImage::from_pixel(width, height, Rgb(color))
        .save(path)
        .unwrap();
}

fn write_book(root: &Path, markdown: &str) -> PathBuf {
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
    let book = write_book(root, markdown);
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
    let book = write_book(root, markdown);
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

fn pdf_media_size(pdf: &Path) -> (f64, f64) {
    let output = Command::new("pdfinfo")
        .arg("-box")
        .arg(pdf)
        .output()
        .expect("pdfinfo must run");
    assert!(
        output.status.success(),
        "pdfinfo failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let media: Vec<f64> = text
        .lines()
        .find(|line| line.starts_with("MediaBox:"))
        .expect("MediaBox line")
        .split_whitespace()
        .filter_map(|token| token.parse().ok())
        .collect();
    assert_eq!(media.len(), 4, "MediaBox: {media:?}");
    (media[2] - media[0], media[3] - media[1])
}

fn pdf_pages_text(pdf: &Path) -> Vec<String> {
    let output = Command::new("pdftotext")
        .args(["-enc", "UTF-8"])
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
    pages
        .iter()
        .position(|page| page.contains(needle))
        .unwrap_or_else(|| panic!("no PDF page contains {needle:?}: {pages:#?}"))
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

#[derive(Debug)]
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

/// Text-area horizontal centre in page pixels. `twoside` geometry alternates
/// inner (2.2cm) and outer (1.8cm) margins, shifting the text-block centre by
/// 0.2cm from the physical page centre (right on odd pages, left on even).
fn expected_text_center_x(raster_width: f64, page_index_zero_based: usize) -> f64 {
    let page_number = page_index_zero_based + 1;
    let offset_pt = if page_number % 2 == 1 {
        cm_to_pt((INNER_MARGIN_CM - OUTER_MARGIN_CM) / 2.0)
    } else {
        -cm_to_pt((INNER_MARGIN_CM - OUTER_MARGIN_CM) / 2.0)
    };
    raster_width / 2.0 + offset_pt * (raster_width / PAGE_WIDTH_PT)
}

fn assert_centered_horizontally(
    bounds: &Bounds,
    raster: &RgbImage,
    page_index_zero_based: usize,
    label: &str,
) {
    let expected = expected_text_center_x(f64::from(raster.width()), page_index_zero_based);
    assert!(
        (bounds.center_x() - expected).abs() <= 2.5,
        "{label}: horizontal centre {:.2}px differs from printable text-area centre {:.2}px on page {}",
        bounds.center_x(),
        expected,
        page_index_zero_based + 1
    );
}

fn assert_image_within_printable_area(bounds: &Bounds, page_index_zero_based: usize, label: &str) {
    let page_number = page_index_zero_based + 1;
    let (left_margin_cm, right_margin_cm) = if page_number % 2 == 1 {
        (INNER_MARGIN_CM, OUTER_MARGIN_CM)
    } else {
        (OUTER_MARGIN_CM, INNER_MARGIN_CM)
    };
    let left_pt = px_to_pt(bounds.left);
    let right_pt = px_to_pt(bounds.right);
    let top_pt = px_to_pt(bounds.top);
    let bottom_pt = px_to_pt(bounds.bottom);
    assert!(
        left_pt >= cm_to_pt(left_margin_cm) - 1.5,
        "{label}: left {left_pt:.2}pt crosses printable left margin {}pt on page {page_number}",
        cm_to_pt(left_margin_cm)
    );
    assert!(
        right_pt <= PAGE_WIDTH_PT - cm_to_pt(right_margin_cm) + 1.5,
        "{label}: right {right_pt:.2}pt crosses printable right margin {}pt on page {page_number}",
        PAGE_WIDTH_PT - cm_to_pt(right_margin_cm)
    );
    assert!(
        top_pt >= cm_to_pt(TOP_MARGIN_CM) - 1.5,
        "{label}: top {top_pt:.2}pt crosses top printable margin {}pt",
        cm_to_pt(TOP_MARGIN_CM)
    );
    assert!(
        bottom_pt <= PAGE_HEIGHT_PT - cm_to_pt(BOTTOM_MARGIN_CM) + 1.5,
        "{label}: bottom {bottom_pt:.2}pt crosses bottom printable margin {}pt",
        PAGE_HEIGHT_PT - cm_to_pt(BOTTOM_MARGIN_CM)
    );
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

#[test]
fn page_break_pdf_isolates_centers_keeps_caption_and_splits_inline_text() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let map_color = [220, 30, 30];
    let inline_color = [30, 60, 220];
    write_image(&root.join("images/map.png"), 400, 200, map_color);
    write_image(&root.join("images/inline.png"), 400, 200, inline_color);
    let markdown = "\
EXPLICIT-INTRO paragraph before the standalone image.

![The old city](images/map.png){width=60% .page-break .printable-area}

AFTER-OLD-CITY paragraph follows the standalone image.

Inline before INLINE-BEFORE ![Inline map](images/inline.png){width=50% .page-break .printable-area} inline after INLINE-AFTER.

CLOSING-MARKER paragraph.
";
    let pdf = convert_to_pdf(root, markdown);
    let media = pdf_media_size(&pdf);
    assert_eq!(media.0.round(), PAGE_WIDTH_PT.round(), "PDF page width");
    assert_eq!(media.1.round(), PAGE_HEIGHT_PT.round(), "PDF page height");

    let pages = pdf_pages_text(&pdf);
    let intro = page_index_containing(&pages, "EXPLICIT-INTRO");
    let city = page_index_containing(&pages, "The old city");
    let after_city = page_index_containing(&pages, "AFTER-OLD-CITY");
    let inline_before = page_index_containing(&pages, "INLINE-BEFORE");
    let inline_after = page_index_containing(&pages, "INLINE-AFTER");
    let closing = page_index_containing(&pages, "CLOSING-MARKER");

    assert_eq!(
        city,
        intro + 1,
        "standalone page-break image must start on the page right after the preceding text: {pages:#?}"
    );
    assert!(
        !pages[intro].contains("The old city") && !pages[intro].contains("AFTER-OLD-CITY"),
        "preceding page must end before the standalone figure: {:?}",
        pages[intro]
    );
    assert_eq!(
        after_city,
        city + 1,
        "content after a standalone page-break figure must resume on the next page: {pages:#?}"
    );
    assert!(
        pages[city].contains("The old city") && pages[city].contains("Figure"),
        "standalone description must render as a visible caption on the image page: {:?}",
        pages[city]
    );
    assert!(
        !pages[city].contains("EXPLICIT-INTRO")
            && !pages[city].contains("AFTER-OLD-CITY")
            && !pages[city].contains("INLINE-BEFORE")
            && !pages[city].contains("INLINE-AFTER"),
        "the standalone figure must be alone with its caption on its page: {:?}",
        pages[city]
    );
    assert!(
        pages[after_city].contains("AFTER-OLD-CITY") && !pages[after_city].contains("The old city"),
        "following page must resume after the image without the caption: {:?}",
        pages[after_city]
    );

    let city_page = rasterize_page(root, &pdf, city + 1);
    let city_image = color_bounds(&city_page, map_color).expect("plan-page map pixels");
    let city_block = non_white_bounds(&city_page);
    assert!(
        city_block.bottom > city_image.bottom + 5.0,
        "caption ink must sit below the image on the same page (image bottom {:.1}, block bottom {:.1})",
        city_image.bottom,
        city_block.bottom
    );
    assert_centered_horizontally(&city_image, &city_page, city, "described image");
    assert_centered_horizontally(&city_block, &city_page, city, "image+caption block");
    let vertical_tolerance = f64::from(city_page.height()) * 0.02;
    assert!(
        (city_block.center_y() - f64::from(city_page.height()) / 2.0).abs() <= vertical_tolerance,
        "image+caption block must be vertically centered: block centre {:.1}px vs page centre {:.1}px",
        city_block.center_y(),
        f64::from(city_page.height()) / 2.0
    );
    assert_image_within_printable_area(&city_image, city, "described image");
    let city_width_pt = px_to_pt(city_image.width());
    let expected_width = text_width_pt() * 0.6;
    assert_close(
        city_width_pt,
        expected_width,
        1.5,
        "described image explicit 60% width",
    );

    assert_eq!(
        inline_before, after_city,
        "inline preceding text may continue on the preceding page: {pages:#?}"
    );
    assert!(
        !pages[inline_before].contains("INLINE-AFTER")
            && !pages[inline_before].contains("CLOSING-MARKER"),
        "preceding inline text must end before the image page: {:?}",
        pages[inline_before]
    );
    let inline_image_page = inline_before + 1;
    assert_eq!(
        inline_after,
        inline_image_page + 1,
        "text after an inline page-break image must resume on the next page: {pages:#?}"
    );
    assert!(
        pages[inline_image_page].is_empty(),
        "inline page-break image must be alone on its page without surrounding text: {:?}",
        pages[inline_image_page]
    );
    assert!(
        !pages[inline_after].contains("INLINE-BEFORE")
            && pages[inline_after].contains("INLINE-AFTER"),
        "inline after-text must resume on a fresh page: {:?}",
        pages[inline_after]
    );
    assert!(
        closing >= inline_after,
        "trailing content remains after the inline page break: {pages:#?}"
    );

    let inline_raster = rasterize_page(root, &pdf, inline_image_page + 1);
    let inline_bounds =
        color_bounds(&inline_raster, inline_color).expect("inline page image pixels");
    assert!(
        color_bounds(&inline_raster, map_color).is_none(),
        "inline page must contain only its own image"
    );
    assert_centered_horizontally(
        &inline_bounds,
        &inline_raster,
        inline_image_page,
        "inline image",
    );
    let inline_vertical_tolerance = f64::from(inline_raster.height()) * 0.02;
    assert!(
        (inline_bounds.center_y() - f64::from(inline_raster.height()) / 2.0).abs()
            <= inline_vertical_tolerance,
        "inline image must be vertically centered: centre {:.1}px vs page centre {:.1}px",
        inline_bounds.center_y(),
        f64::from(inline_raster.height()) / 2.0
    );
    assert_image_within_printable_area(&inline_bounds, inline_image_page, "inline image");

    let before_raster = rasterize_page(root, &pdf, inline_before + 1);
    assert!(
        color_bounds(&before_raster, inline_color).is_none(),
        "inline image must not remain on the preceding text page"
    );
    let after_raster = rasterize_page(root, &pdf, inline_after + 1);
    assert!(
        color_bounds(&after_raster, inline_color).is_none(),
        "inline image must not repeat on the following text page"
    );

    assert!(
        pages
            .iter()
            .enumerate()
            .all(|(index, page)| { index == inline_image_page || !page.is_empty() }),
        "no unexpected blank page may be inserted: {pages:#?}"
    );
    assert_eq!(
        pages.len(),
        closing + 1,
        "no trailing blank page may be inserted after the closing paragraph: {pages:#?}"
    );
}

#[test]
fn page_break_pdf_respects_dimensions_and_bounded_default_fit() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let colors = [
        ("Width 60 percent", [30, 170, 60]),
        ("Height 2 inch", [230, 120, 20]),
        ("Both dimensions", [140, 50, 200]),
        ("Height 50 percent", [20, 170, 190]),
        ("Large fit", [210, 30, 150]),
        ("Wide fit", [120, 20, 90]),
        ("Small natural", [150, 110, 20]),
    ];
    write_image(&root.join("images/width60.png"), 400, 200, colors[0].1);
    write_image(&root.join("images/height2in.png"), 200, 400, colors[1].1);
    write_image(&root.join("images/both.png"), 300, 300, colors[2].1);
    write_image(&root.join("images/heightpct.png"), 200, 400, colors[3].1);
    write_image(&root.join("images/largefit.png"), 1200, 2400, colors[4].1);
    write_image(&root.join("images/widefit.png"), 2400, 1200, colors[5].1);
    write_image(&root.join("images/small.png"), 100, 50, colors[6].1);
    let markdown = "\
![Width 60 percent](images/width60.png){width=60% .page-break .printable-area}

![Height 2 inch](images/height2in.png){height=2in .page-break .printable-area}

![Both dimensions](images/both.png){width=1in height=0.5in .page-break .printable-area}

![Height 50 percent](images/heightpct.png){height=50% .page-break .printable-area}

![Large fit](images/largefit.png){.page-break .printable-area}

![Wide fit](images/widefit.png){.page-break .printable-area}

![Small natural](images/small.png){.page-break .printable-area}
";
    let pdf = convert_to_pdf(root, markdown);
    let pages = pdf_pages_text(&pdf);
    assert_eq!(
        pages.len(),
        colors.len() + 1,
        "expected a title page plus one isolated page per page-break image: {pages:#?}"
    );

    let mut measured = Vec::new();
    for (index, (caption, color)) in colors.iter().enumerate() {
        let expected_page_index = index + 1;
        let page_index = page_index_containing(&pages, caption);
        assert_eq!(
            page_index, expected_page_index,
            "figure {caption:?} must occupy its own consecutive page without blanks: {pages:#?}"
        );
        for (other_caption, _) in &colors {
            if other_caption != caption {
                assert!(
                    !pages[page_index].contains(other_caption),
                    "page for {caption:?} must not contain {other_caption:?}: {:?}",
                    pages[page_index]
                );
            }
        }
        assert!(
            pages[page_index].contains("Figure"),
            "each described figure must keep its caption on its page: {:?}",
            pages[page_index]
        );

        let raster = rasterize_page(root, &pdf, page_index + 1);
        let bounds = color_bounds(&raster, *color).unwrap_or_else(|| {
            panic!(
                "missing rendered pixels for {caption:?} on page {}",
                page_index + 1
            )
        });
        assert_centered_horizontally(&bounds, &raster, page_index, caption);
        assert_image_within_printable_area(&bounds, page_index, caption);
        for (other_caption, other_color) in &colors {
            if other_caption != caption {
                assert!(
                    color_bounds(&raster, *other_color).is_none(),
                    "page for {caption:?} unexpectedly contains {other_caption:?}"
                );
            }
        }
        measured.push((
            *caption,
            px_to_pt(bounds.width()),
            px_to_pt(bounds.height()),
        ));
    }

    let by_caption = |caption: &str| {
        measured
            .iter()
            .find(|(name, _, _)| *name == caption)
            .map(|(_, width, height)| (*width, *height))
            .unwrap_or_else(|| panic!("missing measurements for {caption:?}"))
    };
    let text_width = text_width_pt();
    let text_height = text_height_pt();

    let (width, height) = by_caption("Width 60 percent");
    let expected_width = text_width * 0.6;
    assert_close(
        width,
        expected_width,
        1.5,
        "width=60% resolves against text width",
    );
    assert_close(
        height,
        expected_width / 2.0,
        1.5,
        "single width preserves 2:1 aspect ratio",
    );

    let (width, height) = by_caption("Height 2 inch");
    assert_close(height, 144.0, 1.5, "height=2in is respected");
    assert_close(
        width,
        72.0,
        1.5,
        "height-only preserves 1:2 source aspect ratio",
    );

    let (width, height) = by_caption("Both dimensions");
    assert_close(width, 72.0, 1.5, "explicit width=1in is respected");
    assert_close(height, 36.0, 1.5, "explicit height=0.5in is respected");
    assert!(
        (width / height - 2.0).abs() <= 0.05,
        "when both dimensions are given, both are used as given (square source renders 2:1 box): {width:.2}x{height:.2}"
    );

    let (width, height) = by_caption("Height 50 percent");
    let expected_height = text_height * 0.5;
    assert_close(
        height,
        expected_height,
        1.5,
        "height=50% resolves against printable text height",
    );
    assert_close(
        width,
        expected_height / 2.0,
        1.5,
        "height percentage preserves 1:2 aspect ratio",
    );

    let (width, height) = by_caption("Large fit");
    assert!(
        width <= text_width + 1.5,
        "large default-fit image width {width:.2}pt exceeds printable text width {text_width:.2}pt"
    );
    assert!(
        height <= text_height + 1.5,
        "large default-fit image height {height:.2}pt exceeds printable text height {text_height:.2}pt"
    );
    assert!(
        height >= text_height * 0.95,
        "tall default-fit image should scale down uniformly to the page height bound: {height:.2}pt vs {text_height:.2}pt"
    );
    assert!(
        (width / height - 0.5).abs() <= 0.03,
        "tall default-fit image preserves 1:2 aspect ratio: {width:.2}x{height:.2}"
    );

    let (width, height) = by_caption("Wide fit");
    assert!(
        width <= text_width + 1.5,
        "wide default-fit image width {width:.2}pt exceeds printable text width {text_width:.2}pt"
    );
    assert!(
        height <= text_height + 1.5,
        "wide default-fit image height {height:.2}pt exceeds printable text height {text_height:.2}pt"
    );
    assert!(
        width >= text_width * 0.95,
        "wide default-fit image should scale down uniformly to the page width bound: {width:.2}pt vs {text_width:.2}pt"
    );
    assert!(
        (width / height - 2.0).abs() <= 0.03,
        "wide default-fit image preserves 2:1 aspect ratio: {width:.2}x{height:.2}"
    );

    let (width, height) = by_caption("Small natural");
    assert!(
        width <= text_width + 1.5,
        "small default-fit image width {width:.2}pt exceeds printable text width {text_width:.2}pt"
    );
    assert!(
        width >= text_width * 0.95,
        "small default-fit image should scale up uniformly to the page width bound: {width:.2}pt vs {text_width:.2}pt"
    );
    assert_close(
        height,
        width / 2.0,
        1.5,
        "small default-fit image preserves its 2:1 aspect ratio when enlarged",
    );
}

#[test]
fn epub_ignores_page_break_and_anchor_and_keeps_normal_reflowable_image_layout() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let map_color = [220, 30, 30];
    let inline_color = [30, 60, 220];
    write_image(&root.join("images/map.png"), 400, 200, map_color);
    write_image(&root.join("images/inline.png"), 400, 200, inline_color);
    let without_page_break = "\
# Synthetic Book

Before intro.

![The old city](images/map.png){width=60%}

Inline before INLINE-BEFORE ![Inline map](images/inline.png){width=50%} inline after INLINE-AFTER.

After text.
";
    let with_page_break = "\
# Synthetic Book

Before intro.

![The old city](images/map.png){width=60% anchor=top-left .page-break .printable-area}

Inline before INLINE-BEFORE ![Inline map](images/inline.png){width=50% anchor=bottom-right .page-break .printable-area} inline after INLINE-AFTER.

After text.
";
    let epub_without = convert_to_epub(root, without_page_break);
    let entries_without = epub_entries(&epub_without);
    let epub_with = convert_to_epub(root, with_page_break);
    let entries_with = epub_entries(&epub_with);

    let xhtml_names = |entries: &BTreeMap<String, Vec<u8>>| -> Vec<String> {
        entries
            .keys()
            .filter(|name| name.ends_with(".xhtml") || name.ends_with(".html"))
            .cloned()
            .collect()
    };
    let with_names = xhtml_names(&entries_with);
    let without_names = xhtml_names(&entries_without);
    assert_eq!(
        with_names, without_names,
        "page-break must not add or remove EPUB content documents"
    );
    assert!(!with_names.is_empty());

    let css_names = |entries: &BTreeMap<String, Vec<u8>>| -> Vec<String> {
        entries
            .keys()
            .filter(|name| name.ends_with(".css"))
            .cloned()
            .collect()
    };
    let with_css = css_names(&entries_with);
    let without_css = css_names(&entries_without);
    assert_eq!(
        with_css, without_css,
        "page-break must not add or remove EPUB stylesheets"
    );
    assert!(!with_css.is_empty());
    for name in &with_css {
        assert_eq!(
            entries_with.get(name),
            entries_without.get(name),
            "EPUB stylesheet {name} must be unchanged by .page-break"
        );
        let css = String::from_utf8(entries_with[name].clone()).unwrap();
        assert!(
            !css.contains(".page-break")
                && !css.contains(".printable-area")
                && !css.contains("data-anchor"),
            "EPUB CSS must not target .page-break, .printable-area, or the inert anchor attribute: {css}"
        );
    }

    let mut content_name: Option<String> = None;
    for name in &with_names {
        let with_content = String::from_utf8(entries_with[name].clone()).unwrap();
        let without_content = String::from_utf8(entries_without[name].clone()).unwrap();
        let normalized = with_content
            .replace(" class=\"page-break printable-area\"", "")
            .replace(" data-anchor=\"top-left\"", "")
            .replace(" data-anchor=\"bottom-right\"", "");
        assert_eq!(
            normalized, without_content,
            "EPUB content {name} may differ only by inert class/anchor tokens, with no page-break structure or styling"
        );
        if with_content.contains("Before intro.") {
            content_name = Some(name.clone());
        }
    }
    let content_name = content_name.expect("EPUB body document containing the synthetic book");
    let content = String::from_utf8(entries_with[&content_name].clone()).unwrap();

    assert!(
        content.contains("<p>Before intro.</p>"),
        "normal paragraph before the figure stays in the same document: {content}"
    );
    assert!(
        content.contains("<p>After text.</p>"),
        "normal paragraph after the figure stays in the same document: {content}"
    );
    assert!(
        content.contains("<figure>") && content.contains("<figcaption"),
        "described image keeps its normal figure/caption structure: {content}"
    );
    assert!(
        content.contains("class=\"page-break printable-area\"")
            && content.contains("data-anchor=\"top-left\"")
            && content.contains("style=\"width:60.0%\"")
            && content.contains("alt=\"The old city\""),
        "image keeps its normal style/alt attributes with inert anchor metadata: {content}"
    );
    assert!(
        !content.contains("clearpage")
            && !content.contains("page-break-before")
            && !content.contains("page-break-after")
            && !content.contains("break-before")
            && !content.contains("break-after"),
        "EPUB content must not carry PDF page-break commands or break styles: {content}"
    );

    let inline_paragraph = content
        .split("<p>")
        .skip(1)
        .filter_map(|segment| segment.split("</p>").next())
        .find(|segment| segment.contains("INLINE-BEFORE"))
        .expect("EPUB inline directive paragraph");
    assert!(
        inline_paragraph.contains("INLINE-AFTER") && inline_paragraph.contains("<img"),
        "inline .page-break image remains inline in the same reflowable paragraph: {inline_paragraph}"
    );
    assert!(
        inline_paragraph.contains("style=\"width:50.0%\"")
            && inline_paragraph.contains("alt=\"Inline map\""),
        "inline image keeps its normal attributes: {inline_paragraph}"
    );
}

fn dark_bounds(image: &RgbImage) -> Option<Bounds> {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut count = 0usize;
    for y in 0..image.height() {
        for x in 0..image.width() {
            let [r, g, b] = image.get_pixel(x, y).0;
            if r < 160 && g < 160 && b < 160 {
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

#[test]
fn page_break_pdf_anchor_grid_positions_block_and_aligns_caption() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let map_color = [220, 30, 30];
    let inline_color = [30, 60, 220];
    let nobreak_color = [30, 170, 60];
    write_image(&root.join("images/map.png"), 400, 200, map_color);
    write_image(&root.join("images/inline.png"), 400, 200, inline_color);
    write_image(&root.join("images/small.png"), 100, 50, nobreak_color);

    let anchors = [
        ("Anchor top-left", "top-left", "left", "top"),
        ("Anchor top-center", "top-center", "center", "top"),
        ("Anchor top-right", "top-right", "right", "top"),
        ("Anchor middle-left", "middle-left", "left", "middle"),
        ("Anchor center", "center", "center", "middle"),
        ("Anchor middle-right", "middle-right", "right", "middle"),
        ("Anchor bottom-left", "bottom-left", "left", "bottom"),
        ("Anchor bottom-center", "bottom-center", "center", "bottom"),
        ("Anchor bottom-right", "bottom-right", "right", "bottom"),
    ];
    let mut markdown = String::new();
    for (caption, token, _, _) in anchors {
        markdown.push_str(&format!(
            "![{caption}](images/map.png){{width=70% anchor={token} .page-break .printable-area}}\n\n"
        ));
    }
    markdown.push_str(
        "![Unknown anchor](images/map.png){width=70% anchor=diagonal .page-break .printable-area}\n\n",
    );
    markdown.push_str(
        "Inline before INLINE-BEFORE ![Inline anchored](images/inline.png){width=50% anchor=bottom-right .page-break .printable-area} inline after INLINE-AFTER.\n\n",
    );
    markdown.push_str(
        "No-break before NOBREAK-BEFORE ![No break](images/small.png){anchor=top-left} NOBREAK-AFTER.\n",
    );

    let pdf = convert_to_pdf(root, &markdown);
    let pages = pdf_pages_text(&pdf);
    let tol = 5.0;

    let mut anchor_bounds = Vec::new();
    let mut last_page = 0usize;
    for (index, (caption, token, horizontal, vertical)) in anchors.iter().enumerate() {
        let page_index = page_index_containing(&pages, caption);
        if index == 0 {
            assert_eq!(
                page_index, 1,
                "first anchored figure follows the title page: {pages:#?}"
            );
        } else {
            assert_eq!(
                page_index,
                last_page + 1,
                "anchored figure {token:?} must have its own consecutive page without blanks: {pages:#?}"
            );
        }
        for (other_caption, _, _, _) in anchors {
            if other_caption != *caption {
                assert!(
                    !pages[page_index].contains(other_caption),
                    "page for {token:?} must contain only its own caption: {:?}",
                    pages[page_index]
                );
            }
        }
        assert!(!pages[page_index].contains("Unknown anchor"));
        assert!(!pages[page_index].contains("INLINE-BEFORE"));
        assert!(!pages[page_index].contains("NOBREAK-BEFORE"));

        let raster = rasterize_page(root, &pdf, page_index + 1);
        let image = color_bounds(&raster, map_color).unwrap_or_else(|| {
            panic!(
                "missing image pixels for anchor {token:?} on page {}",
                page_index + 1
            )
        });
        let caption_bounds = dark_bounds(&raster).unwrap_or_else(|| {
            panic!(
                "missing caption ink for anchor {token:?} on page {}",
                page_index + 1
            )
        });
        assert!(
            caption_bounds.top > image.bottom,
            "{token:?}: caption must render below the image (image bottom {:.1}, caption top {:.1})",
            image.bottom,
            caption_bounds.top
        );
        let block = union_bounds(&image, &caption_bounds);
        let printable = printable_text_bounds(&raster, page_index);
        assert!(
            block.left >= printable.left - tol
                && block.right <= printable.right + tol
                && block.top >= printable.top - tol
                && block.bottom <= printable.bottom + tol,
            "{token:?}: block {block:?} must stay inside printable text area {printable:?}"
        );
        match *horizontal {
            "left" => assert_px_close(
                block.left,
                printable.left,
                tol,
                &format!("{token} block left"),
            ),
            "center" => assert_px_close(
                block.center_x(),
                (printable.left + printable.right) / 2.0,
                tol,
                &format!("{token} block horizontal center"),
            ),
            "right" => assert_px_close(
                block.right,
                printable.right,
                tol,
                &format!("{token} block right"),
            ),
            other => panic!("unexpected horizontal {other}"),
        }
        match *vertical {
            "top" => assert_px_close(block.top, printable.top, tol, &format!("{token} block top")),
            "middle" => assert_px_close(
                block.center_y(),
                (printable.top + printable.bottom) / 2.0,
                tol,
                &format!("{token} block vertical center"),
            ),
            "bottom" => assert_px_close(
                block.bottom,
                printable.bottom,
                tol,
                &format!("{token} block bottom"),
            ),
            other => panic!("unexpected vertical {other}"),
        }
        assert!(
            caption_bounds.width() < image.width() - 5.0,
            "{token:?}: caption must be narrower than image to verify its alignment: caption {:.1}px image {:.1}px",
            caption_bounds.width(),
            image.width()
        );
        match *horizontal {
            "left" => {
                assert_px_close(
                    caption_bounds.left,
                    image.left,
                    tol,
                    &format!("{token} left-aligned caption"),
                );
                assert!(caption_bounds.right <= image.right + tol);
            }
            "center" => {
                assert_px_close(
                    caption_bounds.center_x(),
                    image.center_x(),
                    tol,
                    &format!("{token} centered caption"),
                );
                assert!(caption_bounds.left > image.left + 5.0);
                assert!(caption_bounds.right < image.right - 5.0);
            }
            "right" => {
                assert_px_close(
                    caption_bounds.right,
                    image.right,
                    tol,
                    &format!("{token} right-aligned caption"),
                );
                assert!(caption_bounds.left >= image.left - tol);
            }
            other => panic!("unexpected horizontal {other}"),
        }
        anchor_bounds.push((token.to_string(), block));
        last_page = page_index;
    }

    let unknown_page = page_index_containing(&pages, "Unknown anchor");
    assert_eq!(
        unknown_page,
        last_page + 1,
        "unknown-anchor figure must occupy the next isolated page: {pages:#?}"
    );
    let unknown_raster = rasterize_page(root, &pdf, unknown_page + 1);
    let unknown_image = color_bounds(&unknown_raster, map_color).expect("unknown anchor image");
    let unknown_caption = dark_bounds(&unknown_raster).expect("unknown anchor caption");
    let unknown_block = union_bounds(&unknown_image, &unknown_caption);
    let center_block = anchor_bounds
        .iter()
        .find(|(token, _)| token == "center")
        .map(|(_, bounds)| bounds)
        .expect("center anchor measurements");
    let unknown_printable = printable_text_bounds(&unknown_raster, unknown_page);
    assert_px_close(
        unknown_block.width(),
        center_block.width(),
        tol,
        "unknown anchor keeps the centered block dimensions",
    );
    assert_px_close(
        unknown_block.center_x(),
        (unknown_printable.left + unknown_printable.right) / 2.0,
        tol,
        "unknown anchor falls back to horizontally centered block",
    );
    assert_px_close(
        unknown_block.center_y(),
        (unknown_printable.top + unknown_printable.bottom) / 2.0,
        tol,
        "unknown anchor falls back to vertically centered block",
    );
    assert!(
        unknown_caption.top > unknown_image.bottom,
        "unknown anchor caption stays below the image"
    );
    assert_px_close(
        unknown_caption.center_x(),
        unknown_image.center_x(),
        tol,
        "unknown anchor caption is centered",
    );

    let inline_before = page_index_containing(&pages, "INLINE-BEFORE");
    assert_eq!(
        inline_before,
        unknown_page + 1,
        "inline preceding text starts after the last standalone figure: {pages:#?}"
    );
    assert!(
        !pages[inline_before].contains("INLINE-AFTER")
            && !pages[inline_before].contains("NOBREAK-BEFORE"),
        "inline preceding text ends before the anchored image page: {:?}",
        pages[inline_before]
    );
    let inline_page = inline_before + 1;
    let inline_after = page_index_containing(&pages, "INLINE-AFTER");
    assert_eq!(
        inline_after,
        inline_page + 1,
        "inline text after the anchored image resumes on the next page: {pages:#?}"
    );
    assert!(
        pages[inline_page].is_empty(),
        "inline anchored image must be alone without text: {:?}",
        pages[inline_page]
    );
    let inline_raster = rasterize_page(root, &pdf, inline_page + 1);
    let inline_bounds = color_bounds(&inline_raster, inline_color).expect("inline image bounds");
    let inline_printable = printable_text_bounds(&inline_raster, inline_page);
    assert!(
        dark_bounds(&inline_raster).is_none(),
        "inline image page has no caption or other text"
    );
    assert_px_close(
        inline_bounds.right,
        inline_printable.right,
        tol,
        "inline bottom-right anchor right edge",
    );
    assert_px_close(
        inline_bounds.bottom,
        inline_printable.bottom,
        tol,
        "inline bottom-right anchor bottom edge",
    );
    assert!(inline_bounds.left >= inline_printable.left - tol);
    assert!(inline_bounds.top >= inline_printable.top - tol);
    for page in [inline_before, inline_after] {
        let raster = rasterize_page(root, &pdf, page + 1);
        assert!(
            color_bounds(&raster, inline_color).is_none(),
            "inline image must not appear on page {}",
            page + 1
        );
    }

    let nobreak_page = page_index_containing(&pages, "NOBREAK-BEFORE");
    assert_eq!(
        nobreak_page, inline_after,
        "anchor without .page-break stays in normal flow on the text page: {pages:#?}"
    );
    assert!(
        pages[nobreak_page].contains("NOBREAK-AFTER")
            && pages[nobreak_page].contains("INLINE-AFTER"),
        "no-break anchor text remains together without isolation: {:?}",
        pages[nobreak_page]
    );
    assert_eq!(
        pages.len(),
        nobreak_page + 1,
        "no-break anchor must not add a trailing isolated page: {pages:#?}"
    );
    let nobreak_raster = rasterize_page(root, &pdf, nobreak_page + 1);
    assert!(
        color_bounds(&nobreak_raster, nobreak_color).is_some(),
        "anchor without .page-break still renders its normal inline image"
    );
    assert!(
        pages
            .iter()
            .enumerate()
            .all(|(index, page)| index == inline_page || !page.is_empty()),
        "no unexpected blank page may be inserted: {pages:#?}"
    );
}
