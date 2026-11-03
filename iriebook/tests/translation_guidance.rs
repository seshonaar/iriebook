//! Manual guidance: two homes, exact bytes, compare-and-swap writes, and a composition that
//! labels both levels without ever choosing between them.

use iriebook::{
    engines::translation::guidance::{BOOK_LABEL, EDITION_LABEL, compose},
    managers::translation_guidance::TranslationGuidanceManager,
    resource_access::translation_instructions::{InstructionLevel, InstructionStore},
    resource_access::translation_store::TranslationStore,
    utilities::{editorial::SnapshotId, translation::EditionManifest},
};
use std::{fs, path::PathBuf};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    source: PathBuf,
    edition: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let source = root.path().join("book");
        fs::create_dir(&source).unwrap();
        let manuscript = source.join("book.md");
        fs::write(&manuscript, "# One\nText\n").unwrap();
        let project = TranslationStore::initialize_source(&manuscript).unwrap();
        let edition = source.join("translations/english");
        fs::create_dir_all(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        Self {
            _root: root,
            source,
            edition,
        }
    }
}

#[test]
fn missing_guidance_is_absent_not_empty() {
    let f = Fixture::new();
    let view = TranslationGuidanceManager
        .read(&f.source, &f.edition)
        .unwrap();
    assert!(view.book.is_none());
    assert!(view.edition.is_none());
    assert!(view.composed.text.is_empty());
    assert!(!view.composed.has_book && !view.composed.has_edition);
}

#[test]
fn guidance_round_trips_byte_for_byte() {
    let f = Fixture::new();
    let text = "Keep the narrator dry.  \nNo trailing newline here";
    let saved = InstructionStore::write(InstructionLevel::Book, &f.source, &f.edition, None, text)
        .unwrap()
        .unwrap();
    assert_eq!(saved.text, text);
    assert_eq!(saved.hash, SnapshotId::for_text(text));

    let read = InstructionStore::read(InstructionLevel::Book, &f.source, &f.edition)
        .unwrap()
        .unwrap();
    assert_eq!(read.text, text);
    assert_eq!(read.hash, saved.hash);
}

#[test]
fn a_stale_write_is_refused() {
    let f = Fixture::new();
    let first = InstructionStore::write(
        InstructionLevel::Edition,
        &f.source,
        &f.edition,
        None,
        "First revision",
    )
    .unwrap()
    .unwrap();
    InstructionStore::write(
        InstructionLevel::Edition,
        &f.source,
        &f.edition,
        Some(&first.hash),
        "Second revision",
    )
    .unwrap();
    // The first hash is now stale: another write happened since it was read.
    let error = InstructionStore::write(
        InstructionLevel::Edition,
        &f.source,
        &f.edition,
        Some(&first.hash),
        "Third revision",
    )
    .unwrap_err();
    assert!(
        error.to_string().contains("changed since they were loaded"),
        "{error}"
    );
    let read = InstructionStore::read(InstructionLevel::Edition, &f.source, &f.edition)
        .unwrap()
        .unwrap();
    assert_eq!(read.text, "Second revision");
}

#[test]
fn writing_empty_text_removes_the_file() {
    let f = Fixture::new();
    let saved = InstructionStore::write(
        InstructionLevel::Book,
        &f.source,
        &f.edition,
        None,
        "Temporary guidance",
    )
    .unwrap()
    .unwrap();
    let removed = InstructionStore::write(
        InstructionLevel::Book,
        &f.source,
        &f.edition,
        Some(&saved.hash),
        "   \n",
    )
    .unwrap();
    assert!(removed.is_none());
    assert!(
        InstructionStore::read(InstructionLevel::Book, &f.source, &f.edition)
            .unwrap()
            .is_none()
    );
}

#[test]
fn both_levels_are_labelled_and_neither_is_chosen() {
    let f = Fixture::new();
    TranslationGuidanceManager
        .save(
            &f.source,
            &f.edition,
            InstructionLevel::Book,
            None,
            "Shared voice rules.",
        )
        .unwrap();
    let view = TranslationGuidanceManager
        .save(
            &f.source,
            &f.edition,
            InstructionLevel::Edition,
            None,
            "This edition uses Romanian names.",
        )
        .unwrap();

    assert!(view.composed.has_book && view.composed.has_edition);
    assert!(view.composed.text.contains(BOOK_LABEL));
    assert!(view.composed.text.contains(EDITION_LABEL));
    let book_at = view.composed.text.find(BOOK_LABEL).unwrap();
    let edition_at = view.composed.text.find(EDITION_LABEL).unwrap();
    assert!(
        book_at < edition_at,
        "the shared level precedes the edition"
    );
    assert!(view.composed.text.contains("Shared voice rules."));
    assert!(
        view.composed
            .text
            .contains("This edition uses Romanian names.")
    );
}

#[test]
fn writing_one_level_leaves_the_other_untouched() {
    let f = Fixture::new();
    let book = TranslationGuidanceManager
        .save(&f.source, &f.edition, InstructionLevel::Book, None, "Book")
        .unwrap();
    let book_hash = book.book.as_ref().unwrap().hash.clone();
    TranslationGuidanceManager
        .save(
            &f.source,
            &f.edition,
            InstructionLevel::Edition,
            None,
            "Edition",
        )
        .unwrap();
    let reread = TranslationGuidanceManager
        .read(&f.source, &f.edition)
        .unwrap();
    assert_eq!(reread.book.as_ref().unwrap().hash, book_hash);
    assert_eq!(reread.book.as_ref().unwrap().text, "Book");
}

#[test]
fn composition_omits_absent_levels_without_inventing_one() {
    let only_book = compose(Some("Voice."), None);
    assert!(only_book.has_book && !only_book.has_edition);
    assert!(!only_book.text.contains(EDITION_LABEL));

    let only_edition = compose(None, Some("Names."));
    assert!(!only_edition.has_book && only_edition.has_edition);
    assert!(!only_edition.text.contains(BOOK_LABEL));

    let blank = compose(Some("  \n"), Some(""));
    assert!(blank.text.is_empty());
}
