use super::{AnalysisResponse, AnalysisService};
use iriebook::engines::analysis::word_analyzer::AnalysisResult;
use iriebook::engines::traits::WordAnalyzerEngine;
use iriebook::resource_access::config::WordAnalysisConfig;
use iriebook::resource_access::translation_store::TranslationStore;
use iriebook::utilities::book_language::LanguageSelection;
use iriebook::utilities::error::IrieBookError;
use iriebook::utilities::translation::EditionManifest;
use iriebook::utilities::types::WordCount;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::TempDir;

struct CountingAnalyzer {
    calls: Arc<AtomicUsize>,
}

impl WordAnalyzerEngine for CountingAnalyzer {
    fn analyze(
        &self,
        _content: &str,
        config: &WordAnalysisConfig,
    ) -> Result<AnalysisResult, IrieBookError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let carries = config.excluded_words.contains("care");
        Ok(AnalysisResult {
            total_words: 3,
            unique_words: 1,
            top_words: vec![("care".to_owned(), WordCount(3))],
            excluded_count: if carries { 3 } else { 0 },
        })
    }
}

struct Fixture {
    _temp: TempDir,
    book_path: PathBuf,
    library: PathBuf,
    calls: Arc<AtomicUsize>,
    service: AnalysisService,
}

fn fixture(language: &str) -> Fixture {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    fs::create_dir_all(&folder).unwrap();
    let book_path = folder.join("book.md");
    fs::write(&book_path, "care este sunt hello world").unwrap();
    write_metadata(&folder, language);
    let library = temp.path().join("library");
    let home = temp.path().join("home");
    fs::create_dir_all(&library).unwrap();
    fs::create_dir_all(&home).unwrap();

    let calls = Arc::new(AtomicUsize::new(0));
    let service = AnalysisService::with_home(
        Arc::new(CountingAnalyzer {
            calls: calls.clone(),
        }),
        home.clone(),
    );
    Fixture {
        _temp: temp,
        book_path,
        library,
        calls,
        service,
    }
}

fn write_metadata(folder: &Path, language: &str) {
    fs::write(
        folder.join("metadata.yaml"),
        format!("---\ntitle: Test\nauthor: Author\nlanguage: {language}\n---\n"),
    )
    .unwrap();
}

fn compute(fixture: &Fixture, force: bool) -> Result<AnalysisResponse, String> {
    fixture.service.get_or_compute(
        &fixture.book_path,
        &fixture.library,
        force,
    )
}

#[test]
fn cache_hit_returns_current_provenance_and_cached_stats() {
    let fixture = fixture("en-US");
    let first = compute(&fixture, false).unwrap();
    assert!(!first.was_cached);
    assert_eq!(first.language, "en-us");
    assert_eq!(first.selection, LanguageSelection::Metadata);
    assert_eq!(first.defaults, "english");
    assert_eq!(first.stats.excluded_count, 0);

    let second = compute(&fixture, false).unwrap();
    assert!(second.was_cached);
    assert_eq!(second.stats.total_words, first.stats.total_words);
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 1);
}

#[test]
fn language_change_invalidates_the_cache() {
    let fixture = fixture("en");
    let first = compute(&fixture, false).unwrap();
    assert_eq!(first.defaults, "english");

    write_metadata(fixture.book_path.parent().unwrap(), "ro");
    let second = compute(&fixture, false).unwrap();
    assert!(!second.was_cached);
    assert_eq!(second.defaults, "romanian");
    assert_eq!(second.selection, LanguageSelection::Metadata);
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 2);
}

#[test]
fn reordering_config_words_does_not_invalidate_but_adding_one_does() {
    let fixture = fixture("en");
    fs::write(
        fixture.library.join("config.json"),
        r#"{"word_analysis":{"excluded_words":["one","two"]}}"#,
    )
    .unwrap();
    compute(&fixture, false).unwrap();

    fs::write(
        fixture.library.join("config.json"),
        r#"{"word_analysis":{"excluded_words":["two","one"]}}"#,
    )
    .unwrap();
    let reordered = compute(&fixture, false).unwrap();
    assert!(reordered.was_cached);
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 1);

    fs::write(
        fixture.library.join("config.json"),
        r#"{"word_analysis":{"excluded_words":["one","two","three"]}}"#,
    )
    .unwrap();
    let changed = compute(&fixture, false).unwrap();
    assert!(!changed.was_cached);
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 2);
}

#[test]
fn force_refresh_recomputes() {
    let fixture = fixture("en");
    compute(&fixture, false).unwrap();
    let refreshed = compute(&fixture, true).unwrap();
    assert!(!refreshed.was_cached);
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 2);
}

#[test]
fn old_cache_shape_is_a_miss_not_a_failure() {
    let fixture = fixture("en");
    let cache_path = fixture
        .book_path
        .parent()
        .unwrap()
        .join("irie/analysis.json");
    fs::create_dir_all(cache_path.parent().unwrap()).unwrap();
    fs::write(&cache_path, r#"{"version":1,"stats":{"total_words":1}}"#).unwrap();

    let response = compute(&fixture, false).unwrap();
    assert!(!response.was_cached);
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 1);
}

#[test]
fn malformed_config_is_typed_before_the_cache_is_consulted() {
    let fixture = fixture("en");
    fs::write(fixture.library.join("config.json"), "{ invalid json }").unwrap();

    let error = compute(&fixture, false).unwrap_err();
    assert!(error.contains("analysis config"), "{error}");
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 0);
}

#[test]
fn cache_hit_returns_current_selection_when_the_tag_is_unchanged() {
    let fixture = fixture("en");
    let first = compute(&fixture, false).unwrap();
    assert_eq!(first.selection, LanguageSelection::Metadata);

    let folder = fixture.book_path.parent().unwrap();
    let mut edition = EditionManifest::new(
        iriebook::utilities::translation::SourceId::new(),
        "Edition",
        "en",
        "en",
    )
    .unwrap();
    edition.manuscript = "book.md".to_owned();
    TranslationStore::create_edition(folder, &edition).unwrap();

    let second = compute(&fixture, false).unwrap();
    assert!(second.was_cached);
    assert_eq!(second.selection, LanguageSelection::Edition);
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 1);
}
