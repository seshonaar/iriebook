use super::*;

fn metadata() -> BookMetadata {
    BookMetadata {
        title: "Book".into(),
        author: "Author".into(),
        ..Default::default()
    }
}

#[test]
fn default_options_expose_builtin_ornaments_and_enabled_previous_books() {
    let options = BookStyleOptions::from_metadata(&metadata());

    assert_eq!(options.title_page_series_star, "✦");
    assert_eq!(options.scene_break, "❦");
    assert!(options.previous_books_enabled);
    assert_eq!(options.previous_books_heading, "");
}

#[test]
fn language_default_heading_follows_metadata_language() {
    let mut book = metadata();
    book.language = Some("ro-RO".into());
    assert_eq!(
        BookStyleOptions::from_metadata(&book).previous_books_heading,
        "Cărțile anterioare"
    );

    book.language = Some("en-US".into());
    assert_eq!(
        BookStyleOptions::from_metadata(&book).previous_books_heading,
        "Previous books"
    );
}

#[test]
fn custom_options_round_trip_through_metadata() {
    let mut book = metadata();
    book.language = Some("ro-RO".into());
    let options = BookStyleOptions {
        title_page_series_star: "★".into(),
        scene_break: "✽".into(),
        previous_books_enabled: false,
        previous_books_heading: "Volumele anterioare".into(),
    };

    options.apply_to_metadata(&mut book).unwrap();

    assert_eq!(book.title_page_series_star.as_deref(), Some("★"));
    assert_eq!(book.scene_break.as_deref(), Some("✽"));
    assert_eq!(book.previous_books_enabled, Some(false));
    assert_eq!(
        book.previous_books_heading.as_deref(),
        Some("Volumele anterioare")
    );
    assert_eq!(BookStyleOptions::from_metadata(&book), options);
}

#[test]
fn values_equal_to_defaults_clear_stored_overrides() {
    let mut book = metadata();
    book.language = Some("ro-RO".into());
    let options = BookStyleOptions {
        title_page_series_star: "✦".into(),
        scene_break: "❦".into(),
        previous_books_enabled: true,
        previous_books_heading: "Cărțile anterioare".into(),
    };

    options.apply_to_metadata(&mut book).unwrap();

    assert_eq!(book.title_page_series_star, None);
    assert_eq!(book.scene_break, None);
    assert_eq!(book.previous_books_enabled, None);
    assert_eq!(book.previous_books_heading, None);
}

#[test]
fn custom_heading_works_without_a_tested_language_default() {
    let mut book = metadata();
    book.language = Some("fr".into());
    let options = BookStyleOptions {
        title_page_series_star: "✦".into(),
        scene_break: "❦".into(),
        previous_books_enabled: true,
        previous_books_heading: "Livres précédents".into(),
    };

    options.apply_to_metadata(&mut book).unwrap();

    assert_eq!(
        book.previous_books_heading.as_deref(),
        Some("Livres précédents")
    );
    assert_eq!(
        previous_books_heading(&book).as_deref(),
        Some("Livres précédents")
    );
}

#[test]
fn rejects_control_characters_in_style_fields() {
    let mut book = metadata();
    let options = BookStyleOptions {
        title_page_series_star: "★\n★".into(),
        scene_break: "❦".into(),
        previous_books_enabled: true,
        previous_books_heading: String::new(),
    };

    assert!(options.apply_to_metadata(&mut book).is_err());
}
