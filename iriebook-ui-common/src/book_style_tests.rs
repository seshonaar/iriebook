use super::*;
use iriebook::utilities::types::BookMetadata;
use tempfile::TempDir;

fn book_with_metadata(metadata: &BookMetadata) -> (TempDir, std::path::PathBuf) {
    let directory = TempDir::new().unwrap();
    let book_path = directory.path().join("book.md");
    std::fs::write(&book_path, "# Book\n").unwrap();
    file::save_metadata_exact(&book_path, metadata).unwrap();
    (directory, book_path)
}

fn metadata() -> BookMetadata {
    BookMetadata {
        title: "Book".into(),
        author: "Author".into(),
        language: Some("ro-RO".into()),
        rights: Some("All rights reserved".into()),
        ..Default::default()
    }
}

#[test]
fn loads_resolved_defaults_and_language_heading() {
    let (_directory, book_path) = book_with_metadata(&metadata());

    let options = get_book_style_options(&book_path).unwrap();

    assert_eq!(options.title_page_series_star, "✦");
    assert_eq!(options.scene_break, "❦");
    assert!(options.previous_books_enabled);
    assert_eq!(options.previous_books_heading, "Cărțile anterioare");
}

#[test]
fn saves_custom_options_while_preserving_other_metadata() {
    let (_directory, book_path) = book_with_metadata(&metadata());
    let options = BookStyleOptions {
        title_page_series_star: "★".into(),
        scene_break: "✽".into(),
        previous_books_enabled: false,
        previous_books_heading: "Volumele anterioare".into(),
    };

    save_book_style_options(&book_path, &options).unwrap();

    let loaded = get_book_style_options(&book_path).unwrap();
    assert_eq!(loaded, options);
    let metadata = file::load_metadata(&book_path).unwrap().unwrap();
    assert_eq!(metadata.title, "Book");
    assert_eq!(metadata.author, "Author");
    assert_eq!(metadata.language.as_deref(), Some("ro-RO"));
    assert_eq!(metadata.rights.as_deref(), Some("All rights reserved"));
    assert_eq!(
        metadata.previous_books_heading.as_deref(),
        Some("Volumele anterioare")
    );
}

#[test]
fn saving_default_values_clears_overrides() {
    let (directory, book_path) = book_with_metadata(&metadata());
    save_book_style_options(
        &book_path,
        &BookStyleOptions {
            title_page_series_star: "★".into(),
            scene_break: "✽".into(),
            previous_books_enabled: false,
            previous_books_heading: "Volumele anterioare".into(),
        },
    )
    .unwrap();

    save_book_style_options(
        &book_path,
        &BookStyleOptions {
            title_page_series_star: "✦".into(),
            scene_break: "❦".into(),
            previous_books_enabled: true,
            previous_books_heading: "Cărțile anterioare".into(),
        },
    )
    .unwrap();

    let metadata = file::load_metadata(&book_path).unwrap().unwrap();
    assert_eq!(metadata.title_page_series_star, None);
    assert_eq!(metadata.scene_break, None);
    assert_eq!(metadata.previous_books_enabled, None);
    assert_eq!(metadata.previous_books_heading, None);
    let raw = std::fs::read_to_string(directory.path().join("metadata.yaml")).unwrap();
    assert!(!raw.contains("title-page-series-star"));
    assert!(!raw.contains("scene-break"));
    assert!(!raw.contains("previous-books-enabled"));
    assert!(!raw.contains("previous-books-heading"));
}
