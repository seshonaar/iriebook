//! Real-Pandoc acceptance for H2+H3 chapter subtitles and their disambiguation.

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
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use tempfile::TempDir;

const BOOK: &str = "\
### *For my family*

## Chapter 1

### The Beginning

First paragraph of chapter one.

## Chapter 2

### *A Quiet Morning*

Second chapter opens quietly.

## Chapter 3 - The Long Road

### Nearby Section

Chapter three prose.

## Chapter 4

### The Opening

Chapter four starts here.

### Later Section

Later prose stays under a subsection.

## Chapter 5

### Structural Trailing {#trailing-anchor}

Trailing anchored section body.

## Chapter 6

### []{#leading-anchor}Structural Leading

Leading anchored section body.

See [the trailing section](#trailing-anchor) and [the leading section](#leading-anchor).
";

fn manager(workspace: std::path::PathBuf) -> EbookPublicationManager {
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

fn read_epub(epub: &Path) -> Vec<(String, String)> {
    let file = fs::File::open(epub).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().to_string();
        if name.ends_with(".xhtml") || name.ends_with(".html") || name.ends_with(".opf") {
            let mut content = String::new();
            entry.read_to_string(&mut content).unwrap();
            entries.push((name, content));
        }
    }
    entries
}

fn content_documents(entries: &[(String, String)]) -> Vec<&(String, String)> {
    entries
        .iter()
        .filter(|(name, _)| name.starts_with("EPUB/text/"))
        .collect()
}

fn document_containing<'a>(entries: &'a [(String, String)], needle: &str) -> &'a str {
    entries
        .iter()
        .find(|(_, content)| content.contains(needle))
        .map(|(_, content)| content.as_str())
        .unwrap_or_else(|| panic!("no EPUB document contains {needle:?}"))
}

