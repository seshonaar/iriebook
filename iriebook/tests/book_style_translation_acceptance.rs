//! Acceptance for style options in the translation Metadata chapter.

use iriebook::managers::edition_manager::{CreateEditionRequest, EditionManager};
use iriebook::managers::editorial_manager::EditorialManager;
use iriebook::resource_access::file;
use iriebook::resource_access::translation_metadata as edition_metadata;
use iriebook::utilities::translation_metadata::{
    self, MetadataBundle, MetadataField, MetadataFieldKey,
};
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    source: PathBuf,
    edition: PathBuf,
    manuscript: PathBuf,
}

fn fixture(with_heading: bool) -> Fixture {
    let root = TempDir::new().unwrap();
    let folder = root.path().join("book");
    fs::create_dir_all(&folder).unwrap();
    let source = folder.join("novel.md");
    fs::write(&source, "## Chapter one\n\nOriginal prose.\n").unwrap();
    let heading = if with_heading {
        "previous-books-heading: Cărțile anterioare\n"
    } else {
        ""
    };
    fs::write(
        folder.join("metadata.yaml"),
        format!(
            "title: Synthetic Volume\nauthor: Synthetic Author\nlanguage: ro-RO\nbelongs-to-collection: Synthetic Saga\ngroup-position: 2\nrights: All rights reserved\ntitle-page-style: ornate\ntitle-page-series-star: ★\nscene-break: ✽\nprevious-books-enabled: false\n{heading}"
        ),
    )
    .unwrap();
    fs::write(folder.join("blurb.md"), "A synthetic back-cover blurb.\n").unwrap();
    fs::write(
        folder.join("copyright.txt"),
        "Synthetic copyright notice.\n",
    )
    .unwrap();

    let created = EditionManager::create_edition(
        &source,
        CreateEditionRequest {
            folder_name: Some("english".into()),
            name: "English".into(),
            source_language: "ro".into(),
            target_language: "en".into(),
        },
    )
    .unwrap();
    let edition = created.manuscript_path.parent().unwrap().to_path_buf();
    Fixture {
        _root: root,
        source,
        edition,
        manuscript: created.manuscript_path,
    }
}

fn translated_bundle(
    source: &MetadataBundle,
    previous_books_heading: Option<&str>,
    title: Option<&str>,
) -> MetadataBundle {
    MetadataBundle::new(
        source
            .fields()
            .iter()
            .map(|field| MetadataField {
                key: field.key.clone(),
                value: match &field.key {
                    MetadataFieldKey::PreviousBooksHeading => previous_books_heading
                        .map(str::to_owned)
                        .unwrap_or_else(|| field.value.clone()),
                    MetadataFieldKey::Title => title
                        .map(str::to_owned)
                        .unwrap_or_else(|| field.value.clone()),
                    _ => field.value.clone(),
                },
            })
            .collect(),
    )
    .unwrap()
}

#[test]
fn metadata_chapter_exposes_and_accepts_previous_books_heading_while_preserving_style_keys() {
    let fixture = fixture(true);
    let editorial = EditorialManager::default();
    let workspace = editorial
        .initialize(&fixture.source, &fixture.edition)
        .unwrap();
    let metadata = workspace.metadata.expect("metadata chapter is missing");

    let source = translation_metadata::parse(&metadata.source).unwrap();
    assert_eq!(source.previous_books_heading(), Some("Cărțile anterioare"));
    assert!(
        metadata
            .source
            .contains("## Previous books heading\n\nCărțile anterioare"),
        "{}",
        metadata.source
    );
    assert!(!metadata.source.contains("✽"), "{}", metadata.source);
    assert!(!metadata.source.contains("★"), "{}", metadata.source);

    let translated = translated_bundle(&source, Some("Volumele anterioare"), None);
    let rendered = translation_metadata::render(&translated);
    assert!(
        rendered.contains("## Previous books heading\n\nVolumele anterioare"),
        "{rendered}"
    );

    edition_metadata::apply(&fixture.edition, &source, &translated, None).unwrap();

    let saved = file::load_metadata(&fixture.manuscript).unwrap().unwrap();
    assert_eq!(saved.title, "Synthetic Volume");
    assert_eq!(saved.author, "Synthetic Author");
    assert_eq!(
        saved.belongs_to_collection.as_deref(),
        Some("Synthetic Saga")
    );
    assert_eq!(saved.rights.as_deref(), Some("All rights reserved"));
    assert_eq!(
        saved.previous_books_heading.as_deref(),
        Some("Volumele anterioare")
    );
    assert_eq!(saved.scene_break.as_deref(), Some("✽"));
    assert_eq!(saved.title_page_series_star.as_deref(), Some("★"));
    assert_eq!(saved.previous_books_enabled, Some(false));
    assert_eq!(saved.title_page_style.as_deref(), Some("ornate"));

    let projected = edition_metadata::source_bundle(&fixture.edition).unwrap();
    assert_eq!(
        projected.previous_books_heading(),
        Some("Volumele anterioare")
    );
}

#[test]
fn accepting_other_metadata_preserves_style_keys_and_omits_an_absent_heading() {
    let fixture = fixture(false);
    let editorial = EditorialManager::default();
    let workspace = editorial
        .initialize(&fixture.source, &fixture.edition)
        .unwrap();
    let metadata = workspace.metadata.expect("metadata chapter is missing");

    let source = translation_metadata::parse(&metadata.source).unwrap();
    assert_eq!(source.previous_books_heading(), None);
    assert!(
        !metadata.source.contains("## Previous books heading"),
        "{}",
        metadata.source
    );
    assert_eq!(
        edition_metadata::source_bundle(&fixture.edition)
            .unwrap()
            .previous_books_heading(),
        None
    );

    let translated = translated_bundle(&source, None, Some("The translated title"));
    edition_metadata::apply(&fixture.edition, &source, &translated, None).unwrap();

    let saved = file::load_metadata(&fixture.manuscript).unwrap().unwrap();
    assert_eq!(saved.title, "The translated title");
    assert_eq!(saved.previous_books_heading, None);
    assert_eq!(saved.scene_break.as_deref(), Some("✽"));
    assert_eq!(saved.title_page_series_star.as_deref(), Some("★"));
    assert_eq!(saved.previous_books_enabled, Some(false));
    assert_eq!(saved.title_page_style.as_deref(), Some("ornate"));
}
