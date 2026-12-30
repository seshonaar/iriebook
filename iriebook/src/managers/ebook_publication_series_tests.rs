use super::*;
use crate::engines::analysis::word_analyzer::WordAnalyzer;
use crate::engines::text_processing::markdown_transform::MarkdownTransformer;
use crate::engines::text_processing::quote_fixer::QuoteFixer;
use crate::engines::text_processing::whitespace_trimmer::WhitespaceTrimmer;
use crate::engines::text_processing::word_replacement::WordReplacer;
use crate::engines::validation::validator::Validator;
use crate::resource_access::pandoc::PandocConverter;
use crate::resource_access::publication_context::for_book;
use crate::resource_access::series_catalog::SeriesCandidateProvider;
use crate::resource_access::translation_store::TranslationStore;
use crate::resource_access::{archive::ZipArchiver, calibre::CalibreConverter, git::GitClient};
use crate::utilities::publication_language::PublicationLanguageProfile;
use crate::utilities::series::{
    SeriesCandidate, SeriesCandidateSet, SeriesDiscoveryIssue, SeriesFact, SeriesIdentity,
    SeriesRegistration, SeriesStatus,
};
use crate::utilities::translation::{EditionId, EditionManifest, LanguageTag, SourceId};
use crate::utilities::types::PublicationOptions;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::TempDir;
use uuid::Uuid;

struct CountingProvider {
    calls: Arc<AtomicUsize>,
    set: SeriesCandidateSet,
}

impl SeriesCandidateProvider for CountingProvider {
    fn candidates(&self) -> SeriesCandidateSet {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.set.clone()
    }
}

fn manager_with(provider: Arc<dyn SeriesCandidateProvider>) -> EbookPublicationManager {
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
        provider,
    )
}

fn write_book(dir: &Path, title: &str, collection: Option<&str>, position: Option<u32>) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("book.md"), "## Chapter\n\nContent.").unwrap();
    let mut yaml = format!("---\ntitle: {title}\nauthor: Author\nlanguage: en\n");
    if let Some(collection) = collection {
        yaml.push_str(&format!("belongs-to-collection: {collection}\n"));
    }
    if let Some(position) = position {
        yaml.push_str(&format!("group-position: {position}\n"));
    }
    yaml.push_str("---\n");
    fs::write(dir.join("metadata.yaml"), yaml).unwrap();
}

fn register_source(dir: &Path) {
    TranslationStore::initialize_source(&dir.join("book.md")).unwrap();
}

fn register_edition(dir: &Path, target: &str) {
    let mut edition = EditionManifest::new(SourceId::new(), "Edition", "en", target).unwrap();
    edition.manuscript = "book.md".to_owned();
    TranslationStore::create_edition(dir, &edition).unwrap();
}

fn source_id(value: u128) -> SourceId {
    SourceId::from_uuid(Uuid::from_u128(value))
}

fn edition_id(value: u128) -> EditionId {
    EditionId::from_uuid(Uuid::from_u128(value))
}

fn original_candidate(
    path: &str,
    collection: &str,
    position: u32,
    id: u128,
    title: &str,
) -> SeriesCandidate {
    SeriesCandidate {
        book_path: PathBuf::from(path),
        collection: collection.to_owned(),
        position,
        title: title.to_owned(),
        author: "Author".to_owned(),
        registration: SeriesRegistration::Registered(SeriesIdentity::Original {
            source_id: source_id(id),
        }),
    }
}

fn edition_candidate(
    path: &str,
    collection: &str,
    position: u32,
    id: u128,
    target: &str,
    title: &str,
) -> SeriesCandidate {
    SeriesCandidate {
        book_path: PathBuf::from(path),
        collection: collection.to_owned(),
        position,
        title: title.to_owned(),
        author: "Author".to_owned(),
        registration: SeriesRegistration::Registered(SeriesIdentity::Edition {
            edition_id: edition_id(id),
            source_id: source_id(id + 1000),
            target_language: LanguageTag::parse(target).unwrap(),
        }),
    }
}

fn context_for(book_path: &Path) -> PublicationContext {
    let options = PublicationOptions {
        embed_cover: false,
        epub: false,
        pdf: false,
        azw3: false,
        ..Default::default()
    };
    let mut context = for_book(book_path, options).unwrap();
    if context.metadata.language.is_none() {
        let selected = PublicationLanguageProfile::resolve(None, Some("en"));
        context.language = selected.profile.clone();
        context.language_selection = selected.selection;
        context.selected_language_tag = LanguageTag::parse("en").ok();
    }
    context
}

fn publish(
    manager: &EbookPublicationManager,
    book_path: &Path,
    output_path: &Path,
    enable_publishing: bool,
) -> PublicationResult {
    manager
        .publish(PublishArgs {
            context: context_for(book_path),
            output_path: Some(output_path),
            enable_word_stats: false,
            enable_publishing,
            config_root: None,
            replace_pairs: None,
        })
        .unwrap()
}

