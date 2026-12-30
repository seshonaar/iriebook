//! Real-PDF acceptance that one-line body paragraphs stay with preceding text.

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
use iriebook::resource_access::file;
use iriebook::resource_access::pandoc::PandocConverter;
use iriebook::resource_access::{
    archive::ZipArchiver, calibre::CalibreConverter, git::GitClient, publication_context,
    series_catalog::WorkspaceSeriesCandidateProvider,
};
use iriebook::utilities::types::{PdfPageProfile, PdfProfileDocument, PublicationOptions};
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tempfile::TempDir;

const FILLER_WORDS: &str = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma tau upsilon phi chi psi omega ";
const ONE_LINE_PARAGRAPH: &str = "That much was true.";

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

fn write_profile(book: &Path) {
    let mut document = PdfProfileDocument::from(PdfPageProfile::Draft2Digital.output_profile());
    document.render.enabled = true;
    document.render.font_family = "Liberation Serif".to_string();
    document.render.font_size = "11pt".to_string();
    document.render.line_spacing = 1.2;
    document.render.inner_margin = "2.2cm".to_string();
    document.render.outer_margin = "1.8cm".to_string();
    document.render.top_margin = "1.8cm".to_string();
    document.render.bottom_margin = "1.8cm".to_string();
    document.render.justified = true;
    document.render.pdf_engine = "xelatex".to_string();
    file::save_pdf_profile_document(book, PdfPageProfile::Draft2Digital, &document).unwrap();
}

fn fill_words(count: usize) -> String {
    FILLER_WORDS
        .split_whitespace()
        .cycle()
        .take(count)
        .collect::<Vec<_>>()
        .join(" ")
}

fn write_book(root: &Path, manuscript: &str) -> PathBuf {
    let workspace = root.join("workspace");
    let book_dir = workspace.join("book");
    fs::create_dir_all(&book_dir).unwrap();
    let book = book_dir.join("book.md");
    fs::write(&book, manuscript).unwrap();
    fs::write(
        book_dir.join("metadata.yaml"),
        "---\ntitle: \"Synthetic Keep Book\"\nauthor: \"Synthetic Author\"\nlanguage: en\n---\n",
    )
    .unwrap();
    write_profile(&book);
    book
}

fn write_png(path: &Path) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    RgbImage::from_pixel(200, 120, Rgb([40, 80, 200]))
        .save(path)
        .unwrap();
}

fn publish_pdf(book: &Path) -> PathBuf {
    let workspace = book.parent().unwrap().parent().unwrap();
    let context = publication_context::for_book(
        book,
        PublicationOptions {
            embed_cover: false,
            epub: false,
            pdf: true,
            azw3: false,
            ..Default::default()
        },
    )
    .unwrap();
    let result = manager(workspace.to_path_buf())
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
    result.pdf_output_path.expect("expected PDF")
}

#[derive(Debug)]
struct PdfLine {
    y_min: f64,
    text: String,
}

fn is_body_line(line: &PdfLine) -> bool {
    !line.text.is_empty() && !line.text.chars().all(|c| c.is_ascii_digit())
}

