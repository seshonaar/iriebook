use iriebook_ui_common::delete_book_with_rescan;
use std::fs;
use tempfile::TempDir;

#[test]
fn lexical_prefix_does_not_authorize_traversal_outside_the_library() {
    let root = TempDir::new().unwrap();
    let library = root.path().join("library");
    let outside = root.path().join("outside");
    fs::create_dir_all(library.join("inside")).unwrap();
    fs::create_dir(&outside).unwrap();
    let book = outside.join("novel.md");
    fs::write(&book, "Preserve outside manuscript").unwrap();
    let disguised = library.join("inside/../../outside/novel.md");
    assert!(delete_book_with_rescan(&disguised, &library).is_err());
    assert_eq!(
        fs::read_to_string(book).unwrap(),
        "Preserve outside manuscript"
    );
}

#[cfg(unix)]
#[test]
fn symlinked_ancestors_cannot_authorize_deletion_outside_the_library() {
    let root = TempDir::new().unwrap();
    let library = root.path().join("library");
    let outside = root.path().join("outside");
    fs::create_dir(&library).unwrap();
    fs::create_dir_all(outside.join("book")).unwrap();
    let book = outside.join("book/novel.md");
    fs::write(&book, "Preserve outside manuscript").unwrap();
    std::os::unix::fs::symlink(&outside, library.join("linked")).unwrap();
    assert!(delete_book_with_rescan(&library.join("linked/book/novel.md"), &library).is_err());
    assert!(book.exists());
}
