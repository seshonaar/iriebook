//! Independent real-Pandoc/LaTeX acceptance for PDF frontmatter page sequence.
//!
//! Pins the existing blank-page behavior around the dedication and first
//! chapter so later content-image placement slices cannot regress the
//! baseline reading order, page parity, or blank pages. Uses real publication
//! through `EbookPublicationManager`, real PDF output, text extraction, and
//! page rasterization to verify pages are truly blank (including no printed
//! page number).

#![cfg(unix)]

use image::RgbImage;
use iriebook::engines::{
    analysis::word_analyzer::WordAnalyzer,
    text_processing::{
        markdown_transform::MarkdownTransformer, quote_fixer::QuoteFixer,
        whitespace_trimmer::WhitespaceTrimmer, word_replacement::WordReplacer,
    },
    validation::validator::Validator,
};
use iriebook::managers::ebook_publication::{EbookPublicationManager, PublishArgs};
use iriebook::resource_access::{
    archive::ZipArchiver, calibre::CalibreConverter, git::GitClient, pandoc::PandocConverter,
    publication_context, series_catalog::WorkspaceSeriesCandidateProvider,
};
use iriebook::utilities::types::PublicationOptions;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tempfile::TempDir;

const DPI: u32 = 144;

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

struct PublishedPdf {
    _temp: TempDir,
    pdf: PathBuf,
}

fn publish_pdf(manuscript: &str) -> PublishedPdf {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    fs::write(&book, manuscript).unwrap();
    fs::write(
        temp.path().join("metadata.yaml"),
        "---\ntitle: Synthetic Book\nauthor: Synthetic Author\nlanguage: en\n---\n",
    )
    .unwrap();
    let manager = manager(temp.path().to_path_buf());
    let options = PublicationOptions {
        embed_cover: false,
        epub: false,
        pdf: true,
        azw3: false,
        ..Default::default()
    };
    let context = publication_context::for_book(&book, options).unwrap();
    let result = manager
        .publish(PublishArgs {
            context,
            output_path: None,
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })
        .unwrap();
    assert!(result.validation_passed, "{:?}", result.validation_error);
    let pdf = result.pdf_output_path.expect("expected PDF output");
    PublishedPdf { _temp: temp, pdf }
}

