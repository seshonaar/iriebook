//! Real-Publication/PDF acceptance for the bounded emergency page line.
//!
//! Exercises the measured one-line page extension, the single-extension
//! geometry limit, full-page extension only before structural boundaries
//! (document end, chapter heading, scene break, content-image page clear),
//! chapter-opening and scene-break page exclusion with keep-with-previous
//! fallback, consecutive one-line paragraphs, and an unfilled club gap.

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
fn measured_emergency_line_fits_one_line_overflow_without_overlapping_page_number() {
    let root = TempDir::new().unwrap();
    let manuscript = format!(
        "## Chapter 1\n\nOpening line.\n\n{RAW_CLEAR}\nFILL_ONE_START {} FILL_ONE_END\n\nTWO_LINE_START {} TWO_LINE_END (goes).\n\nAFTER_LONG_START {} AFTER_LONG_END\n",
        fill_words(350),
        fill_words(8),
        fill_words(30),
    );
    let pdf = publish_pdf(root.path(), &manuscript, |_| {});
    let pages = pdf_pages_lines(&pdf);
    assert_single_line_extension_geometry(&pages);

    let fill_end_page = page_index_containing(&pages, "FILL_ONE_END");
    let target_page = page_index_containing(&pages, "TWO_LINE_START");
    assert_eq!(
        target_page, fill_end_page,
        "a two-line paragraph that overflows a 30-line page by one line must fit completely via the emergency line: {pages:#?}"
    );
    let target_lines = body_lines(&pages[target_page]);
    assert_eq!(
        target_lines.len(),
        32,
        "30 filler lines plus the two-line paragraph fit on the single extended page: {pages:#?}"
    );
    let fill_end_index = target_lines
        .iter()
        .position(|line| line.text.contains("FILL_ONE_END"))
        .unwrap();
    let paragraph_lines = &target_lines[fill_end_index + 1..];
    assert_eq!(
        paragraph_lines.len(),
        2,
        "the overflowing paragraph must keep both lines on the extended page: {pages:#?}"
    );
    assert!(paragraph_lines[0].text.contains("TWO_LINE_START"));
    assert!(paragraph_lines[1].text.contains("TWO_LINE_END (goes)."));

    let footer = page_number_line(&pages[target_page]).expect("page number");
    assert!(
        paragraph_lines.iter().all(|line| line.y_max < footer.y_min),
        "the emergency line must stay above the page number: {pages:#?}"
    );

    let after_page = page_index_containing(&pages, "AFTER_LONG_START");
    assert_eq!(
        after_page,
        target_page + 1,
        "the following long paragraph must start on the next page after the extended page: {pages:#?}"
    );
    assert!(
        !pages[target_page]
            .iter()
            .any(|line| line.text.contains("AFTER_LONG_START")),
        "the following paragraph must not join the extended page: {pages:#?}"
    );
}

#[test]
fn second_emergency_line_is_never_added_to_an_extended_page() {
    let root = TempDir::new().unwrap();
    let manuscript = format!(
        "## Chapter 1\n\nOpening line.\n\n{RAW_CLEAR}\nFILL_ONE_START {} FILL_ONE_END\n\nTWO_LINE_START {} TWO_LINE_END (goes).\n\nSECOND_SHORT_LINE goes.\n",
        fill_words(350),
        fill_words(8),
    );
    let pdf = publish_pdf(root.path(), &manuscript, |_| {});
    let pages = pdf_pages_lines(&pdf);
    assert_single_line_extension_geometry(&pages);

    let fill_end_page = page_index_containing(&pages, "FILL_ONE_END");
    let target_page = page_index_containing(&pages, "TWO_LINE_START");
    let second_page = page_index_containing(&pages, "SECOND_SHORT_LINE");
    assert_eq!(
        target_page, second_page,
        "the final one-line paragraph should stay with the preceding paragraph instead of stranding alone: {pages:#?}"
    );
    let target_lines = body_lines(&pages[target_page]);
    assert_eq!(
        target_lines.len(),
        3,
        "the preceding two-line paragraph and final one-liner move together: {pages:#?}"
    );
    assert!(target_lines[0].text.contains("TWO_LINE_START"));
    assert!(target_lines[1].text.contains("TWO_LINE_END (goes)."));
    assert!(target_lines[2].text.contains("SECOND_SHORT_LINE goes."));
    let fill_body = body_lines(&pages[fill_end_page]);
    assert_eq!(
        fill_body.len(),
        30,
        "the first page must not receive a second emergency line beyond the single allowed extension: {pages:#?}"
    );
    assert!(fill_body.last().unwrap().text.contains("FILL_ONE_END"));
}

