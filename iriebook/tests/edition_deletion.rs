use iriebook::{
    managers::edition_manager::{CreateEditionRequest, EditionManager},
    resource_access::file,
};
use std::fs;
use tempfile::TempDir;

fn request(folder: &str) -> CreateEditionRequest {
    CreateEditionRequest {
        folder_name: Some(folder.into()),
        name: folder.into(),
        source_language: "ro".into(),
        target_language: "en".into(),
    }
}

#[test]
fn source_deletion_cannot_recursively_remove_nested_editions() {
    let root = TempDir::new().unwrap();
    let source = root.path().join("original.md");
    fs::write(&source, "Original").unwrap();
    let edition = EditionManager::create_edition(&source, request("english")).unwrap();
    let sibling = EditionManager::create_edition(&source, request("second-english")).unwrap();
    fs::write(&edition.manuscript_path, "Precious translation").unwrap();
    assert!(file::delete_book_folder(&source).is_err());
    assert_eq!(
        fs::read_to_string(&edition.manuscript_path).unwrap(),
        "Precious translation"
    );
    assert!(source.exists());
    file::delete_book_folder(&edition.manuscript_path).unwrap();
    assert!(source.exists());
    assert!(!edition.manuscript_path.exists());
    assert!(sibling.manuscript_path.exists());
    assert!(file::delete_book_folder(&source).is_err());
}

#[test]
fn manually_moved_nested_editions_remain_protected() {
    let root = TempDir::new().unwrap();
    let source = root.path().join("original.md");
    fs::write(&source, "Original").unwrap();
    let edition = EditionManager::create_edition(&source, request("english")).unwrap();
    let moved = root.path().join("relocated-edition");
    fs::rename(edition.manuscript_path.parent().unwrap(), &moved).unwrap();
    assert!(file::delete_book_folder(&source).is_err());
    assert!(moved.join("manuscript.md").exists());
}

#[test]
fn incomplete_creations_and_auxiliary_paths_cannot_bypass_deletion_safeguards() {
    let root = TempDir::new().unwrap();
    let source = root.path().join("original.md");
    fs::write(&source, "Original").unwrap();
    let edition = EditionManager::create_edition(&source, request("english")).unwrap();
    let auxiliary = edition.manuscript_path.parent().unwrap().join("notes.md");
    fs::write(&auxiliary, "Notes").unwrap();
    assert!(file::delete_book_folder(&auxiliary).is_err());
    assert!(edition.manuscript_path.exists());
    file::delete_book_folder(&edition.manuscript_path).unwrap();
    let pending = root.path().join("translations/pending");
    fs::create_dir(&pending).unwrap();
    fs::write(pending.join("precious.txt"), "Recovery work").unwrap();
    assert!(file::delete_book_folder(&source).is_err());
    assert_eq!(
        fs::read_to_string(pending.join("precious.txt")).unwrap(),
        "Recovery work"
    );
}
