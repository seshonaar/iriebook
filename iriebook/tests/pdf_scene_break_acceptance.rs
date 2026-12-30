//! Real-PDF acceptance that scene breaks stay with the following paragraph.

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

fn fill(repeats: usize) -> String {
    FILLER_WORDS.repeat(repeats).trim().to_string()
}

fn write_book(root: &Path, manuscript: &str) -> PathBuf {
    let workspace = root.join("workspace");
    let book_dir = workspace.join("book");
    fs::create_dir_all(&book_dir).unwrap();
    let book = book_dir.join("book.md");
    fs::write(&book, manuscript).unwrap();
    fs::write(
        book_dir.join("metadata.yaml"),
        "---\ntitle: \"Synthetic Scene Break Book\"\nauthor: \"Synthetic Author\"\nlanguage: en\n---\n",
    )
    .unwrap();
    write_profile(&book);
    book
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

#[test]
fn scene_breaks_stay_with_following_paragraph_for_default_and_custom_ornaments() {
    let cases = [
        ("default", "\\#", "❦", "<div class='scene-break'></div>"),
        (
            "custom",
            "\\#***#",
            "***",
            "<div class='scene-break custom-scene-break'>***</div>",
        ),
    ];

    for (label, marker, ornament, html_markup) in cases {
        let root = TempDir::new().unwrap();
        let manuscript = format!(
            "## Chapter 1\n\nFILLER_START {} FILLER_END\n\n{}\n\nOPENING {} OPENING_END\n\n{}\n\nENOUGH_OPENING {} ENOUGH_END\n",
            fill(9),
            marker,
            fill(8),
            marker,
            fill(2),
        );
        let book = write_book(root.path(), &manuscript);
        let pdf = publish_pdf(&book);
        let fixed = fs::read_to_string(root.path().join("workspace/book/irie/fixed.md")).unwrap();
        assert_eq!(
            fixed.matches(html_markup).count(),
            2,
            "{label}: fixed HTML scene-break markup should be unchanged: {fixed}"
        );
        let pages = pdf_pages_lines(&pdf);
        let is_body_line = |line: &PdfLine| {
            !line.text.is_empty() && !line.text.chars().all(|c| c.is_ascii_digit())
        };
        let occurrences: Vec<(usize, usize)> = pages
            .iter()
            .enumerate()
            .flat_map(|(page_index, lines)| {
                lines
                    .iter()
                    .enumerate()
                    .filter(|(_, line)| line.text == ornament)
                    .map(move |(line_index, _)| (page_index, line_index))
            })
            .collect();
        assert_eq!(
            occurrences.len(),
            2,
            "{label}: expected two {ornament:?} scene-break ornaments in PDF pages: {pages:#?}"
        );

        let (first_page_index, first_line_index) = occurrences[0];
        let first_page = &pages[first_page_index];
        let first_body = first_page
            .iter()
            .find(|line| is_body_line(line))
            .unwrap_or_else(|| panic!("{label}: ornament page has no body lines: {pages:#?}"));
        assert_eq!(
            first_body.text, ornament,
            "{label}: scene break should start the next page after a page break: {pages:#?}"
        );
        let first_ornament = &first_page[first_line_index];
        assert!(
            first_ornament.y_min < 80.0,
            "{label}: scene break should sit near the top of the next page, got yMin {:.3}pt: {pages:#?}",
            first_ornament.y_min
        );
        let filler_end_page = pages
            .iter()
            .position(|lines| lines.iter().any(|line| line.text.contains("FILLER_END")))
            .unwrap_or_else(|| panic!("{label}: missing FILLER_END line"));
        assert!(
            filler_end_page < first_page_index,
            "{label}: page should break before the scene break when remaining space cannot hold the ornament and three lines; filler page {filler_end_page}, ornament page {first_page_index}: {pages:#?}"
        );

        let first_following: Vec<&PdfLine> = first_page[first_line_index + 1..]
            .iter()
            .filter(|line| is_body_line(line))
            .collect();
        assert!(
            first_following.len() >= 3,
            "{label}: ornament should stay with at least three lines of the next paragraph, found {} line(s): {pages:#?}",
            first_following.len()
        );
        assert!(
            first_following[0].text.contains("OPENING"),
            "{label}: first line after the ornament should be the following paragraph: {pages:#?}"
        );
        let opening_lines_on_page = first_following
            .iter()
            .take_while(|line| line.text != ornament && !line.text.contains("ENOUGH_OPENING"))
            .count();
        assert!(
            opening_lines_on_page >= 3,
            "{label}: ornament should keep at least three lines of the following paragraph on its page, got {opening_lines_on_page}: {pages:#?}"
        );

        let (second_page_index, second_line_index) = occurrences[1];
        let second_page = &pages[second_page_index];
        assert!(
            second_page
                .iter()
                .take(second_line_index)
                .any(|line| line.text.contains("OPENING_END")),
            "{label}: scene break with enough remaining space should stay on the same page as the preceding paragraph: {pages:#?}"
        );
        let second_following: Vec<&PdfLine> = second_page[second_line_index + 1..]
            .iter()
            .filter(|line| is_body_line(line))
            .collect();
        assert!(
            second_following.len() >= 3,
            "{label}: scene break with enough space should stay with at least three lines of the following paragraph, found {}: {pages:#?}",
            second_following.len()
        );
        assert!(
            second_following[0].text.contains("ENOUGH_OPENING"),
            "{label}: first line after the enough-space ornament should be the following paragraph: {pages:#?}"
        );
        assert!(
            second_following
                .iter()
                .any(|line| line.text.contains("ENOUGH_END")),
            "{label}: enough-space ornament should remain with the following paragraph: {pages:#?}"
        );

        println!(
            "{label} scene break: ornament page={} yMin={:.3}pt opening_lines_kept={} enough_space_page={} enough_space_lines={}",
            first_page_index + 1,
            first_ornament.y_min,
            opening_lines_on_page,
            second_page_index + 1,
            second_following.len()
        );
    }
}