#[test]
fn full_page_extension_applies_only_before_document_end_chapter_and_scene_break() {
    let target = "BOUNDARY_TARGET (goes).";
    let cases = [
        (
            "document end",
            format!(
                "## Chapter 1\n\nOpening line.\n\n{RAW_CLEAR}\nFILL_START {} FILL_END\n\n{target}\n",
                fill_words(360)
            ),
            None,
        ),
        (
            "chapter heading",
            format!(
                "## Chapter 1\n\nOpening line.\n\n{RAW_CLEAR}\nFILL_START {} FILL_END\n\n{target}\n\n## Chapter 2\n\nChapter two body.\n",
                fill_words(360)
            ),
            Some(("CHAPTER 2", "Chapter two body.")),
        ),
        (
            "scene break",
            format!(
                "## Chapter 1\n\nOpening line.\n\n{RAW_CLEAR}\nFILL_START {} FILL_END\n\n{target}\n\n\\#\n\nAfter scene body.\n",
                fill_words(360)
            ),
            Some(("❦", "After scene body.")),
        ),
    ];

    for (label, manuscript, expected_later_marker) in cases {
        let root = TempDir::new().unwrap();
        let pdf = publish_pdf(root.path(), &manuscript, |_| {});
        let pages = pdf_pages_lines(&pdf);
        assert_single_line_extension_geometry(&pages);

        let fill_end_page = page_index_containing(&pages, "FILL_END");
        let target_page = page_index_containing(&pages, "BOUNDARY_TARGET");
        assert_eq!(
            target_page, fill_end_page,
            "{label}: the last one-line paragraph before the boundary must use the full-page emergency line: {pages:#?}"
        );
        let target_lines = body_lines(&pages[target_page]);
        assert_eq!(
            target_lines.len(),
            32,
            "{label}: the already-full page extends by exactly one line: {pages:#?}"
        );
        let last = target_lines.last().unwrap();
        assert!(
            last.text.contains("BOUNDARY_TARGET (goes)."),
            "{label}: the target one-line paragraph is the extended last line: {pages:#?}"
        );
        let footer = page_number_line(&pages[target_page]).expect("page number");
        assert!(
            last.y_max < footer.y_min,
            "{label}: extended line overlaps the page number: {pages:#?}"
        );

        match expected_later_marker {
            None => assert_eq!(
                pages.len(),
                target_page + 1,
                "{label}: document-end paragraph leaves no trailing page: {pages:#?}"
            ),
            Some((marker, body_marker)) => {
                let later_page = page_index_containing(&pages, marker);
                assert!(
                    later_page > target_page,
                    "{label}: boundary content must start after the target page: {pages:#?}"
                );
                assert!(
                    pages[later_page]
                        .iter()
                        .any(|line| line.text.contains(body_marker)),
                    "{label}: following body must render on the boundary page: {pages:#?}"
                );
            }
        }
    }
}

#[test]
fn full_page_extension_applies_before_content_image_page_clear() {
    let root = TempDir::new().unwrap();
    let manuscript = format!(
        "## Chapter 1\n\nOpening line.\n\n{RAW_CLEAR}\nFILL_START {} FILL_END\n\nBOUNDARY_TARGET (goes).\n\n## Chapter 2\n\nChapter two body.\n",
        fill_words(360)
    );
    let pdf = publish_pdf(root.path(), &manuscript, |book_dir| {
        let images = book_dir.join("images");
        fs::create_dir_all(&images).unwrap();
        RgbImage::from_pixel(160, 100, Rgb([40, 180, 80]))
            .save(images.join("before.png"))
            .unwrap();
        fs::write(
            book_dir.join("content-images.yaml"),
            "version: 1\nimages:\n  images/before.png:\n    description: Before chapter two\n    width: 50%\n    page_break: true\n    page_container: printable-area\n    placement:\n      slot: before-chapter\n      chapter: 2\n      title: Chapter 2\n",
        )
        .unwrap();
    });
    let pages = pdf_pages_lines(&pdf);
    assert_single_line_extension_geometry(&pages);

    let fill_end_page = page_index_containing(&pages, "FILL_END");
    let target_page = page_index_containing(&pages, "BOUNDARY_TARGET");
    assert_eq!(
        target_page, fill_end_page,
        "the last one-line paragraph before a content-image page clear must use the full-page emergency line: {pages:#?}"
    );
    let target_lines = body_lines(&pages[target_page]);
    assert_eq!(
        target_lines.len(),
        32,
        "content-image page clear extends the full page by exactly one line: {pages:#?}"
    );
    assert!(
        target_lines
            .last()
            .unwrap()
            .text
            .contains("BOUNDARY_TARGET (goes)."),
        "target paragraph must be the extended last line: {pages:#?}"
    );

    let caption_page = page_index_containing(&pages, "Before chapter two");
    let chapter_page = page_index_containing(&pages, "CHAPTER 2");
    assert!(
        caption_page > target_page && chapter_page > caption_page,
        "the content-image clear must move the slot caption and following chapter after the extended page: {pages:#?}"
    );
    assert!(
        pages[chapter_page]
            .iter()
            .any(|line| line.text.contains("Chapter two body.")),
        "chapter two body must render after the content-image slot: {pages:#?}"
    );
}