fn pdf_pages_lines(pdf: &Path) -> Vec<Vec<PdfLine>> {
    let output = Command::new("pdftotext")
        .args(["-bbox-layout", "-enc", "UTF-8"])
        .arg(pdf)
        .arg("-")
        .output()
        .expect("run pdftotext -bbox-layout");
    assert!(
        output.status.success(),
        "pdftotext -bbox-layout failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let html = String::from_utf8(output.stdout).unwrap();
    let page_re = Regex::new(r#"(?s)<page\b[^>]*>(.*?)</page>"#).unwrap();
    let line_re = Regex::new(r#"(?s)<line\b([^>]*)>(.*?)</line>"#).unwrap();
    let y_min_re = Regex::new(r#"\byMin="([0-9.]+)""#).unwrap();
    let word_re = Regex::new(r#"(?s)<word\b[^>]*>(.*?)</word>"#).unwrap();
    let collapse = |value: &str| value.split_whitespace().collect::<Vec<_>>().join(" ");

    page_re
        .captures_iter(&html)
        .map(|page| {
            line_re
                .captures_iter(&page[1])
                .map(|line| {
                    let y_min = y_min_re.captures(&line[1]).unwrap()[1]
                        .parse::<f64>()
                        .unwrap();
                    let text = word_re
                        .captures_iter(&line[2])
                        .map(|word| word[1].to_string())
                        .collect::<Vec<_>>()
                        .join(" ");
                    PdfLine {
                        y_min,
                        text: collapse(&text),
                    }
                })
                .collect()
        })
        .collect()
}

fn page_index_containing(pages: &[Vec<PdfLine>], needle: &str) -> usize {
    pages
        .iter()
        .position(|lines| lines.iter().any(|line| line.text.contains(needle)))
        .unwrap_or_else(|| panic!("no PDF page contains {needle:?}: {pages:#?}"))
}

#[test]
fn one_line_body_paragraph_is_kept_with_preceding_lines_in_pdf() {
    let root = TempDir::new().unwrap();
    let manuscript = format!(
        "## Chapter 1\n\nPRECEDING_START {} PRECEDING_END\n\n{}\n",
        fill_words(250),
        ONE_LINE_PARAGRAPH
    );
    let book = write_book(root.path(), &manuscript);
    let pdf = publish_pdf(&book);
    let pages = pdf_pages_lines(&pdf);

    let final_pages: Vec<usize> = pages
        .iter()
        .enumerate()
        .filter(|(_, lines)| lines.iter().any(|line| line.text == ONE_LINE_PARAGRAPH))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(
        final_pages.len(),
        1,
        "one-line paragraph should appear once in the PDF: {pages:#?}"
    );
    let final_page_index = final_pages[0];
    let final_page = &pages[final_page_index];
    let final_line_index = final_page
        .iter()
        .position(|line| line.text == ONE_LINE_PARAGRAPH)
        .unwrap();
    let preceding_body_lines: Vec<&PdfLine> = final_page[..final_line_index]
        .iter()
        .filter(|line| is_body_line(line))
        .collect();
    let final_line = &final_page[final_line_index];

    assert!(
        preceding_body_lines.len() >= 2,
        "one-line paragraph must not be stranded alone on its page; expected at least two preceding body lines, found {}: {pages:#?}",
        preceding_body_lines.len()
    );
    assert!(
        preceding_body_lines
            .iter()
            .any(|line| line.text.contains("PRECEDING_END")),
        "lines kept with the one-line paragraph should be the end of the preceding paragraph: {pages:#?}"
    );

    let fixed = fs::read_to_string(root.path().join("workspace/book/irie/fixed.md")).unwrap();
    assert!(
        fixed.contains(ONE_LINE_PARAGRAPH),
        "intermediate markdown should retain the one-line paragraph: {fixed}"
    );
    assert!(
        !fixed.contains("irieKeepSingleLineWithPrevious"),
        "intermediate markdown should not expose the LaTeX keep guard: {fixed}"
    );

    println!(
        "one-line paragraph kept with {} preceding line(s) on page {} at yMin={:.3}pt",
        preceding_body_lines.len(),
        final_page_index + 1,
        final_line.y_min
    );
}

#[test]
fn multi_line_paragraph_is_not_kept_with_previous_page_in_pdf() {
    let root = TempDir::new().unwrap();
    let manuscript = format!(
        "## Chapter 1\n\nPRECEDING_START {} PRECEDING_END\n\nLONG_START alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma tau upsilon phi chi psi omega alpha beta gamma delta LONG_END\n",
        fill_words(250)
    );
    let book = write_book(root.path(), &manuscript);
    let pdf = publish_pdf(&book);
    let pages = pdf_pages_lines(&pdf);

    let preceding_page_index = page_index_containing(&pages, "PRECEDING_START");
    let long_page_index = page_index_containing(&pages, "LONG_START");
    assert_eq!(
        long_page_index,
        preceding_page_index + 1,
        "multi-line paragraph should start on the next page once the preceding page is full: {pages:#?}"
    );
    let preceding_page = &pages[preceding_page_index];
    assert!(
        preceding_page
            .iter()
            .any(|line| line.text.contains("PRECEDING_END")),
        "preceding paragraph should stay complete on the preceding page: {pages:#?}"
    );
    assert!(
        !preceding_page
            .iter()
            .any(|line| line.text.contains("LONG_START")),
        "multi-line paragraph should not start on the preceding page: {pages:#?}"
    );

    let long_page = &pages[long_page_index];
    let long_start_index = long_page
        .iter()
        .position(|line| line.text.contains("LONG_START"))
        .unwrap();
    let pulled_lines: Vec<&PdfLine> = long_page[..long_start_index]
        .iter()
        .filter(|line| is_body_line(line))
        .collect();
    assert!(
        pulled_lines.is_empty(),
        "a paragraph that does not fit on one line must not pull preceding lines onto its page, found {pulled_lines:#?}: {pages:#?}"
    );
    assert!(
        long_page.iter().any(|line| line.text.contains("LONG_END")),
        "multi-line paragraph should remain complete on its page: {pages:#?}"
    );
}

#[test]
fn page_break_figure_paragraph_remains_isolated_in_pdf() {
    let root = TempDir::new().unwrap();
    let manuscript = format!(
        "## Chapter 1\n\nPRECEDING_START {} PRECEDING_END\n\n![Short caption](images/figure.png){{.page-break .printable-area}}\n\nAFTER_FIGURE paragraph.\n",
        fill_words(250)
    );
    let book = write_book(root.path(), &manuscript);
    write_png(&root.path().join("workspace/book/images/figure.png"));
    let pdf = publish_pdf(&book);
    let pages = pdf_pages_lines(&pdf);

    let preceding_page_index = page_index_containing(&pages, "PRECEDING_END");
    let figure_page_index = page_index_containing(&pages, "Short caption");
    let after_page_index = page_index_containing(&pages, "AFTER_FIGURE");
    assert_eq!(
        figure_page_index,
        preceding_page_index + 1,
        "page-break figure should start on the page after the preceding paragraph: {pages:#?}"
    );
    assert_eq!(
        after_page_index,
        figure_page_index + 1,
        "paragraph after a page-break figure should resume on the following page: {pages:#?}"
    );
    let figure_page = &pages[figure_page_index];
    assert!(
        figure_page
            .iter()
            .any(|line| line.text.contains("Figure 1: Short caption")),
        "page-break figure should keep its visible caption: {pages:#?}"
    );
    assert!(
        !figure_page
            .iter()
            .any(|line| line.text.contains("PRECEDING_END") || line.text.contains("AFTER_FIGURE")),
        "page-break figure page should not be joined with body text: {pages:#?}"
    );
}
