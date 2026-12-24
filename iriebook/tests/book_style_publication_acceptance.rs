//! Real EPUB/PDF publication acceptance for per-book style options.

use iriebook::engines::{
    analysis::word_analyzer::WordAnalyzer,
    text_processing::{
        markdown_transform::MarkdownTransformer, quote_fixer::QuoteFixer,
        whitespace_trimmer::WhitespaceTrimmer, word_replacement::WordReplacer,
    },
    traits::PreviousBooksOutcome,
    validation::validator::Validator,
};
use iriebook::managers::ebook_publication::{EbookPublicationManager, PublishArgs};
use iriebook::resource_access::pandoc::PandocConverter;
use iriebook::resource_access::translation_store::TranslationStore;
use iriebook::resource_access::{
    archive::ZipArchiver, calibre::CalibreConverter, git::GitClient, publication_context,
    series_catalog::WorkspaceSeriesCandidateProvider,
};
use iriebook::utilities::types::PublicationOptions;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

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

fn register_earlier_book(root: &Path) {
    let previous = root.join("earlier");
    fs::create_dir_all(&previous).unwrap();
    fs::write(
        previous.join("metadata.yaml"),
        "---\ntitle: Earlier Volume\nauthor: Synthetic Author\nbelongs-to-collection: Synthetic Saga\ngroup-position: 1\nlanguage: ro-RO\n---\n",
    )
    .unwrap();
    let previous_book = previous.join("book.md");
    fs::write(&previous_book, "# Earlier Volume\n\nEarlier prose.\n").unwrap();
    TranslationStore::initialize_source(&previous_book).unwrap();
}

fn write_current_book(root: &Path, metadata: &str, manuscript: &str) -> PathBuf {
    let current = root.join("current");
    fs::create_dir_all(&current).unwrap();
    fs::write(current.join("metadata.yaml"), metadata).unwrap();
    let book = current.join("book.md");
    fs::write(&book, manuscript).unwrap();
    TranslationStore::initialize_source(&book).unwrap();
    book
}

fn publish(
    root: &Path,
    book: &Path,
    epub: bool,
    pdf: bool,
) -> iriebook::managers::ebook_publication::PublicationResult {
    let options = PublicationOptions {
        embed_cover: false,
        epub,
        pdf,
        azw3: false,
        ..Default::default()
    };
    let context = publication_context::for_book(book, options).unwrap();
    let result = manager(root.to_path_buf())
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
    result
}

fn read_epub(epub: &Path) -> Vec<(String, String)> {
    let file = fs::File::open(epub).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().to_string();
        if name.ends_with(".xhtml") || name.ends_with(".html") || name.ends_with(".opf") {
            let mut content = String::new();
            entry.read_to_string(&mut content).unwrap();
            entries.push((name, content));
        }
    }
    entries
}

fn epub_text_documents(entries: &[(String, String)]) -> Vec<&(String, String)> {
    entries
        .iter()
        .filter(|(name, _)| name.starts_with("EPUB/text/"))
        .collect()
}

fn pdf_pages(pdf: &Path) -> Vec<String> {
    let document = lopdf::Document::load(pdf).unwrap();
    let mut numbers: Vec<u32> = document.get_pages().keys().copied().collect();
    numbers.sort_unstable();
    numbers
        .iter()
        .map(|page| document.extract_text(&[*page]).unwrap())
        .collect()
}

const STYLED_MANUSCRIPT: &str = "\
## Chapter 1

line one
line two
line three
line four
line five
line six
line seven
line eight
line nine
line ten

line eleven
line twelve
line thirteen
line fourteen
line fifteen
line sixteen
line seventeen
line eighteen
line nineteen
line twenty

\\#
After the bare marker.

\\#***#
After the explicit custom break.
";