#[test]
fn consecutive_one_line_paragraphs_are_not_partially_split() {
    let root = TempDir::new().unwrap();
    let manuscript = format!(
        "## Chapter 1\n\nOpening line.\n\n{RAW_CLEAR}\nFILL_START {} FILL_END\n\nFIRST_SHORT_LINE goes.\n\nSECOND_SHORT_LINE stays.\n",
        fill_words(360)
    );
    let pdf = publish_pdf(root.path(), &manuscript, |_| {});
    let pages = pdf_pages_lines(&pdf);
    assert_single_line_extension_geometry(&pages);

    let fill_end_page = page_index_containing(&pages, "FILL_END");
    let first_page = page_index_containing(&pages, "FIRST_SHORT_LINE");
    let second_page = page_index_containing(&pages, "SECOND_SHORT_LINE");
    assert_eq!(
        first_page, second_page,
        "consecutive one-line paragraphs must stay together on the next page: {pages:#?}"
    );
    assert_eq!(
        first_page,
        fill_end_page + 1,
        "the full page stays full and both one-line paragraphs use the next page: {pages:#?}"
    );
    let fill_body = body_lines(&pages[fill_end_page]);
    assert_eq!(
        fill_body.len(),
        31,
        "the full page keeps its normal 31 lines without an emergency extension: {pages:#?}"
    );
    assert!(
        fill_body.last().unwrap().text.contains("FILL_END"),
        "filler fills through the normal last line: {pages:#?}"
    );
    assert!(
        !pages[fill_end_page]
            .iter()
            .any(|line| line.text.contains("SHORT_LINE"))
    );

    let next_body = body_lines(&pages[first_page]);
    assert_eq!(
        next_body.len(),
        2,
        "only the two consecutive one-line paragraphs appear on the next page, not one split off: {pages:#?}"
    );
    assert!(next_body[0].text.contains("FIRST_SHORT_LINE goes."));
    assert!(next_body[1].text.contains("SECOND_SHORT_LINE stays."));
    assert!(
        next_body[0].y_min < 80.0,
        "the pair starts at the top of the next page: {pages:#?}"
    );
}

#[test]
fn club_gap_before_long_paragraph_stays_unfilled() {
    let root = TempDir::new().unwrap();
    let manuscript = format!(
        "## Chapter 1\n\nOpening line.\n\n{RAW_CLEAR}\nFILL_START {} FILL_END\n\nCLUB_LONG_START {} CLUB_LONG_END\n",
        fill_words(350),
        fill_words(30)
    );
    let pdf = publish_pdf(root.path(), &manuscript, |_| {});
    let pages = pdf_pages_lines(&pdf);
    assert_single_line_extension_geometry(&pages);

    let fill_end_page = page_index_containing(&pages, "FILL_END");
    let long_page = page_index_containing(&pages, "CLUB_LONG_START");
    assert_eq!(
        long_page,
        fill_end_page + 1,
        "a multi-line paragraph whose shortage exceeds one line must move to the next page: {pages:#?}"
    );
    let fill_body = body_lines(&pages[fill_end_page]);
    assert_eq!(
        fill_body.len(),
        30,
        "the page keeps its one-line club gap instead of extending: {pages:#?}"
    );
    assert!(
        fill_body.last().unwrap().text.contains("FILL_END"),
        "filler ends at the 30-line mark before the unfilled gap: {pages:#?}"
    );
    assert!(
        !pages[fill_end_page]
            .iter()
            .any(|line| line.text.contains("CLUB_LONG"))
    );
    let long_body = body_lines(&pages[long_page]);
    assert!(
        long_body.len() >= 3
            && long_body
                .iter()
                .any(|line| line.text.contains("CLUB_LONG_END")),
        "the long paragraph should render completely on the next page: {pages:#?}"
    );
}

