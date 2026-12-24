use super::*;
use crate::engines::analysis::word_analyzer::WordAnalyzer;
use crate::engines::text_processing::markdown_transform::MarkdownTransformer;
use crate::engines::text_processing::quote_fixer::QuoteFixer;
use crate::engines::text_processing::whitespace_trimmer::WhitespaceTrimmer;
use crate::engines::text_processing::word_replacement::WordReplacer;
use crate::engines::validation::validator::Validator;
use crate::resource_access::archive::ZipArchiver;
use crate::resource_access::calibre::CalibreConverter;
use crate::resource_access::git::GitClient;
use crate::resource_access::pandoc::PandocConverter;
use crate::resource_access::series_catalog::WorkspaceSeriesCandidateProvider;
use crate::resource_access::translation_store::TranslationStore;
use crate::utilities::types::PublicationOptions;
use std::fs;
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
        crate::engines::default_image_reference_validator(),
        Arc::new(PandocConverter),
        Arc::new(CalibreConverter),
        Arc::new(ZipArchiver),
        Arc::new(GitClient),
        Arc::new(WorkspaceSeriesCandidateProvider::new(workspace)),
    )
}

fn context(book_path: &Path) -> PublicationContext {
    crate::resource_access::publication_context::for_book(
        book_path,
        PublicationOptions {
            epub: false,
            pdf: false,
            azw3: false,
            ..PublicationOptions::default()
        },
    )
    .unwrap()
}

fn register_previous(temp_dir: &TempDir) {
    let previous_dir = temp_dir.path().join("previous");
    fs::create_dir_all(&previous_dir).unwrap();
    fs::write(
        previous_dir.join("metadata.yaml"),
        "---\ntitle: Primul volum\nauthor: Jane Doe\nbelongs-to-collection: Saga\ngroup-position: 1\n---\n",
    )
    .unwrap();
    fs::write(previous_dir.join("book.md"), "# Primul volum").unwrap();
    TranslationStore::initialize_source(&previous_dir.join("book.md")).unwrap();
}

fn publish_markdown(
    temp_dir: &TempDir,
    metadata: &str,
    manuscript: &str,
) -> (PublicationResult, String) {
    let current_dir = temp_dir.path().join("current");
    fs::create_dir_all(&current_dir).unwrap();
    let input_path = current_dir.join("book.md");
    let output_path = current_dir.join("fixed.md");
    fs::write(&input_path, manuscript).unwrap();
    fs::write(current_dir.join("metadata.yaml"), metadata).unwrap();
    TranslationStore::initialize_source(&input_path).unwrap();

    let result = manager(temp_dir.path().to_path_buf())
        .publish(PublishArgs {
            context: context(&input_path),
            output_path: Some(&output_path),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })
        .unwrap();
    let text = fs::read_to_string(&output_path).unwrap();
    (result, text)
}

#[test]
fn style_scene_break_and_disabled_previous_books_reach_publication() {
    let temp_dir = TempDir::new().unwrap();
    register_previous(&temp_dir);

    let (result, text) = publish_markdown(
        &temp_dir,
        "---\ntitle: Al doilea volum\nauthor: Jane Doe\nbelongs-to-collection: Saga\ngroup-position: 2\nlanguage: ro-RO\nscene-break: '✽'\nprevious-books-enabled: false\n---\n",
        "## Capitolul 1\n\nOne paragraph\n\\#\nAnother paragraph",
    );

    assert!(text.contains("<div class='scene-break custom-scene-break'>✽</div>"));
    assert!(!text.contains("Cărțile anterioare"));
    assert_eq!(result.previous_books, PreviousBooksOutcome::NotNeeded);
}

#[test]
fn custom_previous_books_heading_reaches_publication() {
    let temp_dir = TempDir::new().unwrap();
    register_previous(&temp_dir);

    let (result, text) = publish_markdown(
        &temp_dir,
        "---\ntitle: Al doilea volum\nauthor: Jane Doe\nbelongs-to-collection: Saga\ngroup-position: 2\nlanguage: ro-RO\nprevious-books-heading: Volumele anterioare\n---\n",
        "## Capitolul 1\n\nContent.",
    );

    assert!(text.contains("# Volumele anterioare"));
    assert!(!text.contains("Cărțile anterioare"));
    assert!(matches!(
        result.previous_books,
        PreviousBooksOutcome::Rendered(_)
    ));
}

#[test]
fn pandoc_metadata_carries_style_fields() {
    let metadata = BookMetadata {
        title: "Book".into(),
        author: "Author".into(),
        title_page_style: Some("ornate".into()),
        title_page_series_star: Some("★".into()),
        scene_break: Some("✽".into()),
        previous_books_enabled: Some(false),
        previous_books_heading: Some("Volumele anterioare".into()),
        ..Default::default()
    };

    let pandoc_metadata = prepare_pandoc_metadata(&metadata, false, false, "ro");
    let yaml = serialize_pandoc_metadata(&pandoc_metadata).unwrap();

    assert!(yaml.contains("title-page-style: ornate"), "{yaml}");
    assert!(yaml.contains("title-page-series-star: ★"), "{yaml}");
    assert!(yaml.contains("scene-break: ✽"), "{yaml}");
    assert!(yaml.contains("previous-books-enabled: false"), "{yaml}");
    assert!(
        yaml.contains("previous-books-heading: Volumele anterioare"),
        "{yaml}"
    );
}
