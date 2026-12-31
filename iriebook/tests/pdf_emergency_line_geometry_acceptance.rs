//! Real-Publication/PDF acceptance for geometry-based emergency page limits.
//!
//! Exercises safe chapter page extension at page-213-like geometry,
//! safe/unsafe subtitle and scene-break bounds via footer clearance, and
//! capped extension that does not spill following content into the footer.

#![cfg(unix)]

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
const RAW_CLEAR: &str = "```{=latex}\n\\clearpage\n```\n";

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

fn write_profile(book: &Path, profile: PdfPageProfile) {
    let mut document = PdfProfileDocument::from(profile.output_profile());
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
    file::save_pdf_profile_document(book, profile, &document).unwrap();
}

fn fill_words(count: usize) -> String {
    FILLER_WORDS
        .split_whitespace()
        .cycle()
        .take(count)
        .collect::<Vec<_>>()
        .join(" ")
}

fn write_book_with_profile(root: &Path, manuscript: &str, profile: PdfPageProfile) -> PathBuf {
    let workspace = root.join("workspace");
    let book_dir = workspace.join("book");
    fs::create_dir_all(&book_dir).unwrap();
    let book = book_dir.join("book.md");
    fs::write(&book, manuscript).unwrap();
    fs::write(
        book_dir.join("metadata.yaml"),
        "---\ntitle: \"Synthetic Emergency Book\"\nauthor: \"Synthetic Author\"\nlanguage: en\n---\n",
    )
    .unwrap();
    write_profile(&book, profile);
    book
}

