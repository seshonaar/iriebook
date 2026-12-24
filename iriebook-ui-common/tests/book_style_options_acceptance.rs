//! Acceptance for the shared book style-options operations.
//!
//! Exercises the production `get_book_style_options` / `save_book_style_options`
//! seam against real `metadata.yaml` files. Defaults, language lookup and
//! normalization stay in `iriebook`; this layer only carries the resolved
//! options and the operator's explicit choices.

use iriebook::resource_access::file;
use iriebook::utilities::book_style::BookStyleOptions;
use iriebook_ui_common::{get_book_style_options, save_book_style_options};
use std::fs;
use tempfile::TempDir;

fn book_with_metadata(metadata: &str) -> (TempDir, std::path::PathBuf) {
    let directory = TempDir::new().unwrap();
    let book_path = directory.path().join("manuscript.md");
    fs::write(&book_path, "# Synthetic Book\n").unwrap();
    fs::write(directory.path().join("metadata.yaml"), metadata).unwrap();
    (directory, book_path)
}

#[test]
fn load_and_save_round_trip_all_four_options_while_preserving_metadata() {
    let (_directory, book_path) = book_with_metadata(
        "title: Synthetic Volume\nauthor: Synthetic Author\nlanguage: ro-RO\nbelongs-to-collection: Synthetic Saga\ngroup-position: 2\nrights: All rights reserved\ntitle-page-style: ornate\n",
    );

    let loaded = get_book_style_options(&book_path).unwrap();
    assert_eq!(loaded.title_page_series_star, "✦");
    assert_eq!(loaded.scene_break, "❦");
    assert!(loaded.previous_books_enabled);
    assert_eq!(loaded.previous_books_heading, "Cărțile anterioare");

    let chosen = BookStyleOptions {
        title_page_series_star: "★".into(),
        scene_break: "✽".into(),
        previous_books_enabled: false,
        previous_books_heading: "Volumele anterioare".into(),
    };
    save_book_style_options(&book_path, &chosen).unwrap();

    assert_eq!(get_book_style_options(&book_path).unwrap(), chosen);
    let metadata = file::load_metadata(&book_path).unwrap().unwrap();
    assert_eq!(metadata.title, "Synthetic Volume");
    assert_eq!(metadata.author, "Synthetic Author");
    assert_eq!(metadata.language.as_deref(), Some("ro-RO"));
    assert_eq!(
        metadata.belongs_to_collection.as_deref(),
        Some("Synthetic Saga")
    );
    assert_eq!(metadata.group_position, Some(2));
    assert_eq!(metadata.rights.as_deref(), Some("All rights reserved"));
    assert_eq!(metadata.title_page_style.as_deref(), Some("ornate"));

    let raw = fs::read_to_string(book_path.parent().unwrap().join("metadata.yaml")).unwrap();
    assert!(raw.contains("title-page-series-star: ★"), "{raw}");
    assert!(raw.contains("scene-break: ✽"), "{raw}");
    assert!(raw.contains("previous-books-enabled: false"), "{raw}");
    assert!(
        raw.contains("previous-books-heading: Volumele anterioare"),
        "{raw}"
    );
    assert!(raw.contains("title-page-style: ornate"), "{raw}");
    assert!(raw.contains("title: Synthetic Volume"), "{raw}");
}

#[test]
fn saving_resolved_defaults_clears_all_four_stored_overrides() {
    let (directory, book_path) = book_with_metadata(
        "title: Synthetic Volume\nauthor: Synthetic Author\nlanguage: ro-RO\nrights: All rights reserved\ntitle-page-style: ornate\ntitle-page-series-star: ★\nscene-break: ✽\nprevious-books-enabled: false\nprevious-books-heading: Volumele anterioare\n",
    );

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

    let raw = fs::read_to_string(directory.path().join("metadata.yaml")).unwrap();
    assert!(!raw.contains("title-page-series-star"), "{raw}");
    assert!(!raw.contains("scene-break"), "{raw}");
    assert!(!raw.contains("previous-books-enabled"), "{raw}");
    assert!(!raw.contains("previous-books-heading"), "{raw}");
    assert!(raw.contains("title: Synthetic Volume"), "{raw}");
    assert!(raw.contains("rights: All rights reserved"), "{raw}");
    assert!(raw.contains("title-page-style: ornate"), "{raw}");

    let loaded = get_book_style_options(&book_path).unwrap();
    assert_eq!(loaded.title_page_series_star, "✦");
    assert_eq!(loaded.scene_break, "❦");
    assert!(loaded.previous_books_enabled);
    assert_eq!(loaded.previous_books_heading, "Cărțile anterioare");

    let metadata = file::load_metadata(&book_path).unwrap().unwrap();
    assert_eq!(metadata.title_page_series_star, None);
    assert_eq!(metadata.scene_break, None);
    assert_eq!(metadata.previous_books_enabled, None);
    assert_eq!(metadata.previous_books_heading, None);
    assert_eq!(metadata.title_page_style.as_deref(), Some("ornate"));
}

#[test]
fn language_default_and_custom_heading_survive_metadata_round_trip() {
    let (_directory_en, book_en) =
        book_with_metadata("title: Synthetic Volume\nauthor: Synthetic Author\nlanguage: en-US\n");
    let en = get_book_style_options(&book_en).unwrap();
    assert_eq!(en.previous_books_heading, "Previous books");

    let (_directory_fr, book_fr) =
        book_with_metadata("title: Synthetic Volume\nauthor: Synthetic Author\nlanguage: fr\n");
    let custom = BookStyleOptions {
        title_page_series_star: "✦".into(),
        scene_break: "❦".into(),
        previous_books_enabled: true,
        previous_books_heading: "Livres précédents".into(),
    };
    save_book_style_options(&book_fr, &custom).unwrap();
    assert_eq!(get_book_style_options(&book_fr).unwrap(), custom);
}