#[test]
fn custom_star_scene_break_and_previous_books_heading_reach_real_epub_and_pdf() {
    let root = TempDir::new().unwrap();
    register_earlier_book(root.path());
    let book = write_current_book(
        root.path(),
        "---\ntitle: Synthetic Volume\nauthor: Synthetic Author\nbelongs-to-collection: Synthetic Saga\ngroup-position: 3\nlanguage: ro-RO\ntitle-page-series-star: \"★\"\nscene-break: \"✽\"\nprevious-books-heading: \"Volumele anterioare\"\n---\n",
        STYLED_MANUSCRIPT,
    );

    let result = publish(root.path(), &book, true, true);
    assert!(matches!(
        result.previous_books,
        PreviousBooksOutcome::Rendered(_)
    ));

    let fixed = fs::read_to_string(root.path().join("current/irie/fixed.md")).unwrap();
    assert_eq!(
        fixed
            .matches("<div class='scene-break custom-scene-break'>✽</div>")
            .count(),
        2,
        "{fixed}"
    );
    assert_eq!(
        fixed
            .matches("<div class='scene-break custom-scene-break'>***</div>")
            .count(),
        1,
        "{fixed}"
    );
    assert!(
        !fixed.contains("<div class='scene-break'></div>"),
        "{fixed}"
    );

    let epub = result.epub_output_path.expect("expected EPUB");
    let entries = read_epub(&epub);
    let docs = epub_text_documents(&entries);

    let title_page = docs
        .iter()
        .find(|(_, content)| content.contains("titlepage-top-stars"))
        .expect("EPUB title page with stars");
    assert!(title_page.1.contains("★ ★ ★"), "{}", title_page.1);
    assert!(!title_page.1.contains("✦"), "{}", title_page.1);

    let previous_books = docs
        .iter()
        .find(|(_, content)| content.contains("Volumele anterioare"))
        .expect("EPUB previous-books page");
    assert!(
        previous_books.1.contains("Earlier Volume"),
        "{}",
        previous_books.1
    );
    assert!(
        !previous_books.1.contains("Cărțile anterioare"),
        "{}",
        previous_books.1
    );

    let chapter = docs
        .iter()
        .find(|(_, content)| {
            content.contains("line one") && content.contains("After the bare marker.")
        })
        .expect("EPUB chapter document");
    assert!(chapter.1.contains("custom-scene-break"), "{}", chapter.1);
    assert_eq!(chapter.1.matches("✽").count(), 2, "{}", chapter.1);
    assert_eq!(chapter.1.matches("***").count(), 1, "{}", chapter.1);

    let pdf = result.pdf_output_path.expect("expected PDF");
    let pages = pdf_pages(&pdf);
    let all_pdf = pages.join("\n");
    let title_pdf = pages
        .iter()
        .find(|text| text.contains("SYNTHETIC VOLUME") || text.contains("Synthetic Volume"))
        .expect("PDF title page");
    assert!(title_pdf.contains("★ ★ ★"), "{title_pdf}");
    assert!(!title_pdf.contains("✦"), "{title_pdf}");

    let previous_pdf = pages
        .iter()
        .find(|text| text.contains("Volumele anterioare"))
        .expect("PDF previous-books page");
    assert!(previous_pdf.contains("Earlier Volume"), "{previous_pdf}");
    assert!(
        !previous_pdf.contains("Cărțile anterioare"),
        "{previous_pdf}"
    );

    assert_eq!(all_pdf.matches("✽").count(), 2, "{all_pdf}");
    assert_eq!(all_pdf.matches("***").count(), 1, "{all_pdf}");
}