#[test]
fn chapter_opening_page_is_never_extended_and_final_one_line_keeps_with_preceding_text() {
    let root = TempDir::new().unwrap();
    let manuscript = format!(
        "## Chapter 1\n\nCH_FILL_START {} CH_FILL_END\n\nCH_PAGE_TARGET (goes).\n",
        fill_words(248)
    );
    let pdf = publish_pdf(root.path(), &manuscript, |_| {});
    let pages = pdf_pages_lines(&pdf);
    assert_single_line_extension_geometry(&pages);

    let chapter_page = page_index_containing(&pages, "CH_FILL_START");
    let target_page = page_index_containing(&pages, "CH_PAGE_TARGET");
    assert_eq!(
        target_page,
        chapter_page + 1,
        "a chapter-opening page must not be extended for the final one-line paragraph: {pages:#?}"
    );
    let chapter_body = body_lines(&pages[chapter_page]);
    assert_eq!(
        chapter_body.first().unwrap().text,
        "CHAPTER 1",
        "test starts on the chapter-opening page: {pages:#?}"
    );
    assert!(
        chapter_body.len() <= 23,
        "chapter-opening body exceeds the normal heading-plus-22-line page: {pages:#?}"
    );
    let chapter_last = chapter_body.last().unwrap();
    assert!(
        chapter_last.y_min <= 537.52,
        "chapter-opening page received an emergency line below the normal chapter page limit at y={:.2}: {pages:#?}",
        chapter_last.y_min
    );

    let target_body = body_lines(&pages[target_page]);
    let target_index = target_body
        .iter()
        .position(|line| line.text.contains("CH_PAGE_TARGET (goes)."))
        .unwrap();
    assert_eq!(
        target_body.len(),
        target_index + 1,
        "target one-liner is the last line of the following page: {pages:#?}"
    );
    let preceding = &target_body[..target_index];
    assert!(
        preceding.len() >= 2,
        "final one-line paragraph must be kept with preceding text, found {} line(s): {pages:#?}",
        preceding.len()
    );
    assert!(
        preceding
            .iter()
            .any(|line| line.text.contains("CH_FILL_END")),
        "preceding kept lines include the end of the chapter filler paragraph: {pages:#?}"
    );
}

#[test]
fn scene_break_page_is_never_extended_and_final_one_line_keeps_with_preceding_text() {
    let root = TempDir::new().unwrap();
    let manuscript = format!(
        "## Chapter 1\n\nOpening line.\n\n{RAW_CLEAR}\n\\#\n\nSCENE_FILL_START {} SCENE_FILL_END\n\nSCENE_PAGE_TARGET (goes).\n",
        fill_words(340)
    );
    let pdf = publish_pdf(root.path(), &manuscript, |_| {});
    let pages = pdf_pages_lines(&pdf);
    assert_single_line_extension_geometry(&pages);

    let scene_page = page_index_containing(&pages, "SCENE_FILL_START");
    let target_page = page_index_containing(&pages, "SCENE_PAGE_TARGET");
    assert_eq!(
        target_page,
        scene_page + 1,
        "a scene-break page must not be extended for the final one-line paragraph: {pages:#?}"
    );
    let scene_body = body_lines(&pages[scene_page]);
    assert_eq!(
        scene_body.first().unwrap().text,
        "❦",
        "test starts on the scene-break page ornament: {pages:#?}"
    );
    assert!(
        scene_body.len() <= 30,
        "scene-break page exceeds its normal ornament plus 29 text lines: {pages:#?}"
    );
    let scene_last = scene_body.last().unwrap();
    assert!(
        scene_last.y_min <= 548.81,
        "scene-break page received an emergency line below the normal last text line at y={:.2}: {pages:#?}",
        scene_last.y_min
    );

    let target_body = body_lines(&pages[target_page]);
    let target_index = target_body
        .iter()
        .position(|line| line.text.contains("SCENE_PAGE_TARGET (goes)."))
        .unwrap();
    assert_eq!(
        target_body.len(),
        target_index + 1,
        "target one-liner is the last line of the following page: {pages:#?}"
    );
    let preceding = &target_body[..target_index];
    assert!(
        preceding.len() >= 2,
        "scene-page one-line fallback must keep preceding text, found {} line(s): {pages:#?}",
        preceding.len()
    );
    assert!(
        preceding
            .iter()
            .any(|line| line.text.contains("SCENE_FILL_END")),
        "preceding kept lines include the end of the scene filler paragraph: {pages:#?}"
    );
}

