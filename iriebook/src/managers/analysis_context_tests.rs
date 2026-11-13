use super::{AnalysisContext, AnalysisContextError};
use crate::resource_access::translation_store::TranslationStore;
use crate::utilities::translation::{
    EditionManifest, LanguageTag, SourceId, TRANSLATION_FORMAT_VERSION,
};
use std::fs;
use tempfile::TempDir;

fn write_book(folder: &std::path::Path, language: &str) {
    fs::create_dir_all(folder).unwrap();
    fs::write(folder.join("book.md"), "care este sunt hello world").unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        format!("---\ntitle: Test\nauthor: Author\nlanguage: {language}\n---\n"),
    )
    .unwrap();
}

#[test]
fn missing_library_root_is_typed() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    write_book(&folder, "en");

    let error = AnalysisContext::for_book_with_home(
        &folder.join("book.md"),
        std::path::Path::new(""),
        Some(temp.path()),
    )
    .unwrap_err();
    assert!(matches!(error, AnalysisContextError::MissingLibraryRoot));
}

#[test]
fn malformed_library_config_is_typed_and_does_not_compose_neutral_silently() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    write_book(&folder, "en");
    let library = temp.path().join("library");
    fs::create_dir_all(&library).unwrap();
    fs::write(library.join("config.json"), "{ invalid json }").unwrap();

    let error = AnalysisContext::for_book_with_home(
        &folder.join("book.md"),
        &library,
        Some(temp.path()),
    )
    .unwrap_err();
    assert!(matches!(error, AnalysisContextError::Config(_)));
}

#[test]
fn source_and_edition_conflict_is_typed() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    write_book(&folder, "en");
    let source = TranslationStore::initialize_source(&folder.join("book.md")).unwrap();
    let edition = EditionManifest {
        format_version: TRANSLATION_FORMAT_VERSION,
        edition_id: crate::utilities::translation::EditionId::new(),
        source_id: source.source_id,
        name: "Edition".to_owned(),
        source_language: LanguageTag::parse("en").unwrap(),
        target_language: LanguageTag::parse("ro").unwrap(),
        manuscript: "book.md".to_owned(),
    };
    let manifest = folder.join(".iriebook/translation/edition.json");
    fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    fs::write(manifest, serde_json::to_string_pretty(&edition).unwrap()).unwrap();

    let error =
        AnalysisContext::for_book_with_home(&folder.join("book.md"), temp.path(), Some(temp.path()))
            .unwrap_err();
    assert!(matches!(error, AnalysisContextError::Book(_)));
    assert!(error.to_string().contains("Conflicting source and edition"));
}

#[test]
fn context_composes_language_defaults_and_library_words() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    write_book(&folder, "en-US");
    let library = temp.path().join("library");
    fs::create_dir_all(&library).unwrap();
    fs::write(
        library.join("config.json"),
        r#"{"word_analysis":{"excluded_words":["customword"]}}"#,
    )
    .unwrap();

    let context =
        AnalysisContext::for_book_with_home(&folder.join("book.md"), &library, Some(temp.path()))
            .unwrap();

    assert_eq!(
        context.selected_tag(),
        Some(&LanguageTag::parse("en-US").unwrap())
    );
    assert_eq!(context.defaults.as_str(), "english");
    assert!(context.config.excluded_words.contains("that"));
    assert!(context.config.excluded_words.contains("customword"));
    assert!(!context.config.excluded_words.contains("care"));
    assert_eq!(context.cache_key.language, "en-us");
    assert_eq!(context.cache_key.defaults, "english");
}

#[test]
fn cache_key_changes_with_language_and_config_but_not_word_order() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    write_book(&folder, "en");
    let library = temp.path().join("library");
    fs::create_dir_all(&library).unwrap();
    fs::write(
        library.join("config.json"),
        r#"{"word_analysis":{"excluded_words":["one","two"]}}"#,
    )
    .unwrap();
    let first =
        AnalysisContext::for_book_with_home(&folder.join("book.md"), &library, Some(temp.path()))
            .unwrap();

    fs::write(
        library.join("config.json"),
        r#"{"word_analysis":{"excluded_words":["two","one"]}}"#,
    )
    .unwrap();
    let reordered =
        AnalysisContext::for_book_with_home(&folder.join("book.md"), &library, Some(temp.path()))
            .unwrap();
    assert_eq!(first.cache_key, reordered.cache_key);

    fs::write(
        library.join("config.json"),
        r#"{"word_analysis":{"excluded_words":["one","three"]}}"#,
    )
    .unwrap();
    let changed =
        AnalysisContext::for_book_with_home(&folder.join("book.md"), &library, Some(temp.path()))
            .unwrap();
    assert_ne!(first.cache_key, changed.cache_key);

    fs::write(
        folder.join("metadata.yaml"),
        "---\ntitle: Test\nauthor: Author\nlanguage: ro\n---\n",
    )
    .unwrap();
    let romanian =
        AnalysisContext::for_book_with_home(&folder.join("book.md"), &library, Some(temp.path()))
            .unwrap();
    assert_ne!(changed.cache_key, romanian.cache_key);
    assert_eq!(romanian.defaults.as_str(), "romanian");
}
