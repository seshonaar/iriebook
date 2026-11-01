//! An editor consults chapter generation ownership; it never holds it, and other
//! chapters stay editable while one is generating.

use iriebook::{
    managers::generation_locks::ChapterGenerationLocks,
    resource_access::translation_store::TranslationStore,
    utilities::{editorial_drafts::ChapterEdit, translation::EditionManifest},
};
use iriebook_ui_common::{
    editorial_commands as api,
    editorial_sessions::{EditorialIntent, EditorialSessions},
};
use std::{fs, path::PathBuf, sync::Arc};

fn book(root: &std::path::Path) -> PathBuf {
    let source = root.join("novel/source.md");
    let book = root.join("novel/translations/en/manuscript.md");
    fs::create_dir_all(book.parent().unwrap()).unwrap();
    fs::write(&source, "## One\nOriginal one\n\n## Two\nOriginal two\n").unwrap();
    fs::write(&book, "").unwrap();
    let id = TranslationStore::initialize_source(&source).unwrap();
    TranslationStore::create_edition(
        book.parent().unwrap(),
        &EditionManifest::new(id.source_id, "English", "ro", "en").unwrap(),
    )
    .unwrap();
    book
}

#[test]
fn editing_a_generating_chapter_is_refused_while_other_chapters_stay_editable() {
    let root = tempfile::tempdir().unwrap();
    let path = book(root.path());
    let locks = Arc::new(ChapterGenerationLocks::new());
    let sessions = EditorialSessions::new(root.path().into(), locks.clone());
    assert!(
        Arc::ptr_eq(&sessions.generation_locks(), &locks),
        "the editor must consult the injected registry, not a private copy"
    );
    let opened = api::open(&sessions, path.to_str().unwrap()).unwrap();
    assert_eq!(opened.chapters.len(), 2);
    let generating = opened.chapters[0].id;
    let other = opened.chapters[1].id;
    assert!(sessions.generating_chapters(opened.edition_id).is_empty());

    let held = locks.acquire(opened.edition_id, generating).unwrap();
    assert_eq!(
        sessions.generating_chapters(opened.edition_id),
        vec![generating]
    );

    let error = sessions
        .settle(
            opened.edition_id,
            opened.revision,
            Some(ChapterEdit {
                id: generating,
                text: "Edited while generating".into(),
            }),
            EditorialIntent::Save,
        )
        .map(|_| ())
        .unwrap_err();
    assert!(error.to_string().contains("being generated"), "{error}");

    // A different chapter in the same edition is unaffected.
    let settled = sessions
        .settle(
            opened.edition_id,
            opened.revision,
            Some(ChapterEdit {
                id: other,
                text: "Editable chapter".into(),
            }),
            EditorialIntent::Save,
        )
        .unwrap();
    assert!(settled.operation_error.is_none());

    drop(held);
    assert!(sessions.generating_chapters(opened.edition_id).is_empty());
    // Once generation releases the chapter, editing resumes normally.
    let after = sessions
        .settle(
            opened.edition_id,
            settled.view.checkpoint.revision,
            Some(ChapterEdit {
                id: generating,
                text: "Edited after release".into(),
            }),
            EditorialIntent::Save,
        )
        .unwrap();
    assert!(after.operation_error.is_none());
}