#[test]
fn full_page_final_one_line_without_descenders_uses_tex_interline_glue() {
    let root = TempDir::new().unwrap();
    let manuscript = format!(
        "## Chapter 1\n\nOpening line.\n\n{RAW_CLEAR}\nFILL_START {} FILL_END\n\nPLAIN FINAL LINE.\n",
        fill_words(360)
    );
    let pdf = publish_pdf(root.path(), &manuscript, |_| {});
    let pages = pdf_pages_lines(&pdf);
    assert_single_line_extension_geometry(&pages);

    let fill_page = page_index_containing(&pages, "FILL_END");
    let target_page = page_index_containing(&pages, "PLAIN FINAL LINE.");
    assert_eq!(
        target_page, fill_page,
        "an uppercase final one-line paragraph without descenders must still use the measured emergency line: {pages:#?}"
    );
    let body = body_lines(&pages[target_page]);
    assert_eq!(
        body.len(),
        32,
        "the full 31-line page absorbs the final one-liner as its 32nd body line: {pages:#?}"
    );
    assert!(body[30].text.contains("FILL_END"));
    assert!(body[31].text.contains("PLAIN FINAL LINE."));
    let footer = page_number_line(&pages[target_page]).expect("page number");
    assert!(
        body[31].y_max < footer.y_min,
        "the absorbed uppercase line must stay above the page number: {pages:#?}"
    );
}

#[test]
fn bookbite_five_line_paragraph_stays_whole_at_page_boundary() {
    let root = TempDir::new().unwrap();
    let xheight_text = std::iter::repeat_n("omega", 42)
        .collect::<Vec<_>>()
        .join(" ");
    let manuscript = format!(
        "## Chapter 1\n\nOpening line.\n\n{RAW_CLEAR}\nFILL_START {} FILL_END\n\nxmxms {xheight_text} xmxme\n\nAFTER_X_START {} AFTER_X_END\n",
        fill_words(330),
        fill_words(20),
    );
    let pdf = publish_pdf_with_profile(root.path(), PdfPageProfile::Bookbite, &manuscript, |_| {});
    let pages = pdf_pages_lines(&pdf);
    assert_single_line_extension_geometry(&pages);

    let fill_page = page_index_containing(&pages, "FILL_END");
    let target_page = page_index_containing(&pages, "xmxms");
    let end_page = page_index_containing(&pages, "xmxme");
    assert_eq!(
        target_page, fill_page,
        "the five-line Bookbite boundary paragraph must start on the filler page: {pages:#?}"
    );
    assert_eq!(
        end_page, fill_page,
        "the five-line Bookbite boundary paragraph must stay whole on the extended page (no 3+2 split): {pages:#?}"
    );
    let body = body_lines(&pages[fill_page]);
    assert_eq!(
        body.len(),
        31,
        "26 filler lines plus the five-line paragraph fill the extended 31-line Bookbite page: {pages:#?}"
    );
    let footer = page_number_line(&pages[fill_page]).expect("page number");
    assert!(
        footer.y_min < 565.0,
        "expected Bookbite A5 page-number footer near 560.46pt, got {:.2}pt: {pages:#?}",
        footer.y_min
    );
    let fill_end_index = body
        .iter()
        .position(|line| line.text.contains("FILL_END"))
        .unwrap();
    let paragraph_lines = &body[fill_end_index + 1..];
    assert_eq!(
        paragraph_lines.len(),
        5,
        "the five-line paragraph must keep all five lines on the extended page: {pages:#?}"
    );
    assert!(paragraph_lines[0].text.contains("xmxms"));
    assert!(paragraph_lines[4].text.contains("xmxme"));
    assert!(
        paragraph_lines.iter().all(|line| line.y_max < footer.y_min),
        "the five-line paragraph must stay above the Bookbite page number: {pages:#?}"
    );
    let after_page = page_index_containing(&pages, "AFTER_X_START");
    assert_eq!(
        after_page,
        fill_page + 1,
        "the following paragraph must start on the next page: {pages:#?}"
    );
    assert!(
        !pages[fill_page]
            .iter()
            .any(|line| line.text.contains("AFTER_X")),
        "the following paragraph must not join the extended page: {pages:#?}"
    );
}