#[test]
fn disabled_previous_books_skips_the_section_even_when_earlier_series_books_exist() {
    let root = TempDir::new().unwrap();
    register_earlier_book(root.path());
    let book = write_current_book(
        root.path(),
        "---\ntitle: Synthetic Second Volume\nauthor: Synthetic Author\nbelongs-to-collection: Synthetic Saga\ngroup-position: 2\nlanguage: ro-RO\nprevious-books-enabled: false\n---\n",
        "## Chapter 1\n\nOnly the current manuscript.\n",
    );

    let result = publish(root.path(), &book, true, true);
    assert_eq!(result.previous_books, PreviousBooksOutcome::NotNeeded);

    let fixed = fs::read_to_string(root.path().join("current/irie/fixed.md")).unwrap();
    assert!(!fixed.contains("Earlier Volume"), "{fixed}");
    assert!(!fixed.contains("Cărțile anterioare"), "{fixed}");
    assert!(!fixed.contains("previous-books-page"), "{fixed}");

    let epub = result.epub_output_path.expect("expected EPUB");
    let entries = read_epub(&epub);
    for (name, content) in epub_text_documents(&entries) {
        assert!(
            !content.contains("Earlier Volume"),
            "{name} leaked an earlier book:\n{content}"
        );
        assert!(
            !content.contains("Cărțile anterioare") && !content.contains("previous-books-page"),
            "{name} leaked the previous-books section:\n{content}"
        );
    }

    let pdf = result.pdf_output_path.expect("expected PDF");
    let all_pdf = pdf_pages(&pdf).join("\n");
    assert!(!all_pdf.contains("Earlier Volume"), "{all_pdf}");
    assert!(!all_pdf.contains("Cărțile anterioare"), "{all_pdf}");
}

#[test]
fn custom_previous_books_heading_enables_the_page_for_an_untested_language() {
    let root = TempDir::new().unwrap();
    register_earlier_book(root.path());
    let book = write_current_book(
        root.path(),
        "---\ntitle: Synthetic French Volume\nauthor: Synthetic Author\nbelongs-to-collection: Synthetic Saga\ngroup-position: 2\nlanguage: fr\nprevious-books-heading: \"Livres précédents\"\n---\n",
        "## Chapter 1\n\nFrench edition text.\n",
    );

    let result = publish(root.path(), &book, true, false);
    assert!(matches!(
        result.previous_books,
        PreviousBooksOutcome::Rendered(_)
    ));
    let epub = result.epub_output_path.expect("expected EPUB");
    let entries = read_epub(&epub);
    let previous = epub_text_documents(&entries)
        .into_iter()
        .find(|(_, content)| content.contains("Livres précédents"))
        .expect("EPUB generic-language previous-books page");
    assert!(previous.1.contains("Earlier Volume"), "{}", previous.1);
}

#[test]
fn special_character_series_star_is_escaped_once_in_real_epub_and_pdf() {
    let root = TempDir::new().unwrap();
    let book = write_current_book(
        root.path(),
        "---\ntitle: Synthetic Ampersand Volume\nauthor: Synthetic Author\nbelongs-to-collection: Synthetic Saga\ngroup-position: 2\nlanguage: ro-RO\ntitle-page-series-star: \"&\"\n---\n",
        "## Chapter 1\n\nA synthetic chapter.\n",
    );

    let result = publish(root.path(), &book, true, true);
    let epub = result.epub_output_path.expect("expected EPUB");
    let entries = read_epub(&epub);
    let title_page = epub_text_documents(&entries)
        .into_iter()
        .find(|(_, content)| content.contains("titlepage-top-stars"))
        .expect("EPUB title page with stars");
    assert!(title_page.1.contains("&amp; &amp;"), "{}", title_page.1);
    assert!(
        !title_page.1.contains("&amp;amp;"),
        "star must not be double XML-escaped:\n{}",
        title_page.1
    );

    let pdf = result.pdf_output_path.expect("expected PDF");
    let pages = pdf_pages(&pdf);
    let title_pdf = pages
        .iter()
        .find(|text| {
            text.contains("SYNTHETIC AMPERSAND VOLUME")
                || text.contains("Synthetic Ampersand Volume")
        })
        .expect("PDF title page");
    assert!(title_pdf.contains("& &"), "{title_pdf}");
    assert!(!title_pdf.contains("amp;"), "{title_pdf}");
}
