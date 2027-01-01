//! Real-Pandoc artifact check: the EPUB `dc:language` must come from the resolved
//! publication profile, never from stale metadata.

use iriebook::engines::{
    analysis::word_analyzer::WordAnalyzer,
    text_processing::{
        markdown_transform::MarkdownTransformer, quote_fixer::QuoteFixer,
        whitespace_trimmer::WhitespaceTrimmer, word_replacement::WordReplacer,
    },
    validation::validator::Validator,
};
use iriebook::managers::ebook_publication::{
    EbookPublicationManager, PublicationLimitation, PublishArgs,
};
use iriebook::resource_access::pandoc::PandocConverter;
use iriebook::resource_access::translation_store::TranslationStore;
use iriebook::resource_access::{
    archive::ZipArchiver, calibre::CalibreConverter, git::GitClient, publication_context,
    series_catalog::WorkspaceSeriesCandidateProvider,
};
use iriebook::utilities::translation::{EditionManifest, SourceId};
use iriebook::utilities::types::PublicationOptions;
use std::fs;
use std::io::Read;
use std::sync::Arc;
use tempfile::TempDir;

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

fn epub_language(
    book: std::path::PathBuf,
    metadata_language: Option<&str>,
    edition: Option<&str>,
) -> String {
    let folder = book.parent().unwrap().to_path_buf();
    let book = if edition.is_some() {
        folder.join("manuscript.md")
    } else {
        book
    };
    fs::write(&book, "# Book\n\nShe said \"hello\".").unwrap();
    let mut metadata = "---\ntitle: Book\nauthor: Author\n".to_string();
    if let Some(language) = metadata_language {
        metadata.push_str(&format!("language: {language}\n"));
    }
    metadata.push_str("---\n");
    fs::write(folder.join("metadata.yaml"), metadata).unwrap();

    if let Some(target) = edition {
        let manifest = EditionManifest::new(SourceId::new(), "Edition", "ro", target).unwrap();
        TranslationStore::create_edition(&folder, &manifest).unwrap();
    }

    let manager = manager(folder.clone());
    let options = PublicationOptions {
        embed_cover: false,
        epub: true,
        pdf: false,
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

    let epub = result.epub_output_path.expect("expected EPUB");
    let file = fs::File::open(epub).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        if !entry.name().unwrap().ends_with(".opf") {
            continue;
        }
        let mut opf = String::new();
        entry.read_to_string(&mut opf).unwrap();
        let start = opf.find("<dc:language>").expect("dc:language missing") + "<dc:language>".len();
        let end = opf[start..]
            .find("</dc:language>")
            .expect("dc:language close missing");
        return opf[start..start + end].to_lowercase();
    }
    panic!("no OPF entry in EPUB");
}

#[test]
fn epub_uses_metadata_language_from_profile() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    assert_eq!(epub_language(book, Some("de-DE"), None), "de-de");
}

#[test]
fn epub_keeps_true_generic_language() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    assert_eq!(epub_language(book, Some("fr-FR"), None), "fr-fr");
}

#[test]
fn epub_uses_und_for_absent_language() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    assert_eq!(epub_language(book, None, None), "und");
}

#[test]
fn epub_uses_edition_target_over_stale_metadata() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    assert_eq!(epub_language(book, Some("ro-RO"), Some("de-DE")), "de-de");
}

#[test]
fn pdf_with_romanian_language_succeeds_and_surfaces_the_limitation() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    fs::write(&book, "# Book\n\nShe said \"hello\".").unwrap();
    fs::write(
        temp.path().join("metadata.yaml"),
        "---\ntitle: Book\nauthor: Author\nlanguage: ro\n---\n",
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

    let pdf = result.pdf_output_path.expect("expected PDF");
    assert!(pdf.exists());
    assert!(fs::metadata(&pdf).unwrap().len() > 0);
    assert!(
        result
            .limitations
            .contains(&PublicationLimitation::PdfLanguageHyphenation)
    );
}