fn publish_pdf_with_profile(
    root: &Path,
    profile: PdfPageProfile,
    manuscript: &str,
    prepare: impl FnOnce(&Path),
) -> PathBuf {
    let book = write_book_with_profile(root, manuscript, profile);
    prepare(book.parent().unwrap());
    let workspace = book.parent().unwrap().parent().unwrap();
    let context = publication_context::for_book(
        &book,
        PublicationOptions {
            embed_cover: false,
            epub: false,
            pdf: true,
            azw3: false,
            pdf_profile: profile,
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

fn publish_pdf(root: &Path, manuscript: &str, prepare: impl FnOnce(&Path)) -> PathBuf {
    publish_pdf_with_profile(root, PdfPageProfile::Draft2Digital, manuscript, prepare)
}

#[derive(Debug)]
struct PdfLine {
    y_min: f64,
    y_max: f64,
    text: String,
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
    let line_re = Regex::new(r#"(?s)<line\b([^>]*)>(.*?)</line>"#).unwrap();
    let y_min_re = Regex::new(r#"\byMin="([0-9.]+)""#).unwrap();
    let y_max_re = Regex::new(r#"\byMax="([0-9.]+)""#).unwrap();
    let word_re = Regex::new(r#"(?s)<word\b[^>]*>(.*?)</word>"#).unwrap();
    let collapse = |value: &str| value.split_whitespace().collect::<Vec<_>>().join(" ");
    Regex::new(r#"(?s)<page\b[^>]*>(.*?)</page>"#)
        .unwrap()
        .captures_iter(&html)
        .map(|page| {
            line_re
                .captures_iter(&page[1])
                .map(|line| {
                    let attrs = &line[1];
                    let text = word_re
                        .captures_iter(&line[2])
                        .map(|word| word[1].to_string())
                        .collect::<Vec<_>>()
                        .join(" ");
                    PdfLine {
                        y_min: y_min_re.captures(attrs).unwrap()[1].parse::<f64>().unwrap(),
                        y_max: y_max_re.captures(attrs).unwrap()[1].parse::<f64>().unwrap(),
                        text: collapse(&text),
                    }
                })
                .collect()
        })
        .collect()
}

fn body_lines(lines: &[PdfLine]) -> Vec<&PdfLine> {
    lines
        .iter()
        .filter(|line| {
            !line.text.is_empty()
                && !line
                    .text
                    .chars()
                    .all(|character| character.is_ascii_digit())
        })
        .collect()
}

fn page_number_line(lines: &[PdfLine]) -> Option<&PdfLine> {
    lines.iter().find(|line| {
        !line.text.is_empty()
            && line
                .text
                .chars()
                .all(|character| character.is_ascii_digit())
    })
}

fn page_index_containing(pages: &[Vec<PdfLine>], needle: &str) -> usize {
    pages
        .iter()
        .position(|lines| lines.iter().any(|line| line.text.contains(needle)))
        .unwrap_or_else(|| panic!("no PDF page contains {needle:?}: {pages:#?}"))
}

fn assert_single_line_extension_geometry(pages: &[Vec<PdfLine>]) {
    for (page_index, lines) in pages.iter().enumerate() {
        let body = body_lines(lines);
        assert!(
            body.len() <= 32,
            "page {} has {} body lines; more than one emergency line was added: {lines:#?}",
            page_index + 1,
            body.len()
        );
        if let Some(footer) = page_number_line(lines) {
            if let Some(last_body) = body.last() {
                assert!(
                    last_body.y_max < footer.y_min,
                    "page {} body bottom {:.2}pt overlaps page number at {:.2}pt: {lines:#?}",
                    page_index + 1,
                    last_body.y_max,
                    footer.y_min
                );
            }
        }
    }
}

#[test]
fn chapter_opening_page_extends_two_line_paragraph_at_page_213_geometry() {
    let root = TempDir::new().unwrap();
    let manuscript = format!(
        "## Chapter 1\n\nPAGE213_FILL_START {} PAGE213_FILL_END\n\nPAGE213_TARGET_START {} PAGE213_TARGET_END (goes).\n\nAFTER_PAGE213_START {} AFTER_PAGE213_END\n",
        fill_words(240),
        fill_words(8),
        fill_words(20),
    );
    let pdf = publish_pdf(root.path(), &manuscript, |_| {});
    let pages = pdf_pages_lines(&pdf);
    assert_single_line_extension_geometry(&pages);

    let chapter_page = page_index_containing(&pages, "CHAPTER 1");
    let fill_page = page_index_containing(&pages, "PAGE213_FILL_END");
    let target_page = page_index_containing(&pages, "PAGE213_TARGET_START");
    let target_end_page = page_index_containing(&pages, "PAGE213_TARGET_END");
    assert_eq!(
        fill_page, chapter_page,
        "the page-213-like chapter filler must sit on the chapter-opening page: {pages:#?}"
    );
    assert_eq!(
        target_page, chapter_page,
        "a safe plain chapter page must absorb the overflowing two-line paragraph: {pages:#?}"
    );
    assert_eq!(
        target_end_page, chapter_page,
        "both lines of the page-213-like paragraph must stay on the extended chapter page: {pages:#?}"
    );

    let chapter_body = body_lines(&pages[chapter_page]);
    assert_eq!(
        chapter_body.first().unwrap().text,
        "CHAPTER 1",
        "test starts with the chapter title: {pages:#?}"
    );
    assert_eq!(
        chapter_body.len(),
        24,
        "chapter title plus 21 filler lines plus the two-line paragraph gives 24 body lines: {pages:#?}"
    );
    let fill_end_index = chapter_body
        .iter()
        .position(|line| line.text.contains("PAGE213_FILL_END"))
        .unwrap();
    let paragraph_lines = &chapter_body[fill_end_index + 1..];
    assert_eq!(
        paragraph_lines.len(),
        2,
        "the two-line paragraph must keep both lines after the filler: {pages:#?}"
    );
    assert!(paragraph_lines[0].text.contains("PAGE213_TARGET_START"));
    assert!(
        paragraph_lines[1]
            .text
            .contains("PAGE213_TARGET_END (goes).")
    );
    let footer = page_number_line(&pages[chapter_page]).expect("page number");
    assert!(
        paragraph_lines.iter().all(|line| line.y_max < footer.y_min),
        "the extended chapter page must stay above the page number: {pages:#?}"
    );
    assert_eq!(
        page_index_containing(&pages, "AFTER_PAGE213_START"),
        chapter_page + 1,
        "the following paragraph must start on the next page: {pages:#?}"
    );
}

#[test]
fn subtitle_page_safe_extension_is_capped_and_does_not_spill_following_line() {
    let root = TempDir::new().unwrap();
    let manuscript = format!(
        "## Chapter 1 - Synthetic Subtitle\n\nSUB_FILL_START {} SUB_FILL_END\n\nSUB_TARGET_START {} SUB_TARGET_END (goes).\n\nSPILL GUARD.\n\nAFTER_SPILL_START {} AFTER_SPILL_END\n",
        fill_words(225),
        fill_words(8),
        fill_words(20),
    );
    let pdf = publish_pdf(root.path(), &manuscript, |_| {});
    let pages = pdf_pages_lines(&pdf);
    assert_single_line_extension_geometry(&pages);

    let chapter_page = page_index_containing(&pages, "CHAPTER 1");
    let target_page = page_index_containing(&pages, "SUB_TARGET_START");
    let target_end_page = page_index_containing(&pages, "SUB_TARGET_END");
    assert_eq!(
        target_page, chapter_page,
        "a subtitle page with enough footer clearance must absorb the overflowing two-line paragraph: {pages:#?}"
    );
    assert_eq!(
        target_end_page, chapter_page,
        "both lines of the overflowing paragraph must stay on the extended subtitle page: {pages:#?}"
    );
    let chapter_body = body_lines(&pages[chapter_page]);
    assert_eq!(chapter_body.first().unwrap().text, "CHAPTER 1");
    assert!(
        chapter_body
            .iter()
            .any(|line| line.text.contains("Synthetic Subtitle")),
        "subtitle line must render on the chapter page: {pages:#?}"
    );
    assert_eq!(
        chapter_body.len(),
        24,
        "chapter title, subtitle, 20 filler lines and the two-line paragraph give 24 body lines: {pages:#?}"
    );
    let fill_end_index = chapter_body
        .iter()
        .position(|line| line.text.contains("SUB_FILL_END"))
        .unwrap();
    let paragraph_lines = &chapter_body[fill_end_index + 1..];
    assert_eq!(
        paragraph_lines.len(),
        2,
        "the two-line subtitle-page paragraph must stay whole: {pages:#?}"
    );
    assert!(paragraph_lines[0].text.contains("SUB_TARGET_START"));
    assert!(paragraph_lines[1].text.contains("SUB_TARGET_END (goes)."));
    let footer = page_number_line(&pages[chapter_page]).expect("page number");
    assert!(
        paragraph_lines.iter().all(|line| line.y_max < footer.y_min),
        "the extended subtitle page must stay above the page number: {pages:#?}"
    );
    assert!(
        !pages[chapter_page]
            .iter()
            .any(|line| line.text.contains("SPILL GUARD.")),
        "capped extension must not let the following line spill onto the extended page: {pages:#?}"
    );
    let spill_page = page_index_containing(&pages, "SPILL GUARD.");
    assert_eq!(
        spill_page,
        chapter_page + 1,
        "the following line must start on the next page: {pages:#?}"
    );
    assert!(
        body_lines(&pages[spill_page])[0]
            .text
            .contains("SPILL GUARD."),
        "the following line must be the first line of the next page: {pages:#?}"
    );
    assert_eq!(
        page_index_containing(&pages, "AFTER_SPILL_START"),
        spill_page,
        "the following paragraph continues on that next page: {pages:#?}"
    );
}

#[test]
fn two_line_subtitle_page_blocks_unsafe_extension_by_footer_clearance() {
    let root = TempDir::new().unwrap();
    let manuscript = format!(
        "## Chapter 1 - A Synthetic Subtitle Long Enough To Wrap Across Several Lines Without Any Punctuation At All Just Words\n\nSUB_FILL_START {} SUB_FILL_END\n\nSUB_TARGET_START {} SUB_TARGET_END (goes).\n\nAFTER_SUB_START {} AFTER_SUB_END\n",
        fill_words(225),
        fill_words(8),
        fill_words(20),
    );
    let pdf = publish_pdf(root.path(), &manuscript, |_| {});
    let pages = pdf_pages_lines(&pdf);
    assert_single_line_extension_geometry(&pages);

    let chapter_page = page_index_containing(&pages, "CHAPTER 1");
    let chapter_body = body_lines(&pages[chapter_page]);
    assert!(
        chapter_body
            .iter()
            .any(|line| line.text.contains("A Synthetic Subtitle")),
        "the wrapped subtitle must start on the chapter page: {pages:#?}"
    );
    assert!(
        chapter_body
            .iter()
            .any(|line| line.text.contains("Lines Without Any Punctuation")),
        "the subtitle must actually wrap onto a second line: {pages:#?}"
    );
    assert_eq!(
        chapter_body.len(),
        23,
        "the unsafe subtitle page must keep only the title, two subtitle lines and 20 filler lines: {pages:#?}"
    );
    assert!(
        !pages[chapter_page]
            .iter()
            .any(|line| line.text.contains("SUB_TARGET")),
        "the two-line paragraph must not be forced onto a subtitle page with insufficient footer clearance: {pages:#?}"
    );
    let footer = page_number_line(&pages[chapter_page]).expect("page number");
    assert!(
        chapter_body.last().unwrap().y_max < footer.y_min,
        "the blocked subtitle page must stay above the page number: {pages:#?}"
    );

    let target_page = page_index_containing(&pages, "SUB_TARGET_START");
    let target_end_page = page_index_containing(&pages, "SUB_TARGET_END");
    assert_eq!(
        target_page,
        chapter_page + 1,
        "the blocked two-line paragraph moves to the next page: {pages:#?}"
    );
    assert_eq!(
        target_end_page, target_page,
        "the blocked two-line paragraph must remain whole on the next page: {pages:#?}"
    );
    let target_body = body_lines(&pages[target_page]);
    assert!(
        target_body[0].text.contains("SUB_TARGET_START"),
        "target paragraph starts on the next page: {pages:#?}"
    );
    assert!(
        target_body[1].text.contains("SUB_TARGET_END (goes)."),
        "second target line follows on the next page: {pages:#?}"
    );
}

#[test]
fn scene_break_page_safe_bound_keeps_two_line_paragraph_clear_of_footer() {
    let root = TempDir::new().unwrap();
    let manuscript = format!(
        "## Chapter 1\n\nOpening line.\n\n{RAW_CLEAR}\n\\#\n\nSCENE_FILL_START {} SCENE_FILL_END\n\nSCENE_TARGET_START {} SCENE_TARGET_END (goes).\n\nAFTER_SCENE_START {} AFTER_SCENE_END\n",
        fill_words(310),
        fill_words(8),
        fill_words(20),
    );
    let pdf = publish_pdf(root.path(), &manuscript, |_| {});
    let pages = pdf_pages_lines(&pdf);
    assert_single_line_extension_geometry(&pages);

    let scene_page = page_index_containing(&pages, "SCENE_FILL_START");
    let target_page = page_index_containing(&pages, "SCENE_TARGET_START");
    let target_end_page = page_index_containing(&pages, "SCENE_TARGET_END");
    assert_eq!(
        target_page, scene_page,
        "the safe scene-bound paragraph must stay on the scene page: {pages:#?}"
    );
    assert_eq!(
        target_end_page, scene_page,
        "both lines of the safe scene-bound paragraph must stay whole: {pages:#?}"
    );
    let scene_body = body_lines(&pages[scene_page]);
    assert_eq!(
        scene_body.first().unwrap().text,
        "❦",
        "the scene-break page starts with the ornament: {pages:#?}"
    );
    assert_eq!(
        scene_body.len(),
        30,
        "the safe scene bound holds the ornament plus 27 filler lines and the two-line paragraph: {pages:#?}"
    );
    let fill_end_index = scene_body
        .iter()
        .position(|line| line.text.contains("SCENE_FILL_END"))
        .unwrap();
    let paragraph_lines = &scene_body[fill_end_index + 1..];
    assert_eq!(
        paragraph_lines.len(),
        2,
        "the two-line paragraph must stay whole on the safe scene page: {pages:#?}"
    );
    assert!(paragraph_lines[0].text.contains("SCENE_TARGET_START"));
    assert!(paragraph_lines[1].text.contains("SCENE_TARGET_END (goes)."));
    let footer = page_number_line(&pages[scene_page]).expect("page number");
    assert!(
        paragraph_lines.iter().all(|line| line.y_max < footer.y_min),
        "the safe scene page must stay clear of the page number: {pages:#?}"
    );
    assert_eq!(
        page_index_containing(&pages, "AFTER_SCENE_START"),
        scene_page + 1,
        "the following paragraph starts on the next page: {pages:#?}"
    );
}

#[test]
fn scene_break_page_unsafe_bound_blocks_extension_and_moves_paragraph_whole() {
    let root = TempDir::new().unwrap();
    let manuscript = format!(
        "## Chapter 1\n\nOpening line.\n\n{RAW_CLEAR}\n\\#\n\nSCENE_FILL_START {} SCENE_FILL_END\n\nSCENE_TARGET_START {} SCENE_TARGET_END (goes).\n\nAFTER_SCENE_START {} AFTER_SCENE_END\n",
        fill_words(320),
        fill_words(8),
        fill_words(20),
    );
    let pdf = publish_pdf(root.path(), &manuscript, |_| {});
    let pages = pdf_pages_lines(&pdf);
    assert_single_line_extension_geometry(&pages);

    let scene_page = page_index_containing(&pages, "SCENE_FILL_START");
    let scene_body = body_lines(&pages[scene_page]);
    assert_eq!(scene_body.first().unwrap().text, "❦");
    assert_eq!(
        scene_body.len(),
        29,
        "the unsafe scene page keeps only the ornament plus 28 filler lines: {pages:#?}"
    );
    assert!(
        !pages[scene_page]
            .iter()
            .any(|line| line.text.contains("SCENE_TARGET")),
        "a scene page whose extension would violate footer clearance must not extend: {pages:#?}"
    );
    let footer = page_number_line(&pages[scene_page]).expect("page number");
    assert!(
        scene_body.last().unwrap().y_max < footer.y_min,
        "the blocked scene page must stay above the page number: {pages:#?}"
    );

    let target_page = page_index_containing(&pages, "SCENE_TARGET_START");
    let target_end_page = page_index_containing(&pages, "SCENE_TARGET_END");
    assert_eq!(
        target_page,
        scene_page + 1,
        "the blocked two-line paragraph moves to the next page: {pages:#?}"
    );
    assert_eq!(
        target_end_page, target_page,
        "the blocked two-line paragraph stays whole on the next page: {pages:#?}"
    );
    let target_body = body_lines(&pages[target_page]);
    assert!(target_body[0].text.contains("SCENE_TARGET_START"));
    assert!(target_body[1].text.contains("SCENE_TARGET_END (goes)."));
    assert!(
        pages[target_page]
            .iter()
            .any(|line| line.text.contains("AFTER_SCENE_START")),
        "following content continues after the moved paragraph: {pages:#?}"
    );
}
