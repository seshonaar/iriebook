//! The manual-instruction presentation seam resolves lineage, shapes views and delegates every
//! write to the existing guidance manager; it owns no instruction policy of its own.

use iriebook::resource_access::translation_store::TranslationStore;
use iriebook::utilities::translation::EditionManifest;
use iriebook_ui_common::translation_instructions::{instructions_view, save_instructions};
use std::{fs, path::PathBuf};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    library: PathBuf,
    manuscript: PathBuf,
    edition: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let source = root.path().join("book/source.md");
        fs::create_dir(source.parent().unwrap()).unwrap();
        fs::write(&source, "Sursă.\n").unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = root.path().join("english");
        fs::create_dir(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        let manuscript = edition.join("manuscript.md");
        let library = root.path().to_path_buf();
        Self {
            _root: root,
            library,
            manuscript,
            edition,
        }
    }

    fn book(&self) -> &str {
        self.manuscript.to_str().unwrap()
    }

    fn library(&self) -> &str {
        self.library.to_str().unwrap()
    }
}

#[test]
fn manual_instructions_round_trip_with_baselines() {
    let f = Fixture::new();
    let empty = instructions_view(f.book(), f.library()).unwrap();
    assert!(empty.book.is_none());
    assert!(empty.edition.is_none());

    let saved = save_instructions(f.book(), f.library(), "book", None, "Keep the irony.").unwrap();
    let book = saved.book.unwrap();
    assert_eq!(book.text, "Keep the irony.");
    let hash = book.hash;

    let saved = save_instructions(
        f.book(),
        f.library(),
        "edition",
        None,
        "Use British spelling.",
    )
    .unwrap();
    assert_eq!(saved.edition.unwrap().text, "Use British spelling.");

    let error =
        save_instructions(f.book(), f.library(), "book", Some("0"), "Changed.").unwrap_err();
    assert!(
        format!("{error:#}").contains("Snapshot reference"),
        "{error:#}"
    );
    let saved = save_instructions(
        f.book(),
        f.library(),
        "book",
        Some(&hash),
        "Keep the dry irony.",
    )
    .unwrap();
    assert_eq!(saved.book.unwrap().text, "Keep the dry irony.");
}

#[test]
fn blank_text_removes_its_home_and_unknown_levels_are_refused() {
    let f = Fixture::new();
    let saved = save_instructions(f.book(), f.library(), "book", None, "Temporary.").unwrap();
    let hash = saved.book.unwrap().hash;
    let cleared = save_instructions(f.book(), f.library(), "book", Some(&hash), "  \n").unwrap();
    assert!(cleared.book.is_none());
    assert!(
        instructions_view(f.book(), f.library())
            .unwrap()
            .book
            .is_none()
    );

    let error = save_instructions(f.book(), f.library(), "volume", None, "Text").unwrap_err();
    assert!(
        error.to_string().contains("Unknown instruction level"),
        "{error}"
    );
}

#[test]
fn a_retired_knowledge_file_is_invisible_to_the_instruction_view() {
    let f = Fixture::new();
    fs::create_dir_all(f.edition.join(".iriebook/translation")).unwrap();
    fs::write(
        f.edition.join(".iriebook/translation/knowledge.json"),
        r#"{"format_version":1,"edition_id":"retired","revision":"r","entries":[{"id":"k","status":"active","kind":{"category":"authorial_voice","text":"SENTINEL"}}]}"#,
    )
    .unwrap();
    let view = instructions_view(f.book(), f.library()).unwrap();
    assert!(view.book.is_none());
    assert!(view.edition.is_none());
}
