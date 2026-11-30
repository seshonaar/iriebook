use iriebook::managers::edition_manager::{CreateEditionRequest, EditionManager};
use iriebook_ui_common::{
    book_catalog::{BookIdentity, LineageIssue, book_list_view},
    scan_for_books,
};
use std::fs;
use tempfile::TempDir;

fn request(folder: &str, language: &str) -> CreateEditionRequest {
    CreateEditionRequest {
        folder_name: Some(folder.into()),
        name: folder.into(),
        source_language: "ro".into(),
        target_language: language.into(),
    }
}

#[test]
fn catalog_classifies_originals_and_named_editions_and_filters_without_mutating_selections() {
    let root = TempDir::new().unwrap();
    let folder = root.path().join("original");
    fs::create_dir(&folder).unwrap();
    let source = folder.join("original.md");
    fs::write(&source, "Original").unwrap();
    EditionManager::create_edition(&source, request("first", "en")).unwrap();
    EditionManager::create_edition(&source, request("second", "EN")).unwrap();
    EditionManager::create_edition(&source, request("german", "de")).unwrap();
    let mut books = scan_for_books(root.path()).unwrap();
    assert_eq!(books.len(), 4);
    books[0].selected = true;
    let baseline = books.clone();
    let en = book_list_view(&books, "language:EN").unwrap();
    assert_eq!(en.indices.len(), 2);
    assert_eq!(en.languages, ["de", "en"]);
    assert_eq!(
        book_list_view(&books, "originals").unwrap().indices.len(),
        1
    );
    assert_eq!(
        book_list_view(&books, "translations")
            .unwrap()
            .indices
            .len(),
        3
    );
    assert_eq!(book_list_view(&books, "all").unwrap().indices.len(), 4);
    assert_eq!(books, baseline);
    for book in &books {
        if let BookIdentity::Translation {
            source_path,
            issues,
            ..
        } = &book.identity
        {
            assert_eq!(source_path.as_deref(), Some(source.as_path()));
            assert!(issues.is_empty());
            assert!(book.google_docs_sync_info.is_none());
        }
    }
}

#[test]
fn duplicate_edition_ids_and_ambiguous_or_missing_sources_are_visible_diagnostics() {
    let root = TempDir::new().unwrap();
    let folder = root.path().join("original");
    fs::create_dir(&folder).unwrap();
    let source = folder.join("original.md");
    fs::write(&source, "Original").unwrap();
    let created = EditionManager::create_edition(&source, request("english", "en")).unwrap();
    let duplicate = root.path().join("duplicate");
    fs::create_dir_all(duplicate.join(".iriebook/translation")).unwrap();
    fs::copy(
        created
            .manuscript_path
            .parent()
            .unwrap()
            .join(".iriebook/translation/edition.json"),
        duplicate.join(".iriebook/translation/edition.json"),
    )
    .unwrap();
    fs::write(duplicate.join("manuscript.md"), "Independent draft").unwrap();
    let other_source = root.path().join("other-source");
    fs::create_dir_all(other_source.join(".iriebook/translations")).unwrap();
    fs::copy(
        folder.join(".iriebook/translations/project.json"),
        other_source.join(".iriebook/translations/project.json"),
    )
    .unwrap();
    fs::write(other_source.join("original.md"), "Another source").unwrap();
    let books = scan_for_books(root.path()).unwrap();
    for book in &books {
        if let BookIdentity::Translation {
            issues,
            source_path,
            ..
        } = &book.identity
        {
            assert!(issues.contains(&LineageIssue::DuplicateEditionId));
            assert!(issues.contains(&LineageIssue::AmbiguousSource));
            assert!(source_path.is_none());
        }
    }
    fs::remove_file(folder.join(".iriebook/translations/project.json")).unwrap();
    fs::remove_file(other_source.join(".iriebook/translations/project.json")).unwrap();
    let books = scan_for_books(root.path()).unwrap();
    assert!(books.iter().any(|b| matches!(&b.identity, BookIdentity::Translation { issues, .. } if issues.contains(&LineageIssue::MissingSource))));
}

#[test]
fn merge_result_with_both_source_and_edition_roles_is_not_treated_as_valid() {
    let root = TempDir::new().unwrap();
    let folder = root.path().join("original");
    fs::create_dir(&folder).unwrap();
    let source = folder.join("original.md");
    fs::write(&source, "Original").unwrap();
    let created = EditionManager::create_edition(&source, request("english", "en")).unwrap();
    let edition = created.manuscript_path.parent().unwrap();
    fs::create_dir_all(edition.join(".iriebook/translations")).unwrap();
    fs::copy(
        folder.join(".iriebook/translations/project.json"),
        edition.join(".iriebook/translations/project.json"),
    )
    .unwrap();
    assert!(scan_for_books(root.path()).is_err());
    assert!(created.manuscript_path.exists());
}
