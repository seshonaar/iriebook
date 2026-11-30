use iriebook_ui_common::{
    AppState,
    edition_operations::{EditionCreationRequest, create_edition_with_rescan},
};
use std::{fs, sync::Arc};
use tempfile::TempDir;

fn request() -> EditionCreationRequest {
    EditionCreationRequest {
        folder_name: Some("english".into()),
        name: "Literary English".into(),
        source_language: "ro".into(),
        target_language: "en".into(),
    }
}

#[test]
fn creation_uses_cached_manager_and_returns_a_classified_rescan() {
    let root = TempDir::new().unwrap();
    let folder = root.path().join("original");
    fs::create_dir(&folder).unwrap();
    let source = folder.join("novel.md");
    fs::write(&source, "Original").unwrap();
    let state = AppState::new(root.path().to_path_buf());
    assert!(Arc::ptr_eq(
        &state.edition_manager(),
        &state.edition_manager()
    ));
    let automatic = serde_json::from_value(serde_json::json!({
        "name": "Literary English",
        "source_language": "ro",
        "target_language": "en"
    }))
    .unwrap();
    let result = create_edition_with_rescan(&state, &source, automatic).unwrap();
    assert_eq!(
        std::path::Path::new(&result.created_path),
        folder.join("translations/en/manuscript.md")
    );
    assert_eq!(result.books.len(), 2);
    assert!(
        result
            .books
            .iter()
            .any(|b| b.path.as_path().to_string_lossy() == result.created_path)
    );
    assert!(result.books.iter().all(|b| !b.selected));
}

#[test]
fn creation_refuses_sources_outside_the_workspace_or_absent_from_discovery() {
    let root = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    let source = outside.path().join("novel.md");
    fs::write(&source, "Original").unwrap();
    let state = AppState::new(root.path().to_path_buf());
    assert!(create_edition_with_rescan(&state, &source, request()).is_err());
    assert!(!outside.path().join("translations").exists());
    let root_file = root.path().join("not-a-discovered-book.md");
    fs::write(&root_file, "Notes").unwrap();
    assert!(create_edition_with_rescan(&state, &root_file, request()).is_err());
}