#[test]
fn registered_original_maps_selected_candidates_to_previous_books() {
    let temp = TempDir::new().unwrap();
    let current = temp.path().join("current");
    write_book(&current, "Current", Some("Saga"), Some(2));
    register_source(&current);
    let calls = Arc::new(AtomicUsize::new(0));
    let provider = Arc::new(CountingProvider {
        calls: calls.clone(),
        set: SeriesCandidateSet {
            candidates: vec![original_candidate(
                "previous/book.md",
                "Saga",
                1,
                10,
                "Previous Original",
            )],
            issues: Vec::new(),
        },
    });
    let output = current.join("fixed.md");

    let result = publish(
        &manager_with(provider),
        &current.join("book.md"),
        &output,
        true,
    );

    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(matches!(
        result.previous_books,
        PreviousBooksOutcome::Rendered(_)
    ));
    assert!(result.series.as_ref().is_some_and(|selection| {
        selection.status == SeriesStatus::Selected && selection.selected.len() == 1
    }));
    let content = fs::read_to_string(output).unwrap();
    assert!(content.contains("Previous Original"));
    assert!(content.contains("I."));
}

#[test]
fn selected_books_with_issues_still_render_and_carry_the_issues() {
    let temp = TempDir::new().unwrap();
    let current = temp.path().join("current");
    write_book(&current, "Current", Some("Saga"), Some(2));
    register_source(&current);
    let provider = Arc::new(CountingProvider {
        calls: Arc::new(AtomicUsize::new(0)),
        set: SeriesCandidateSet {
            candidates: vec![original_candidate(
                "previous/book.md",
                "Saga",
                1,
                10,
                "Previous Original",
            )],
            issues: vec![SeriesDiscoveryIssue::TraversalFailure {
                path: PathBuf::from("unreadable"),
            }],
        },
    });
    let output = current.join("fixed.md");

    let result = publish(
        &manager_with(provider),
        &current.join("book.md"),
        &output,
        true,
    );

    assert!(matches!(
        result.previous_books,
        PreviousBooksOutcome::Rendered(_)
    ));
    let selection = result.series.unwrap();
    assert_eq!(selection.status, SeriesStatus::Selected);
    assert_eq!(selection.issues.len(), 1);
    assert!(
        fs::read_to_string(output)
            .unwrap()
            .contains("Previous Original")
    );
}

#[test]
fn registered_edition_renders_only_same_language_candidates() {
    let temp = TempDir::new().unwrap();
    let current = temp.path().join("current");
    write_book(&current, "Current", Some("Saga"), Some(3));
    register_edition(&current, "ro");
    let provider = Arc::new(CountingProvider {
        calls: Arc::new(AtomicUsize::new(0)),
        set: SeriesCandidateSet {
            candidates: vec![
                edition_candidate("ro/book.md", "Saga", 1, 10, "ro", "RO Previous"),
                edition_candidate("en/book.md", "Saga", 2, 11, "en", "EN Previous"),
            ],
            issues: Vec::new(),
        },
    });
    let output = current.join("fixed.md");

    let result = publish(
        &manager_with(provider),
        &current.join("book.md"),
        &output,
        true,
    );

    let selection = result.series.unwrap();
    assert_eq!(selection.status, SeriesStatus::Selected);
    assert_eq!(selection.selected.len(), 1);
    assert_eq!(selection.selected[0].title, "RO Previous");
    let content = fs::read_to_string(output).unwrap();
    assert!(content.contains("RO Previous"));
    assert!(!content.contains("EN Previous"));
}

#[test]
fn edition_missing_equivalent_renders_no_page() {
    let temp = TempDir::new().unwrap();
    let current = temp.path().join("current");
    write_book(&current, "Current", Some("Saga"), Some(3));
    register_edition(&current, "ro");
    let provider = Arc::new(CountingProvider {
        calls: Arc::new(AtomicUsize::new(0)),
        set: SeriesCandidateSet {
            candidates: vec![
                original_candidate("original/book.md", "Saga", 1, 10, "Original"),
                edition_candidate("en/book.md", "Saga", 2, 11, "en", "EN Previous"),
            ],
            issues: Vec::new(),
        },
    });
    let output = current.join("fixed.md");

    let result = publish(
        &manager_with(provider),
        &current.join("book.md"),
        &output,
        true,
    );

    assert_eq!(result.previous_books, PreviousBooksOutcome::NotNeeded);
    assert_eq!(
        result.series.unwrap().status,
        SeriesStatus::MissingEquivalent {
            target_language: LanguageTag::parse("ro").unwrap()
        }
    );
    let content = fs::read_to_string(output).unwrap();
    assert!(!content.contains("EN Previous"));
    assert!(!content.contains("Original"));
}

#[test]
fn incomplete_selection_renders_no_page_and_preserves_issues() {
    let temp = TempDir::new().unwrap();
    let current = temp.path().join("current");
    write_book(&current, "Current", Some("Saga"), Some(2));
    register_source(&current);
    let provider = Arc::new(CountingProvider {
        calls: Arc::new(AtomicUsize::new(0)),
        set: SeriesCandidateSet {
            candidates: Vec::new(),
            issues: vec![SeriesDiscoveryIssue::TraversalFailure {
                path: PathBuf::from("unreadable"),
            }],
        },
    });
    let output = current.join("fixed.md");

    let result = publish(
        &manager_with(provider),
        &current.join("book.md"),
        &output,
        true,
    );

    assert_eq!(result.previous_books, PreviousBooksOutcome::NotNeeded);
    let selection = result.series.unwrap();
    assert_eq!(selection.status, SeriesStatus::Incomplete);
    assert_eq!(selection.issues.len(), 1);
    let content = fs::read_to_string(output).unwrap();
    assert!(!content.contains("Cartea anterioară"));
}

