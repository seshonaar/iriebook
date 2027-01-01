//! Independent real-publication acceptance for manifest-owned automatic
//! content-image page placement (Slice 6A).
//!
//! Drives `EbookPublicationManager` with real candidate folders, real
//! `content-images.yaml` manifests, real images, Pandoc/XeLaTeX PDF and EPUB
//! output. Covers manifest-only inclusion with no manuscript directive,
//! semantic slot reading order, real EPUB unlisted sections, and baseline
//! isolated PDF image pages without asserting Slice 6B page parity/blank-page
//! behavior.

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
const BOTTOM_MARGIN_CM: f64 = 1.8;

const BOOK: &str = "\
### *For my family*

## Prologue

Prologue prose.

## Chapter 1

Chapter one prose.

## Chapter 2

Chapter two prose.
";

const MANIFEST: &str = "\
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
  images/prologue.png:
    description: Before prologue
    height: 2in
    anchor: bottom-right
    page_break: true
    page_container: printable-area
    placement:
      slot: before-chapter
      chapter: 1
      title: Prologue
  images/chapter.png:
    description: Before chapter one
    width: 40%
    anchor: bottom-left
    page_break: true
    page_container: printable-area
    placement:
      slot: before-chapter
      chapter: 2
      title: Chapter 1
";

fn cm_to_pt(cm: f64) -> f64 {
    cm * 72.0 / 2.54
}

fn px_to_pt(px: f64) -> f64 {
    px * 72.0 / f64::from(DPI)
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

fn write_metadata(folder: &Path) {
    fs::write(
        folder.join("metadata.yaml"),
        "---\ntitle: Synthetic Book\nauthor: Synthetic Author\nlanguage: en\n---\n",
    )
    .unwrap();
}

fn success_book(root: &Path) -> PathBuf {
    let folder = root.join("book");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("book.md"), BOOK).unwrap();
    write_metadata(&folder);
    write_png(&folder.join("images/after.png"), 180, 120, [190, 40, 40]);
    write_png(&folder.join("images/prologue.png"), 140, 160, [40, 190, 60]);
    write_png(&folder.join("images/chapter.png"), 160, 100, [40, 80, 200]);
    fs::write(folder.join("content-images.yaml"), MANIFEST).unwrap();
    folder
}

fn snapshot_inputs(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    [
        "book.md",
        "metadata.yaml",
        "content-images.yaml",
        "images/after.png",
        "images/prologue.png",
        "images/chapter.png",
    ]
    .into_iter()
    .filter_map(|name| {
        fs::read(folder.join(name))
            .ok()
            .map(|bytes| (name.to_string(), bytes))
    })
    .collect()
}

