use iriebook::resource_access::publication_context;
use iriebook::resource_access::translation_store::TranslationStore;
use iriebook::utilities::publication_language::{LanguageSelection, LanguageSupport};
use iriebook::utilities::translation::{EditionManifest, SourceId};
use iriebook::utilities::types::PublicationOptions;
use std::fs;
use tempfile::TempDir;

fn book_with_metadata(language: Option<&str>) -> (TempDir, std::path::PathBuf) {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    fs::write(&book, "# Book\n\nText.").unwrap();
    if let Some(language) = language {
        fs::write(
            temp.path().join("metadata.yaml"),
            format!("---\ntitle: Book\nauthor: Author\nlanguage: {language}\n---\n"),
        )
        .unwrap();
    }
    (temp, book)
}

#[test]
fn context_loads_metadata_language_once() {
    let (_temp, book) = book_with_metadata(Some("en-US"));
    let context = publication_context::for_book(&book, PublicationOptions::default()).unwrap();

    assert_eq!(context.language_selection, LanguageSelection::Metadata);
    assert_eq!(context.language.support(), LanguageSupport::Tested);
    assert_eq!(context.language.language(), "en");
    assert_eq!(context.publication_language(), "en-us");
    assert_eq!(context.metadata.language.as_deref(), Some("en-US"));
}

#[test]
fn edition_target_wins_and_mismatch_is_typed() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("manuscript.md");
    fs::write(&book, "# Buch\n\nText.").unwrap();
    fs::write(
        temp.path().join("metadata.yaml"),
        "---\ntitle: Buch\nauthor: Autor\nlanguage: ro\n---\n",
    )
    .unwrap();

    let manifest = EditionManifest::new(SourceId::new(), "German", "ro", "de-DE").unwrap();
    TranslationStore::create_edition(temp.path(), &manifest).unwrap();

    let context = publication_context::for_book(&book, PublicationOptions::default()).unwrap();

    assert_eq!(context.language_selection, LanguageSelection::Edition);
    assert_eq!(context.language.language(), "de");
    assert_eq!(context.publication_language(), "de-de");
    assert_eq!(
        context
            .language_mismatch
            .as_ref()
            .map(|mismatch| mismatch.metadata_language.as_str()),
        Some("ro")
    );
    let summary = context.language_summary();
    assert_eq!(summary.language, "de-de");
    assert!(summary.mismatch.is_some());
}

#[test]
fn whitespace_wrapped_metadata_still_yields_the_selected_tag() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    fs::write(&book, "# Book\n\nText.").unwrap();
    fs::write(
        temp.path().join("metadata.yaml"),
        "---\ntitle: Book\nauthor: Author\nlanguage: \" en-US \"\n---\n",
    )
    .unwrap();

    let context = publication_context::for_book(&book, PublicationOptions::default()).unwrap();

    assert_eq!(context.language_selection, LanguageSelection::Metadata);
    assert_eq!(context.publication_language(), "en-us");
    assert_eq!(context.language_summary().language, "en-us");
}

#[test]
fn absent_language_is_generic_and_uses_und() {
    let (_temp, book) = book_with_metadata(None);
    let context = publication_context::for_book(&book, PublicationOptions::default()).unwrap();

    assert_eq!(context.language_selection, LanguageSelection::Absent);
    assert_eq!(context.language.support(), LanguageSupport::Generic);
    assert_eq!(context.publication_language(), "und");
}

#[test]
fn invalid_metadata_language_is_typed_and_does_not_panic() {
    let (_temp, book) = book_with_metadata(Some("not a language"));
    let context = publication_context::for_book(&book, PublicationOptions::default()).unwrap();

    assert_eq!(context.language_selection, LanguageSelection::Invalid);
    assert_eq!(context.language.support(), LanguageSupport::Generic);
    assert_eq!(
        context.invalid_metadata_language.as_deref(),
        Some("not a language")
    );
    assert_eq!(context.publication_language(), "und");
    let summary = context.language_summary();
    assert_eq!(summary.language, "und");
    assert_eq!(
        summary.invalid_metadata_language.as_deref(),
        Some("not a language")
    );
}

#[test]
fn untested_language_is_generic_and_keeps_its_true_tag() {
    let (_temp, book) = book_with_metadata(Some("fr-FR"));
    let context = publication_context::for_book(&book, PublicationOptions::default()).unwrap();

    assert_eq!(context.language_selection, LanguageSelection::Metadata);
    assert_eq!(context.language.support(), LanguageSupport::Generic);
    assert_eq!(context.language.language(), "fr");
    assert_eq!(context.publication_language(), "fr-fr");
}