fn collapsed(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn has_subtitle(document: &str, text: &str) -> bool {
    document
        .match_indices("class=\"subtitle\"")
        .any(|(index, _)| {
            let tail = &document[index..];
            let Some(end) = tail.find("</p>") else {
                return false;
            };
            collapsed(&tail[..end]).contains(text)
        })
}

fn count_matches(haystack: &str, needle: &str) -> usize {
    haystack.match_indices(needle).count()
}

fn walk_outline_titles(
    document: &lopdf::Document,
    start: Option<&lopdf::Object>,
    out: &mut Vec<String>,
) {
    let mut current = start.cloned();
    while let Some(item) = current {
        let Ok((_, object)) = document.dereference(&item) else {
            break;
        };
        let Ok(dictionary) = object.as_dict() else {
            break;
        };
        if let Some(title) = dictionary.get(b"Title").ok()
            && let Ok(decoded) = lopdf::decode_text_string(title)
        {
            out.push(decoded);
        }
        if let Some(child) = dictionary.get(b"First").ok() {
            walk_outline_titles(document, Some(child), out);
        }
        current = dictionary.get(b"Next").ok().cloned();
    }
}

fn pdf_outline_titles(document: &lopdf::Document) -> Vec<String> {
    let catalog = document.catalog().unwrap();
    let first = catalog
        .get(b"Outlines")
        .ok()
        .and_then(|outlines| document.dereference(outlines).ok())
        .and_then(|(_, outlines)| outlines.as_dict().ok())
        .and_then(|dictionary| dictionary.get(b"First").ok());
    let mut titles = Vec::new();
    walk_outline_titles(document, first, &mut titles);
    titles
}

#[test]
fn h2_h3_subtitles_render_through_epub_and_pdf_publication() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    fs::write(&book, BOOK).unwrap();
    fs::write(
        temp.path().join("metadata.yaml"),
        "---\ntitle: Synthetic Book\nauthor: Synthetic Author\nlanguage: en\n---\n",
    )
    .unwrap();

    let manager = manager(temp.path().to_path_buf());
    let options = PublicationOptions {
        embed_cover: false,
        epub: true,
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

    let fixed = fs::read_to_string(temp.path().join("irie/fixed.md")).unwrap();
    assert_eq!(count_matches(&fixed, "<p class=\"subtitle\">"), 4);
    for subtitle in [
        "<p class=\"subtitle\">The Beginning</p>",
        "<p class=\"subtitle\">A Quiet Morning</p>",
        "<p class=\"subtitle\">The Long Road</p>",
        "<p class=\"subtitle\">The Opening</p>",
    ] {
        assert!(fixed.contains(subtitle), "missing {subtitle} in:\n{fixed}");
    }
    assert!(!fixed.contains("### The Beginning"));
    assert!(!fixed.contains("### *A Quiet Morning*"));
    assert!(!fixed.contains("### The Opening"));
    assert!(fixed.contains("### Nearby Section"));
    assert!(fixed.contains("### Later Section"));
    assert!(fixed.contains("### Structural Trailing {#trailing-anchor}"));
    assert!(fixed.contains("### []{#leading-anchor}Structural Leading"));
    assert_eq!(count_matches(&fixed, ".dedication-page"), 1);
    assert!(fixed.contains("[the trailing section](#trailing-anchor)"));
    assert!(fixed.contains("[the leading section](#leading-anchor)"));

    let epub = result.epub_output_path.expect("expected EPUB");
    let entries = read_epub(&epub);
    let nav = document_containing(&entries, "id=\"toc\"");
    for chapter in 1..=6 {
        let title = format!(">Chapter {chapter}</a>");
        assert!(nav.contains(&title), "nav is missing {title}:\n{nav}");
    }
    for subtitle in [
        "The Beginning",
        "A Quiet Morning",
        "The Long Road",
        "The Opening",
        "For my family",
    ] {
        assert!(
            !nav.contains(subtitle),
            "nav must not contain {subtitle:?}:\n{nav}"
        );
    }
    for structural in [
        "Nearby Section",
        "Later Section",
        "Structural Trailing",
        "Structural Leading",
    ] {
        assert!(
            nav.contains(structural),
            "nav must keep structural heading {structural:?}:\n{nav}"
        );
    }

    let docs = content_documents(&entries);
    assert_eq!(
        docs.iter()
            .map(|(_, content)| count_matches(content, "class=\"subtitle\""))
            .sum::<usize>(),
        4,
        "only the four paired chapters may carry a subtitle"
    );

    let dedication_docs: Vec<_> = docs
        .iter()
        .filter(|(_, content)| content.contains("dedication-page"))
        .collect();
    assert_eq!(dedication_docs.len(), 1, "exactly one dedication page");
    assert!(dedication_docs[0].1.contains("For my family"));
    assert!(!dedication_docs[0].1.contains("class=\"subtitle\""));
    assert_eq!(
        docs.iter()
            .filter(|(_, content)| content.contains("class=\"dedication\""))
            .count(),
        1,
        "no paired subtitle may create an extra dedication page"
    );

    let ch1 = document_containing(&entries, "<h1>Chapter 1</h1>");
    assert!(has_subtitle(ch1, "The Beginning"));
    assert!(ch1.find("<h1>Chapter 1</h1>").unwrap() < ch1.find("class=\"subtitle\"").unwrap());
    assert!(
        ch1.find("class=\"subtitle\"").unwrap()
            < ch1.find("First paragraph of chapter one.").unwrap()
    );
    assert!(!ch1.contains("<h3>"));

    let ch2 = document_containing(&entries, "<h1>Chapter 2</h1>");
    assert!(has_subtitle(ch2, "A Quiet Morning"));
    assert!(!ch2.contains("<h3>"));
    assert!(!ch2.contains("For my family"));
    assert!(!ch2.contains("<em>A Quiet Morning</em>"));

    let ch3 = document_containing(&entries, "<h1>Chapter 3</h1>");
    assert!(has_subtitle(ch3, "The Long Road"));
    assert!(ch3.contains("id=\"nearby-section\""));
    assert!(ch3.contains("<h3>Nearby Section</h3>"));
    assert!(!ch3.contains("<h3>The Long Road</h3>"));
    assert!(ch3.find("class=\"subtitle\"").unwrap() < ch3.find("<h3>Nearby Section</h3>").unwrap());

    let ch4 = document_containing(&entries, "<h1>Chapter 4</h1>");
    assert!(has_subtitle(ch4, "The Opening"));
    assert!(!ch4.contains("<h3>The Opening</h3>"));
    assert!(
        ch4.find("Chapter four starts here.").unwrap()
            < ch4.find("<h3>Later Section</h3>").unwrap()
    );

    let ch5 = document_containing(&entries, "<h1>Chapter 5</h1>");
    assert!(!ch5.contains("class=\"subtitle\""));
    assert!(ch5.contains("id=\"trailing-anchor\""));
    assert!(ch5.contains("<h3>Structural Trailing</h3>"));

    let ch6 = document_containing(&entries, "<h1>Chapter 6</h1>");
    assert!(!ch6.contains("class=\"subtitle\""));
    assert!(ch6.contains("id=\"leading-anchor\""));
    assert!(ch6.contains("Structural Leading"));
    assert!(ch6.contains("<h3>"));
    assert!(ch6.contains("href=\"ch006.xhtml#trailing-anchor\""));
    assert!(ch6.contains("href=\"ch007.xhtml#leading-anchor\""));

    let pdf = result.pdf_output_path.expect("expected PDF");
    let document = lopdf::Document::load(&pdf).unwrap();
    let page_numbers: Vec<u32> = document.get_pages().keys().copied().collect();
    let pages: Vec<String> = page_numbers
        .iter()
        .map(|page| document.extract_text(&[*page]).unwrap())
        .collect();
    let page_with = |needle: &str| -> String {
        let matches: Vec<&String> = pages.iter().filter(|text| text.contains(needle)).collect();
        assert_eq!(
            matches.len(),
            1,
            "expected exactly one page with {needle:?}"
        );
        matches[0].clone()
    };

    let subtitle_pages = [
        (
            "CHAPTER 1",
            "The Beginning",
            "First paragraph of chapter one.",
        ),
        (
            "CHAPTER 2",
            "A Quiet Morning",
            "Second chapter opens quietly.",
        ),
        ("CHAPTER 3", "The Long Road", "Chapter three prose."),
        ("CHAPTER 4", "The Opening", "Chapter four starts here."),
    ];
    for (heading, subtitle, body) in subtitle_pages {
        let page = page_with(heading);
        assert!(
            page.contains(subtitle),
            "{heading} page lacks subtitle:\n{page}"
        );
        assert!(page.contains(body), "{heading} page lacks body:\n{page}");
        assert!(page.find(heading).unwrap() < page.find(subtitle).unwrap());
        assert!(page.find(subtitle).unwrap() < page.find(body).unwrap());
        let occurrences: usize = pages.iter().map(|text| count_matches(text, subtitle)).sum();
        assert_eq!(
            occurrences, 1,
            "subtitle {subtitle:?} must render once, not as a dedication page"
        );
    }

    let chapter3 = page_with("CHAPTER 3");
    assert!(chapter3.find("The Long Road").unwrap() < chapter3.find("Nearby Section").unwrap());
    assert!(
        chapter3.find("Nearby Section").unwrap() < chapter3.find("Chapter three prose.").unwrap()
    );

    let chapter4 = page_with("CHAPTER 4");
    assert!(
        chapter4.find("Chapter four starts here.").unwrap()
            < chapter4.find("Later Section").unwrap()
    );
    assert!(chapter4.find("Later Section").unwrap() < chapter4.find("Later prose").unwrap());

    let chapter5 = page_with("CHAPTER 5");
    assert!(chapter5.contains("Structural Trailing"));
    let chapter6 = page_with("CHAPTER 6");
    assert!(chapter6.contains("Structural Leading"));
    assert!(chapter6.contains("the trailing section"));
    assert!(chapter6.contains("the leading section"));

    let dedication_page = page_with("For my family");
    assert!(!dedication_page.contains("CHAPTER"));
    for (_, subtitle, _) in subtitle_pages {
        assert!(!dedication_page.contains(subtitle));
    }
    let dedication_occurrences: usize = pages
        .iter()
        .map(|text| count_matches(text, "For my family"))
        .sum();
    assert_eq!(dedication_occurrences, 1);

    let outline = pdf_outline_titles(&document);
    for chapter in 1..=6 {
        let title = format!("Chapter {chapter}");
        assert!(
            outline.iter().any(|entry| entry == &title),
            "PDF outline lacks {title:?}: {outline:?}"
        );
    }
    for subtitle in [
        "The Beginning",
        "A Quiet Morning",
        "The Long Road",
        "The Opening",
        "For my family",
    ] {
        assert!(
            !outline.iter().any(|entry| entry.contains(subtitle)),
            "PDF outline must not contain {subtitle:?}: {outline:?}"
        );
    }
}

#[test]
fn rendered_authoring_guide_documents_h2_h3_subtitles_and_dedication_precedence() {
    let guide = iriebook::engines::help::render_authoring_guide();
    assert!(guide.contains("<h3>H2 + H3 subtitle</h3>"));
    assert!(guide.contains(
        "put the subtitle in an <strong>[H3] immediately after the [H2] chapter heading</strong>"
    ));
    assert!(guide.contains("Italics on the H3 are ignored"));
    assert!(
        guide.contains("Only the first H3 immediately after the chapter heading is the subtitle.")
    );
    assert!(guide.contains(
        "If the H2 already carries a dash subtitle, a following H3 stays a structural subsection."
    ));
    assert!(guide.contains(
        "An H3 with an explicit anchor or attribute block (<code>{#id}</code> or <code>[]{#id}</code>) stays a structural heading, not a subtitle."
    ));
    assert!(guide.contains(
        "An italic H3 that is not paired with a chapter heading still becomes a <a href=\"#dedications\">dedication</a>."
    ));
    assert!(guide.contains(
        "An italic H3 immediately after an <code>[H2]</code> chapter heading is that chapter's subtitle, not a dedication."
    ));
}
