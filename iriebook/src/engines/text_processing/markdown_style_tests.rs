use super::*;
use crate::engines::traits::MarkdownTransformEngine;
use crate::utilities::publication_language::PublicationLanguageProfile;
use crate::utilities::types::SeriesBook;
use tempfile::TempDir;

fn labels_for(language: &str) -> PublicationLabels {
    PublicationLanguageProfile::resolve(None, Some(language))
        .profile
        .labels()
}

fn previous_book() -> SeriesBook {
    SeriesBook {
        title: "Earlier Book".into(),
        author: "Author".into(),
        collection: "Saga".into(),
        position: 1,
        roman_position: "I".into(),
    }
}

#[test]
fn configured_default_scene_break_replaces_bare_automatic_and_explicit_breaks() {
    let input = format!(
        "{}\n\n{}",
        "line\n".repeat(10).trim_end(),
        "line\n".repeat(10).trim_end()
    );
    let automatic = MarkdownTransformer
        .transform_with_default_scene_break(&input, Some("✽"))
        .unwrap();
    assert!(automatic.contains("<div class='scene-break custom-scene-break'>✽</div>"));
    assert!(!automatic.contains("<div class='scene-break'></div>"));

    let marker = MarkdownTransformer
        .transform_with_default_scene_break("One\n\\#\nTwo", Some("✽"))
        .unwrap();
    assert!(marker.contains("<div class='scene-break custom-scene-break'>✽</div>"));
}

#[test]
fn configured_default_scene_break_keeps_explicit_custom_content() {
    let result = MarkdownTransformer
        .transform_with_default_scene_break("One\n\\#***#\nTwo", Some("✽"))
        .unwrap();

    assert!(result.contains("<div class='scene-break custom-scene-break'>***</div>"));
    assert!(!result.contains("✽"));
}

#[test]
fn absent_default_scene_break_preserves_legacy_markup() {
    let result = MarkdownTransformer
        .transform_with_default_scene_break("One\n\\#\nTwo", None)
        .unwrap();

    assert!(result.contains("<div class='scene-break'></div>"));
    assert!(!result.contains("custom-scene-break"));
}

#[test]
fn configured_default_scene_break_escapes_html() {
    let result = MarkdownTransformer
        .transform_with_default_scene_break("One\n\\#\nTwo", Some("<&>"))
        .unwrap();

    assert!(result.contains("<div class='scene-break custom-scene-break'>&lt;&amp;&gt;</div>"));
}

#[test]
fn previous_books_heading_override_replaces_localized_headings() {
    let directory = TempDir::new().unwrap();
    let books = vec![previous_book()];

    let outcome = MarkdownTransformer
        .generate_previous_books_page_with_heading(
            directory.path(),
            labels_for("ro"),
            Some("Volumele anterioare"),
            &books,
        )
        .unwrap();

    let page = outcome.rendered().expect("expected a rendered page");
    assert!(page.contains("# Volumele anterioare"));
    assert!(!page.contains("Cartea anterioară"));
}

#[test]
fn previous_books_heading_override_enables_generic_language_page() {
    let directory = TempDir::new().unwrap();
    let books = vec![previous_book()];

    let outcome = MarkdownTransformer
        .generate_previous_books_page_with_heading(
            directory.path(),
            labels_for("fr"),
            Some("Livres précédents"),
            &books,
        )
        .unwrap();

    let page = outcome.rendered().expect("expected a rendered page");
    assert!(page.contains("# Livres précédents"));
}

#[test]
fn without_override_generic_language_still_skips_previous_books() {
    let directory = TempDir::new().unwrap();
    let books = vec![previous_book()];

    let outcome = MarkdownTransformer
        .generate_previous_books_page_with_heading(directory.path(), labels_for("fr"), None, &books)
        .unwrap();

    assert_eq!(outcome, PreviousBooksOutcome::SkippedNoLabels);
}