fn snapshot_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, directory: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let mut entries: Vec<_> = fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap())
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                out.insert(format!("{relative}/"), Vec::new());
                walk(root, &path, out);
            } else {
                out.insert(relative, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn read_epub(epub: &Path) -> BTreeMap<String, Vec<u8>> {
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
    assert!(output.status.success());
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
        "expected exactly one PDF page containing {needle:?}, got {matches:?} in {pages:#?}"
    );
    matches[0]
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

fn assert_block_in_printable(block: &Bounds, printable: &Bounds, label: &str) {
    let tol = 6.0;
    assert!(
        block.left >= printable.left - tol
            && block.right <= printable.right + tol
            && block.top >= printable.top - tol
            && block.bottom <= printable.bottom + tol,
        "{label}: block {block:?} must stay inside printable area {printable:?}"
    );
}

#[test]
fn manifest_placement_publishes_real_epub_unlisted_sections_and_pdf_isolated_pages() {
    let temp = TempDir::new().unwrap();
    let folder = success_book(temp.path());
    let inputs_before = snapshot_inputs(&folder);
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
    let result = manager(folder.clone())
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

    // The manifest alone includes the images; the manuscript has no references.
    assert_eq!(snapshot_inputs(&folder), inputs_before);
    let fixed = fs::read_to_string(folder.join("irie/fixed.md")).unwrap();
    assert!(!fixed.contains("[IMAGE:"), "{fixed}");
    assert_eq!(
        fixed
            .matches("# {.content-image-page .unnumbered .unlisted}")
            .count(),
        3,
        "{fixed}"
    );
    for expected in [
        "![After dedication](images/after.png){width=60% anchor=top-left .page-break .printable-area}",
        "![Before prologue](images/prologue.png){height=2in anchor=bottom-right .page-break .printable-area}",
        "![Before chapter one](images/chapter.png){width=40% anchor=bottom-left .page-break .printable-area}",
    ] {
        assert!(
            fixed.contains(expected),
            "missing {expected:?} in:\n{fixed}"
        );
    }
    let after_pos = fixed.find("![After dedication]").unwrap();
    let prologue_img_pos = fixed.find("![Before prologue]").unwrap();
    let prologue_pos = fixed.find("# Prologue").unwrap();
    let chapter_img_pos = fixed.find("![Before chapter one]").unwrap();
    let chapter_pos = fixed.find("# Chapter 1").unwrap();
    assert!(after_pos < prologue_img_pos);
    assert!(prologue_img_pos < prologue_pos);
    assert!(prologue_pos < chapter_img_pos);
    assert!(chapter_img_pos < chapter_pos);
    assert!(fixed.find("# {.dedication-page").unwrap() < after_pos);

    let epub = result.epub_output_path.expect("expected EPUB");
    let entries = read_epub(&epub);
    let docs = epub_spine_docs(&entries);
    let dedication_idx = doc_index(&docs, "class=\"dedication-page");
    let after_idx = doc_index(&docs, "After dedication");
    let prologue_img_idx = doc_index(&docs, "Before prologue");
    let prologue_idx = doc_index(&docs, "<h1>Prologue</h1>");
    let chapter_img_idx = doc_index(&docs, "Before chapter one");
    let chapter1_idx = doc_index(&docs, "<h1>Chapter 1</h1>");
    let chapter2_idx = doc_index(&docs, "<h1>Chapter 2</h1>");
    assert_eq!(
        after_idx,
        dedication_idx + 1,
        "after-dedication image must immediately follow dedication in spine"
    );
    assert_eq!(
        prologue_img_idx + 1,
        prologue_idx,
        "before-chapter image must immediately precede Prologue in spine"
    );
    assert_eq!(
        chapter_img_idx + 1,
        chapter1_idx,
        "before-chapter image must immediately precede Chapter 1 in spine"
    );
    assert!(after_idx < prologue_img_idx);
    assert!(prologue_idx < chapter_img_idx);
    assert!(chapter1_idx < chapter2_idx);
    let body_indices = [
        dedication_idx,
        after_idx,
        prologue_img_idx,
        prologue_idx,
        chapter_img_idx,
        chapter1_idx,
        chapter2_idx,
    ];
    let mut sorted = body_indices.to_vec();
    sorted.sort_unstable();
    assert_eq!(sorted, body_indices, "reading order must be monotonic");

    let nav = String::from_utf8(entries.get("EPUB/nav.xhtml").unwrap().clone()).unwrap();
    assert!(nav.contains("Prologue"), "{nav}");
    assert!(nav.contains("Chapter 1"), "{nav}");
    assert!(nav.contains("Chapter 2"), "{nav}");
    assert_eq!(nav.matches("<li id=\"toc-li-").count(), 3, "{nav}");
    for caption in ["After dedication", "Before prologue", "Before chapter one"] {
        assert!(
            !nav.contains(caption),
            "auto-placed image caption {caption:?} must not appear in TOC:\n{nav}"
        );
    }
    for (index, expected) in [
        (
            after_idx,
            (
                "After dedication",
                "style=\"width:60.0%\"",
                "data-anchor=\"top-left\"",
            ),
        ),
        (
            prologue_img_idx,
            (
                "Before prologue",
                "style=\"height:2in\"",
                "data-anchor=\"bottom-right\"",
            ),
        ),
        (
            chapter_img_idx,
            (
                "Before chapter one",
                "style=\"width:40.0%\"",
                "data-anchor=\"bottom-left\"",
            ),
        ),
    ] {
        let (name, content) = &docs[index];
        assert!(
            content.contains("class=\"level1 content-image-page unnumbered unlisted\""),
            "{name}: missing unlisted section wrapper:\n{content}"
        );
        assert!(
            content.contains("<h1 class=\"content-image-page unnumbered unlisted\"></h1>"),
            "{name}: missing hidden section heading:\n{content}"
        );
        assert!(
            content.contains("<figure>"),
            "{name}: missing figure:\n{content}"
        );
        assert!(
            content.contains(&format!("alt=\"{}\"", expected.0)),
            "{name}: missing image alt:\n{content}"
        );
        assert!(
            content.contains(&format!(
                "<figcaption aria-hidden=\"true\">{}</figcaption>",
                expected.0
            )),
            "{name}: missing normal caption:\n{content}"
        );
        assert!(
            content.contains(expected.1),
            "{name}: missing dimension style {}:\n{content}",
            expected.1
        );
        assert!(
            content.contains(expected.2),
            "{name}: missing inert anchor token {}:\n{content}",
            expected.2
        );
        assert!(!content.contains("epub:type=\"pagebreak\""), "{name}");
        assert!(!content.contains("<hr"), "{name}");
        let lower = content.to_ascii_lowercase();
        assert!(
            !lower.contains("break-before") && !lower.contains("break-after"),
            "{name}"
        );
        assert!(!content.contains("<h1>After dedication"), "{name}");
        assert!(
            !nav.contains(name.as_str()),
            "unlisted image section {name} must not be linked from nav"
        );
    }
    let css = String::from_utf8(
        entries
            .iter()
            .find(|(name, _)| name.ends_with(".css"))
            .map(|(_, bytes)| bytes.clone())
            .expect("EPUB stylesheet"),
    )
    .unwrap();
    assert!(
        css.contains("h1.content-image-page"),
        "stylesheet must hide the unlisted section heading"
    );
    assert!(
        !css.contains(".page-break") && !css.contains("data-anchor"),
        "EPUB stylesheet must not add PDF page-break/anchor layout rules"
    );

    let pdf = result.pdf_output_path.expect("expected PDF");
    let pages = pdf_pages(&pdf);
    assert_eq!(pdf_page_count(&pdf), pages.len());
    let dedication_page = page_index_containing(&pages, "For my family");
    let after_page = page_index_containing(&pages, "After dedication");
    let prologue_image_page = page_index_containing(&pages, "Before prologue");
    let prologue_page = page_index_containing(&pages, "PROLOGUE");
    let chapter_image_page = page_index_containing(&pages, "Before chapter one");
    let chapter1_page = page_index_containing(&pages, "CHAPTER 1");
    let chapter2_page = page_index_containing(&pages, "CHAPTER 2");
    assert!(dedication_page < after_page);
    assert!(after_page < prologue_image_page);
    assert!(prologue_image_page < prologue_page);
    assert!(prologue_page < chapter_image_page);
    assert!(chapter_image_page < chapter1_page);
    assert!(chapter1_page < chapter2_page);

    let image_pages = [
        (after_page, "After dedication", [190, 40, 40]),
        (prologue_image_page, "Before prologue", [40, 190, 60]),
        (chapter_image_page, "Before chapter one", [40, 80, 200]),
    ];
    for (page_index, caption, _) in image_pages {
        let text = &pages[page_index];
        assert!(text.contains(caption), "page {page_index}: {text}");
        for forbidden in [
            "For my family",
            "PROLOGUE",
            "Prologue prose.",
            "CHAPTER 1",
            "Chapter one prose.",
            "CHAPTER 2",
            "Chapter two prose.",
            "[IMAGE:",
            "content-image-page",
        ] {
            assert!(
                !text.contains(forbidden),
                "image page {page_index} must be isolated from {forbidden:?}: {text}"
            );
        }
        for (other_page, other_caption, _) in image_pages {
            if other_page != page_index {
                assert!(!text.contains(other_caption));
            }
        }
    }

    let raster_root = TempDir::new().unwrap();
    let after_raster = rasterize_page(raster_root.path(), &pdf, after_page + 1);
    let after_printable = printable_text_bounds(&after_raster, after_page);
    let after_image = color_bounds(&after_raster, [190, 40, 40]).expect("after image pixels");
    let after_caption =
        caption_bounds(&after_raster, &after_image, &after_printable).expect("after caption ink");
    let after_block = union_bounds(&after_image, &after_caption);
    assert_block_in_printable(&after_block, &after_printable, "after dedication");
    assert!(after_caption.top > after_image.bottom - 1.0);
    assert!(after_caption.width() < after_image.width() - 5.0);
    assert_px_close(
        after_image.width(),
        0.60 * text_width_pt() * f64::from(DPI) / 72.0,
        5.0,
        "after image width from 60%",
    );
    assert_px_close(
        after_image.height(),
        after_image.width() * 120.0 / 180.0,
        5.0,
        "after image aspect height",
    );
    assert_px_close(
        after_block.left,
        after_printable.left,
        6.0,
        "after top-left block left",
    );
    assert_px_close(
        after_block.top,
        after_printable.top,
        6.0,
        "after top-left block top",
    );
    assert_px_close(
        after_caption.left,
        after_image.left,
        6.0,
        "after caption left alignment",
    );

    let prologue_raster = rasterize_page(raster_root.path(), &pdf, prologue_image_page + 1);
    let prologue_printable = printable_text_bounds(&prologue_raster, prologue_image_page);
    let prologue_image =
        color_bounds(&prologue_raster, [40, 190, 60]).expect("prologue image pixels");
    let prologue_caption = caption_bounds(&prologue_raster, &prologue_image, &prologue_printable)
        .expect("prologue caption ink");
    let prologue_block = union_bounds(&prologue_image, &prologue_caption);
    assert_block_in_printable(&prologue_block, &prologue_printable, "before prologue");
    assert!(prologue_caption.top > prologue_image.bottom - 1.0);
    assert!(prologue_caption.width() < prologue_image.width() - 5.0);
    let expected_prologue_height = 2.0 * 72.0 * f64::from(DPI) / 72.0;
    assert_px_close(
        prologue_image.height(),
        expected_prologue_height,
        5.0,
        "prologue height from 2in",
    );
    assert_px_close(
        prologue_image.width(),
        prologue_image.height() * 140.0 / 160.0,
        5.0,
        "prologue aspect width",
    );
    assert_px_close(
        prologue_block.right,
        prologue_printable.right,
        6.0,
        "prologue bottom-right block right",
    );
    assert_px_close(
        prologue_block.bottom,
        prologue_printable.bottom,
        6.0,
        "prologue bottom-right block bottom",
    );
    assert_px_close(
        prologue_caption.right,
        prologue_image.right,
        6.0,
        "prologue caption right alignment",
    );

    let chapter_raster = rasterize_page(raster_root.path(), &pdf, chapter_image_page + 1);
    let chapter_printable = printable_text_bounds(&chapter_raster, chapter_image_page);
    let chapter_image = color_bounds(&chapter_raster, [40, 80, 200]).expect("chapter image pixels");
    let chapter_caption = caption_bounds(&chapter_raster, &chapter_image, &chapter_printable)
        .expect("chapter caption ink");
    let chapter_block = union_bounds(&chapter_image, &chapter_caption);
    assert_block_in_printable(&chapter_block, &chapter_printable, "before chapter one");
    assert!(chapter_caption.top > chapter_image.bottom - 1.0);
    assert_px_close(
        chapter_image.width(),
        0.40 * text_width_pt() * f64::from(DPI) / 72.0,
        5.0,
        "chapter image width from 40%",
    );
    assert_px_close(
        chapter_image.height(),
        chapter_image.width() * 100.0 / 160.0,
        5.0,
        "chapter image aspect height",
    );
    assert_px_close(
        chapter_block.left,
        chapter_printable.left,
        6.0,
        "chapter bottom-left block left",
    );
    assert_px_close(
        chapter_block.bottom,
        chapter_printable.bottom,
        6.0,
        "chapter bottom-left block bottom",
    );
    assert_px_close(
        chapter_caption.left,
        chapter_image.left,
        6.0,
        "chapter caption left alignment",
    );
    for (page_index, _, _) in image_pages {
        let raster = rasterize_page(raster_root.path(), &pdf, page_index + 1);
        let page_width = px_to_pt(f64::from(raster.width()));
        let page_height = px_to_pt(f64::from(raster.height()));
        assert!(
            (page_width - PAGE_WIDTH_PT).abs() < 1.0 && (page_height - PAGE_HEIGHT_PT).abs() < 1.0,
            "unexpected PDF page size on page {page_index}"
        );
    }
}

struct FailureCase {
    name: &'static str,
    manuscript: &'static str,
    manifest: String,
    images: &'static [&'static str],
    expected: &'static str,
}

fn write_failure_case(root: &Path, case: &FailureCase) -> PathBuf {
    let folder = root.join(case.name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("book.md"), case.manuscript).unwrap();
    write_metadata(&folder);
    for (index, image) in case.images.iter().enumerate() {
        write_png(
            &folder.join(image),
            24,
            12,
            [40 + index as u8 * 40, 90, 170],
        );
    }
    fs::write(folder.join("content-images.yaml"), &case.manifest).unwrap();
    folder
}

#[test]
fn publication_rejects_conflicts_invalid_placements_duplicates_and_malformed_manifests_before_writes()
 {
    let after_manifest = |path: &str| {
        format!(
            "version: 1\nimages:\n  {path}:\n    page_break: true\n    placement:\n      slot: after-dedication\n"
        )
    };
    let before_manifest = |path: &str, chapter: u32, title: &str| {
        format!(
            "version: 1\nimages:\n  {path}:\n    page_break: true\n    placement:\n      slot: before-chapter\n      chapter: {chapter}\n      title: {title}\n"
        )
    };
    let cases = [
        FailureCase {
            name: "conflict-directive",
            manuscript: "### *For my family*\n\n[IMAGE: images/placed.png]\n",
            manifest: after_manifest("images/placed.png"),
            images: &["images/placed.png"],
            expected: "cannot also be referenced",
        },
        FailureCase {
            name: "conflict-escaped-directive",
            manuscript: "### *For my family*\n\n\\[IMAGE: images/placed.png\\]\n",
            manifest: after_manifest("images/placed.png"),
            images: &["images/placed.png"],
            expected: "cannot also be referenced",
        },
        FailureCase {
            name: "conflict-markdown-image",
            manuscript: "### *For my family*\n\n![Map](images/placed.png)\n",
            manifest: after_manifest("images/placed.png"),
            images: &["images/placed.png"],
            expected: "cannot also be referenced",
        },
        FailureCase {
            name: "missing-dedication",
            manuscript: "## Prologue\n\nText.\n",
            manifest: after_manifest("images/placed.png"),
            images: &["images/placed.png"],
            expected: "no dedication page",
        },
        FailureCase {
            name: "out-of-range-chapter",
            manuscript: "## Prologue\n\nText.\n",
            manifest: before_manifest("images/placed.png", 2, "Chapter 2"),
            images: &["images/placed.png"],
            expected: "1 chapters",
        },
        FailureCase {
            name: "stale-chapter-title",
            manuscript: "## Prologue\n\nText.\n",
            manifest: before_manifest("images/placed.png", 1, "Old Title"),
            images: &["images/placed.png"],
            expected: "Old Title",
        },
        FailureCase {
            name: "duplicate-after-dedication",
            manuscript: "### *For my family*\n\n## Prologue\n\nText.\n",
            manifest: "version: 1\nimages:\n  images/one.png:\n    page_break: true\n    placement:\n      slot: after-dedication\n  images/two.png:\n    page_break: true\n    placement:\n      slot: after-dedication\n".to_string(),
            images: &["images/one.png", "images/two.png"],
            expected: "already assigned",
        },
        FailureCase {
            name: "malformed-placement",
            manuscript: "### *For my family*\n\n## Prologue\n\nText.\n",
            manifest: "version: 1\nimages:\n  images/placed.png:\n    page_break: false\n    placement:\n      slot: after-dedication\n".to_string(),
            images: &["images/placed.png"],
            expected: "page placement can only be set when page break is selected",
        },
    ];

    for case in cases {
        let temp = TempDir::new().unwrap();
        let folder = write_failure_case(temp.path(), &case);
        let before = snapshot_tree(&folder);
        let output = temp.path().join("out/fixed.md");
        fs::create_dir_all(output.parent().unwrap()).unwrap();
        let context = publication_context::for_book(
            &folder.join("book.md"),
            PublicationOptions {
                embed_cover: false,
                epub: true,
                pdf: true,
                azw3: false,
                ..Default::default()
            },
        )
        .unwrap();
        let result = manager(folder.clone())
            .publish(PublishArgs {
                context,
                output_path: Some(&output),
                enable_word_stats: false,
                enable_publishing: true,
                config_root: None,
                replace_pairs: None,
            })
            .unwrap();
        assert!(
            !result.validation_passed,
            "case {} unexpectedly passed",
            case.name
        );
        let error = result.validation_error.unwrap_or_default();
        assert!(
            error.contains(case.expected),
            "case {}: expected {:?} in {error:?}",
            case.name,
            case.expected
        );
        assert!(
            !output.exists(),
            "case {} must fail before writing fixed output",
            case.name
        );
        let after: BTreeMap<_, _> = snapshot_tree(&folder)
            .into_iter()
            .filter(|(path, _)| !path.starts_with("profiles/") && !path.starts_with("yard"))
            .collect();
        let expected: BTreeMap<_, _> = before
            .into_iter()
            .filter(|(path, _)| !path.starts_with("profiles/") && !path.starts_with("yard"))
            .collect();
        assert_eq!(
            after, expected,
            "case {} must leave the book folder inputs untouched",
            case.name
        );
        assert!(
            !folder.join("irie").exists(),
            "case {} must not create output artifacts",
            case.name
        );
    }
}

#[test]
fn publication_allows_satellite_references_to_manifest_placed_image() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("book.md"), "## Prologue\n\nText.\n").unwrap();
    write_metadata(&folder);
    write_png(&folder.join("images/placed.png"), 24, 12, [60, 120, 180]);
    fs::write(folder.join("blurb.md"), "![Blurb](images/placed.png)\n").unwrap();
    fs::write(
        folder.join("content-images.yaml"),
        "version: 1\nimages:\n  images/placed.png:\n    description: Placed\n    page_break: true\n    placement:\n      slot: before-chapter\n      chapter: 1\n      title: Prologue\n",
    )
    .unwrap();
    let before = snapshot_tree(&folder);
    let output = temp.path().join("out/fixed.md");
    fs::create_dir_all(output.parent().unwrap()).unwrap();
    let context = publication_context::for_book(
        &folder.join("book.md"),
        PublicationOptions {
            embed_cover: false,
            epub: false,
            pdf: false,
            azw3: false,
            ..Default::default()
        },
    )
    .unwrap();
    let result = manager(folder.clone())
        .publish(PublishArgs {
            context,
            output_path: Some(&output),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })
        .unwrap();
    assert!(
        result.validation_passed,
        "satellite references must not conflict: {:?}",
        result.validation_error
    );
    assert!(output.exists());
    let fixed = fs::read_to_string(&output).unwrap();
    assert!(
        fixed.contains("![Placed](images/placed.png){.page-break .full-page}"),
        "{fixed}"
    );
    let after: BTreeMap<_, _> = snapshot_tree(&folder)
        .into_iter()
        .filter(|(path, _)| !path.starts_with("profiles/") && !path.starts_with("yard"))
        .collect();
    let expected: BTreeMap<_, _> = before
        .into_iter()
        .filter(|(path, _)| !path.starts_with("profiles/") && !path.starts_with("yard"))
        .collect();
    assert_eq!(after, expected);
}
