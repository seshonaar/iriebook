//! Deterministic M1 create → discover/filter → Save → clone journey using real Git.

use iriebook::managers::repository_manager::SaveResult;
use iriebook::resource_access::file;
use iriebook_ui_common::{
    AppState,
    book_catalog::{BookIdentity, book_list_view},
    edition_operations::{EditionCreationRequest, create_edition_with_rescan},
    scan_for_books,
};
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

fn git(path: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[tokio::test]
async fn an_edition_can_be_created_filtered_saved_and_continued_from_another_clone() {
    let root = TempDir::new().unwrap();
    git(
        root.path(),
        &["init", "--bare", "--initial-branch=main", "remote"],
    );
    git(root.path(), &["clone", "remote", "library"]);
    let library = root.path().join("library");
    git(&library, &["config", "user.name", "Edition Journey"]);
    git(&library, &["config", "user.email", "journey@example.test"]);
    let original = library.join("novel/original.md");
    fs::create_dir(original.parent().unwrap()).unwrap();
    fs::write(&original, "## First chapter\nOriginal prose").unwrap();
    fs::write(
        original.parent().unwrap().join("metadata.yaml"),
        "title: Original title\nauthor: Original author\nlanguage: ro\ncover-image: cover.jpg\n",
    )
    .unwrap();
    fs::write(
        original.parent().unwrap().join("cover.jpg"),
        b"Original cover",
    )
    .unwrap();
    git(&library, &["add", "."]);
    git(&library, &["commit", "-m", "Initial original"]);
    git(&library, &["push", "origin", "main"]);

    let state = AppState::new(library.clone());
    let result = create_edition_with_rescan(
        &state,
        &original,
        EditionCreationRequest {
            folder_name: Some("english".into()),
            name: "Literary English".into(),
            source_language: "ro".into(),
            target_language: "en".into(),
        },
    )
    .unwrap();
    let filtered = book_list_view(&result.books, "language:en").unwrap();
    assert_eq!(filtered.indices.len(), 1);
    let edition = &result.books[filtered.indices[0] as usize];
    let identity = edition.identity.clone();
    file::write_file(
        edition.path.as_path(),
        "## First chapter\nEdited translation",
    )
    .unwrap();
    let mut metadata = edition.metadata.clone().unwrap();
    metadata.title = "Independent edition title".into();
    file::save_metadata(edition.path.as_path(), &metadata).unwrap();
    fs::write(
        edition.path.as_path().parent().unwrap().join("cover.jpg"),
        b"Independent edition cover",
    )
    .unwrap();
    assert_eq!(
        state
            .repository_manager()
            .save_workspace(&library, "Create and edit translation edition", "")
            .await
            .unwrap(),
        SaveResult::SavedAndPushed
    );
    assert!(!git(&library, &["ls-files"]).contains(".write.lock"));

    git(root.path(), &["clone", "remote", "continuation"]);
    let clone = root.path().join("continuation");
    let books = scan_for_books(&clone).unwrap();
    assert_eq!(books.len(), 2);
    let filtered = book_list_view(&books, "language:en").unwrap();
    assert_eq!(filtered.indices.len(), 1);
    let continued = &books[filtered.indices[0] as usize];
    assert_eq!(
        fs::read_to_string(continued.path.as_path()).unwrap(),
        "## First chapter\nEdited translation"
    );
    assert_eq!(
        continued.metadata.as_ref().unwrap().title,
        "Independent edition title"
    );
    assert_eq!(
        fs::read(continued.path.as_path().parent().unwrap().join("cover.jpg")).unwrap(),
        b"Independent edition cover"
    );
    assert_eq!(
        file::load_metadata(&clone.join("novel/original.md"))
            .unwrap()
            .unwrap()
            .title,
        "Original title"
    );
    match (&identity, &continued.identity) {
        (
            BookIdentity::Translation {
                edition_id: before,
                source_id: before_source,
                ..
            },
            BookIdentity::Translation {
                edition_id,
                source_id,
                source_path,
                issues,
                ..
            },
        ) => {
            assert_eq!(before, edition_id);
            assert_eq!(before_source, source_id);
            assert_eq!(
                source_path.as_deref(),
                Some(clone.join("novel/original.md").as_path())
            );
            assert!(issues.is_empty());
        }
        _ => panic!("Expected a translation before and after cloning"),
    }
}