#[test]
fn unregistered_original_selects_and_renders_legacy_previous_books() {
    let temp = TempDir::new().unwrap();
    let current = temp.path().join("current");
    write_book(&current, "Current", Some("Saga"), Some(2));
    let calls = Arc::new(AtomicUsize::new(0));
    let provider = Arc::new(CountingProvider {
        calls: calls.clone(),
        set: SeriesCandidateSet {
            candidates: vec![SeriesCandidate {
                book_path: PathBuf::from("legacy/book.md"),
                collection: "Saga".to_owned(),
                position: 1,
                title: "Legacy Previous".to_owned(),
                author: "Author".to_owned(),
                registration: SeriesRegistration::Unregistered,
            }],
            issues: Vec::new(),
        },
    });
    let output = current.join("fixed.md");

    let result = publish(
        &manager_with(provider),
        &current.join("book.md"),
        &output,
        true,
    );

    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(matches!(
        result.previous_books,
        PreviousBooksOutcome::Rendered(_)
    ));
    let selection = result.series.unwrap();
    assert_eq!(selection.status, SeriesStatus::Selected);
    assert_eq!(selection.selected.len(), 1);
    assert_eq!(selection.selected[0].title, "Legacy Previous");
    let content = fs::read_to_string(output).unwrap();
    assert!(content.contains("Legacy Previous"));
}

#[test]
fn not_in_series_does_not_scan() {
    let temp = TempDir::new().unwrap();
    let current = temp.path().join("current");
    write_book(&current, "Current", None, Some(2));
    let calls = Arc::new(AtomicUsize::new(0));
    let provider = Arc::new(CountingProvider {
        calls: calls.clone(),
        set: SeriesCandidateSet::default(),
    });
    let output = current.join("fixed.md");

    let result = publish(
        &manager_with(provider),
        &current.join("book.md"),
        &output,
        true,
    );

    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(result.series.unwrap().status, SeriesStatus::NotInSeries);
}

#[test]
fn validation_failure_does_not_evaluate_series() {
    let temp = TempDir::new().unwrap();
    let current = temp.path().join("current");
    fs::create_dir_all(&current).unwrap();
    fs::write(current.join("book.md"), "Unbalanced \"quote").unwrap();
    fs::write(
        current.join("metadata.yaml"),
        "---\ntitle: Current\nauthor: Author\nlanguage: en\nbelongs-to-collection: Saga\ngroup-position: 2\n---\n",
    )
    .unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let provider = Arc::new(CountingProvider {
        calls: calls.clone(),
        set: SeriesCandidateSet::default(),
    });
    let output = current.join("fixed.md");

    let result = publish(
        &manager_with(provider),
        &current.join("book.md"),
        &output,
        true,
    );

    assert!(!result.validation_passed);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(result.series.is_none());
}

#[test]
fn publishing_disabled_does_not_evaluate_series() {
    let temp = TempDir::new().unwrap();
    let current = temp.path().join("current");
    write_book(&current, "Current", Some("Saga"), Some(2));
    let calls = Arc::new(AtomicUsize::new(0));
    let provider = Arc::new(CountingProvider {
        calls: calls.clone(),
        set: SeriesCandidateSet::default(),
    });
    let output = current.join("fixed.md");

    let result = publish(
        &manager_with(provider),
        &current.join("book.md"),
        &output,
        false,
    );

    assert!(result.validation_passed);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(result.series.is_none());
}

#[test]
fn unregistered_candidate_fact_is_preserved_for_an_edition_without_a_page() {
    let temp = TempDir::new().unwrap();
    let current = temp.path().join("current");
    write_book(&current, "Current", Some("Saga"), Some(2));
    register_edition(&current, "ro");
    let provider = Arc::new(CountingProvider {
        calls: Arc::new(AtomicUsize::new(0)),
        set: SeriesCandidateSet {
            candidates: vec![SeriesCandidate {
                book_path: PathBuf::from("legacy/book.md"),
                collection: "Saga".to_owned(),
                position: 1,
                title: "Legacy Previous".to_owned(),
                author: "Author".to_owned(),
                registration: SeriesRegistration::Unregistered,
            }],
            issues: Vec::new(),
        },
    });
    let output = current.join("fixed.md");

    let result = publish(
        &manager_with(provider),
        &current.join("book.md"),
        &output,
        true,
    );

    let selection = result.series.unwrap();
    assert_eq!(selection.status, SeriesStatus::NoPreviousBooks);
    assert_eq!(
        selection.facts,
        vec![SeriesFact::UnregisteredCandidatesSkipped { count: 1 }]
    );
    assert_eq!(result.previous_books, PreviousBooksOutcome::NotNeeded);
}
