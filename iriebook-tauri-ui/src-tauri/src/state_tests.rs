use super::AppStateHolder;
use std::{path::PathBuf, sync::Arc};

#[test]
fn refreshing_the_same_library_keeps_manager_ownership() {
    let holder = AppStateHolder::new();
    let path = PathBuf::from("/library");
    holder.initialize(path.clone()).unwrap();
    let first = holder.get().unwrap();
    holder.initialize(path).unwrap();
    assert!(Arc::ptr_eq(&first, &holder.get().unwrap()));
}

#[test]
fn switching_libraries_replaces_the_state() {
    let holder = AppStateHolder::new();
    holder.initialize(PathBuf::from("/one")).unwrap();
    let first = holder.get().unwrap();
    holder.initialize(PathBuf::from("/two")).unwrap();
    assert!(!Arc::ptr_eq(&first, &holder.get().unwrap()));
    assert!(
        first.editorial_sessions().retire_if_unowned().is_err(),
        "Old Arc must be fenced, not merely dropped from the holder"
    );
}

#[cfg(feature = "e2e-mocks")]
#[test]
fn mock_initialization_uses_the_same_owner_preservation_boundary() {
    let holder = AppStateHolder::new();
    holder.initialize_with_mocks(PathBuf::from("/one")).unwrap();
    let first = holder.get().unwrap();
    holder.initialize_with_mocks(PathBuf::from("/one")).unwrap();
    assert!(Arc::ptr_eq(&first, &holder.get().unwrap()));
    holder.initialize_with_mocks(PathBuf::from("/two")).unwrap();
    assert!(first.editorial_sessions().retire_if_unowned().is_err());
}

#[test]
fn attempted_library_replacement_keeps_the_live_owner_even_when_checkpoint_is_clean() {
    use iriebook::{
        resource_access::translation_store::TranslationStore,
        utilities::translation::EditionManifest,
    };
    use iriebook_ui_common::editorial_commands as api;
    use std::fs;
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("novel/source.md");
    let book = root.path().join("novel/translations/en/manuscript.md");
    fs::create_dir_all(book.parent().unwrap()).unwrap();
    fs::write(&source, "## One\nOriginal\n").unwrap();
    fs::write(&book, "").unwrap();
    let identity = TranslationStore::initialize_source(&source).unwrap();
    TranslationStore::create_edition(
        book.parent().unwrap(),
        &EditionManifest::new(identity.source_id, "English", "ro", "en").unwrap(),
    )
    .unwrap();
    let holder = AppStateHolder::new();
    holder.initialize(root.path().into()).unwrap();
    let first = holder.get().unwrap();
    let opened = api::open(&first.editorial_sessions(), book.to_str().unwrap()).unwrap();
    assert!(!opened.dirty);
    assert!(
        holder
            .initialize(root.path().join("another-library"))
            .is_err()
    );
    assert!(Arc::ptr_eq(&first, &holder.get().unwrap()));
    holder.initialize(root.path().into()).unwrap();
    assert_eq!(
        api::open(
            &holder.get().unwrap().editorial_sessions(),
            book.to_str().unwrap()
        )
        .unwrap()
        .revision,
        opened.revision
    );
    // A rejected switch must not retire the original owner or disable continued edits.
    api::apply(
        &first.editorial_sessions(),
        api::EditorRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
            action: api::EditorAction::Edit {
                chapter_id: opened.chapters[0].id,
                text: "Still owned".into(),
            },
        },
    )
    .unwrap();
    assert!(
        holder
            .initialize(root.path().join("another-library"))
            .is_err()
    );
    assert!(Arc::ptr_eq(&first, &holder.get().unwrap()));
}