fn pdf_page_count(pdf: &Path) -> usize {
    let output = Command::new("pdfinfo")
        .arg(pdf)
        .output()
        .expect("pdfinfo must run");
    assert!(
        output.status.success(),
        "pdfinfo failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    text.lines()
        .find_map(|line| line.strip_prefix("Pages:"))
        .expect("Pages line in pdfinfo output")
        .trim()
        .parse()
        .expect("numeric PDF page count")
}

fn pdf_pages_text(pdf: &Path) -> Vec<String> {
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

fn non_white_pixel_count(image: &RgbImage) -> usize {
    image
        .pixels()
        .filter(|pixel| {
            let [r, g, b] = pixel.0;
            r < 245 || g < 245 || b < 245
        })
        .count()
}

fn assert_blank_page(pdf: &Path, text: &str, page: usize) {
    assert!(
        text.is_empty(),
        "blank PDF page {page} unexpectedly contains text:\n{text}"
    );
    let temp = TempDir::new().unwrap();
    let image = rasterize_page(temp.path(), pdf, page);
    assert_eq!(
        non_white_pixel_count(&image),
        0,
        "blank PDF page {page} contains visible ink (including headers/footers)"
    );
}

fn assert_page_has_ink(pdf: &Path, page: usize) {
    let temp = TempDir::new().unwrap();
    let image = rasterize_page(temp.path(), pdf, page);
    assert!(
        non_white_pixel_count(&image) > 0,
        "PDF page {page} should have visible content"
    );
}

fn assert_contains_all(page: &str, needles: &[&str], label: &str) {
    for needle in needles {
        assert!(
            page.contains(needle),
            "{label} page is missing {needle:?}:\n{page}"
        );
    }
}

#[test]
fn no_dedication_keeps_single_blank_page_before_first_chapter() {
    let published = publish_pdf(
        "\
## Chapter 1

First chapter prose.

## Chapter 2

Second chapter prose.
",
    );
    let pdf = &published.pdf;
    let pages = pdf_pages_text(pdf);
    assert_eq!(
        pdf_page_count(pdf),
        pages.len(),
        "pdfinfo page count must match extracted page count"
    );
    assert_eq!(
        pages.len(),
        4,
        "expected title, one blank, and two chapter pages:\n{pages:#?}"
    );

    assert_contains_all(&pages[0], &["SYNTHETIC BOOK", "SYNTHETIC AUTHOR"], "title");
    assert_contains_all(
        &pages[2],
        &["CHAPTER 1", "First chapter prose.", "3"],
        "chapter 1",
    );
    assert_contains_all(
        &pages[3],
        &["CHAPTER 2", "Second chapter prose.", "4"],
        "chapter 2",
    );
    assert!(!pages[2].contains("CHAPTER 2"));
    assert!(!pages[3].contains("CHAPTER 1"));

    assert_blank_page(pdf, &pages[1], 2);
    assert_page_has_ink(pdf, 1);
    assert_page_has_ink(pdf, 3);
    assert_page_has_ink(pdf, 4);

    // Page 3 is an odd physical page: the first chapter starts recto/right.
    let chapter_page_number = 3usize;
    assert_eq!(chapter_page_number % 2, 1);
    assert!(pages[2].contains("CHAPTER 1"));
}

#[test]
fn dedication_keeps_both_blank_pages_and_first_chapter_on_recto() {
    let published = publish_pdf(
        "\
### *For my family*

## Chapter 1

First chapter prose.

## Chapter 2

Second chapter prose.
",
    );
    let pdf = &published.pdf;
    let pages = pdf_pages_text(pdf);
    assert_eq!(
        pdf_page_count(pdf),
        pages.len(),
        "pdfinfo page count must match extracted page count"
    );
    assert_eq!(
        pages.len(),
        6,
        "expected title, dedication, two blanks, and two chapter pages:\n{pages:#?}"
    );

    assert_contains_all(&pages[0], &["SYNTHETIC BOOK", "SYNTHETIC AUTHOR"], "title");
    assert_contains_all(&pages[1], &["For my family"], "dedication");
    assert!(!pages[1].contains("CHAPTER"));
    assert!(!pages[1].contains("2"), "dedication must hide page number");

    assert_contains_all(
        &pages[4],
        &["CHAPTER 1", "First chapter prose.", "5"],
        "chapter 1",
    );
    assert_contains_all(
        &pages[5],
        &["CHAPTER 2", "Second chapter prose.", "6"],
        "chapter 2",
    );
    assert!(!pages[4].contains("CHAPTER 2"));
    assert!(!pages[5].contains("CHAPTER 1"));

    assert_blank_page(pdf, &pages[2], 3);
    assert_blank_page(pdf, &pages[3], 4);
    assert_page_has_ink(pdf, 1);
    assert_page_has_ink(pdf, 2);
    assert_page_has_ink(pdf, 5);
    assert_page_has_ink(pdf, 6);

    // Dedication is on left/verso page 2; chapter 1 starts on right/recto page 5.
    assert_eq!(2usize % 2, 0);
    assert_eq!(5usize % 2, 1);
}

#[test]
fn dedication_with_named_prologue_keeps_blank_pages_and_sequential_chapters() {
    let published = publish_pdf(
        "\
### *For my family*

## Prologue

Opening words of the prologue.

## Chapter 1

First chapter prose.
",
    );
    let pdf = &published.pdf;
    let pages = pdf_pages_text(pdf);
    assert_eq!(
        pdf_page_count(pdf),
        pages.len(),
        "pdfinfo page count must match extracted page count"
    );
    assert_eq!(
        pages.len(),
        6,
        "expected title, dedication, two blanks, prologue, and chapter 1:\n{pages:#?}"
    );

    assert_contains_all(&pages[0], &["SYNTHETIC BOOK", "SYNTHETIC AUTHOR"], "title");
    assert_contains_all(&pages[1], &["For my family"], "dedication");
    assert_contains_all(
        &pages[4],
        &["PROLOGUE", "Opening words of the prologue.", "5"],
        "prologue",
    );
    assert_contains_all(
        &pages[5],
        &["CHAPTER 1", "First chapter prose.", "6"],
        "chapter 1",
    );

    assert_blank_page(pdf, &pages[2], 3);
    assert_blank_page(pdf, &pages[3], 4);
    assert_eq!(5usize % 2, 1, "prologue starts on recto/right page 5");
    assert!(!pages[5].contains("PROLOGUE"));
    assert!(!pages[4].contains("CHAPTER 1"));
}
