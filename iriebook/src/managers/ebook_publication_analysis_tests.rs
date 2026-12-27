use super::*;
use crate::engines::analysis::word_analyzer::WordAnalyzer;
use crate::engines::text_processing::markdown_transform::MarkdownTransformer;
use crate::engines::text_processing::quote_fixer::QuoteFixer;
use crate::engines::text_processing::whitespace_trimmer::WhitespaceTrimmer;
use crate::engines::text_processing::word_replacement::WordReplacer;
use crate::engines::validation::validator::Validator;
use crate::resource_access::pandoc::PandocConverter;
use crate::resource_access::publication_context::for_book;
use crate::resource_access::series_catalog::WorkspaceSeriesCandidateProvider;
use crate::resource_access::translation_store::TranslationStore;
use crate::resource_access::{archive::ZipArchiver, calibre::CalibreConverter, git::GitClient};
use crate::utilities::translation::EditionManifest;
use crate::utilities::types::PublicationOptions;
use crate::utilities::types::ReplacePair;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

fn manager() -> EbookPublicationManager {
    EbookPublicationManager::new(
        Arc::new(Validator),
        Arc::new(QuoteFixer),
        Arc::new(WhitespaceTrimmer),
        Arc::new(WordAnalyzer),
        Arc::new(MarkdownTransformer),
        Arc::new(WordReplacer::new()),
        crate::engines::default_image_reference_validator(),
        Arc::new(PandocConverter),
        Arc::new(CalibreConverter),
        Arc::new(ZipArchiver),
        Arc::new(GitClient),
        Arc::new(WorkspaceSeriesCandidateProvider::new(PathBuf::from("/tmp"))),
    )
}

fn write_book(folder: &Path, language: &str, content: &str) {
    fs::create_dir_all(folder).unwrap();
    fs::write(folder.join("book.md"), content).unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        format!("---\ntitle: Test\nauthor: Author\nlanguage: {language}\n---\n"),
    )
    .unwrap();
}

fn publish_stats(
    folder: &Path,
    config_root: Option<&Path>,
) -> crate::managers::ebook_publication::WordAnalysisResult {
    let book_path = folder.join("book.md");
    let context = for_book(&book_path, PublicationOptions::default()).unwrap();
    let replace_pairs: Vec<ReplacePair> = Vec::new();
    let result = manager()
        .publish(PublishArgs {
            context,
            output_path: None,
            enable_word_stats: true,
            enable_publishing: false,
            config_root,
            replace_pairs: Some(&replace_pairs),
        })
        .unwrap();
    result
        .word_analysis
        .expect("word analysis should be present")
}

#[test]
fn metadata_language_selects_romanian_word_defaults() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("ro-book");
    write_book(&folder, "ro", "care este sunt hello world");

    let stats = publish_stats(&folder, Some(temp.path()));
    assert!(stats.excluded_count >= 3);
    for word in ["care", "este", "sunt"] {
        assert!(
            !stats
                .top_words
                .iter()
                .any(|(candidate, _)| candidate == word),
            "Romanian default appeared in stats: {word}"
        );
    }
    assert!(
        stats
            .top_words
            .iter()
            .any(|(candidate, _)| candidate == "hello")
    );
}

#[test]
fn english_book_does_not_inherit_legacy_romanian_config_words() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("en-book");
    write_book(&folder, "en", "care este sunt hello world");
    fs::write(
        temp.path().join("config.json"),
        r#"{"word_analysis":{"excluded_words":["într","care","este","sunt","dacă","pentru"]}}"#,
    )
    .unwrap();

    let stats = publish_stats(&folder, Some(temp.path()));
    for word in ["care", "este", "sunt"] {
        assert!(
            stats
                .top_words
                .iter()
                .any(|(candidate, _)| candidate == word),
            "legacy Romanian default leaked into English stats: {word}"
        );
    }
}

#[test]
fn edition_target_language_wins_over_stale_metadata_for_word_stats() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("edition");
    write_book(&folder, "en", "care este sunt hello world");
    let mut edition = EditionManifest::new(
        crate::utilities::translation::SourceId::new(),
        "Edition",
        "en",
        "ro",
    )
    .unwrap();
    edition.manuscript = "book.md".to_owned();
    TranslationStore::create_edition(&folder, &edition).unwrap();

    let stats = publish_stats(&folder, Some(temp.path()));
    assert!(stats.excluded_count >= 3);
    for word in ["care", "este", "sunt"] {
        assert!(
            !stats
                .top_words
                .iter()
                .any(|(candidate, _)| candidate == word),
            "Romanian default missing from edition stats: {word}"
        );
    }
}

#[test]
fn generic_language_has_no_romanian_defaults() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("fr-book");
    write_book(&folder, "fr", "care este sunt hello world");

    let stats = publish_stats(&folder, Some(temp.path()));
    assert_eq!(stats.excluded_count, 0);
    assert!(
        stats
            .top_words
            .iter()
            .any(|(candidate, _)| candidate == "care")
    );
}
