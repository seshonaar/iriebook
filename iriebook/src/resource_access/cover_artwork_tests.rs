use super::*;
use std::fs;
use tempfile::TempDir;

fn book(root: &TempDir) -> PathBuf {
    let book = root.path().join("book.md");
    fs::write(&book, "# Book").unwrap();
    book
}

#[test]
fn a_separate_raw_front_is_preferred_over_the_effective_cover() {
    let root = TempDir::new().unwrap();
    let book = book(&root);
    fs::write(root.path().join("cover.jpg"), b"effective").unwrap();
    fs::write(root.path().join("cover-art.jpg"), b"raw").unwrap();
    fs::write(root.path().join("cover-wrap.jpg"), b"wrap").unwrap();

    let artwork = resolve(&book);
    assert_eq!(artwork.front.unwrap(), root.path().join("cover-art.jpg"));
    assert_eq!(artwork.wrap.unwrap(), root.path().join("cover-wrap.jpg"));
}

#[test]
fn the_effective_cover_is_the_front_fallback_for_old_books() {
    let root = TempDir::new().unwrap();
    let book = book(&root);
    fs::write(root.path().join("cover.jpg"), b"effective").unwrap();

    let artwork = resolve(&book);
    assert_eq!(artwork.front.unwrap(), root.path().join("cover.jpg"));
    assert!(artwork.wrap.is_none());
}

#[test]
fn staging_copies_and_hashes_the_bytes_the_renderer_reads() {
    let root = TempDir::new().unwrap();
    let book = book(&root);
    fs::write(root.path().join("cover.jpg"), b"front").unwrap();
    fs::write(root.path().join("cover-wrap.jpg"), b"wrap").unwrap();
    let work = root.path().join("work");

    let staged = stage(&book, &work).unwrap();
    assert_eq!(fs::read(staged.front.as_ref().unwrap()).unwrap(), b"front");
    assert_eq!(fs::read(staged.wrap.as_ref().unwrap()).unwrap(), b"wrap");
    assert_eq!(
        staged.front_sha256,
        crate::utilities::hash::sha256_hex_bytes(b"front")
    );
    assert_eq!(
        staged.wrap_sha256,
        crate::utilities::hash::sha256_hex_bytes(b"wrap")
    );
}

#[test]
fn a_book_without_any_picture_is_refused() {
    let root = TempDir::new().unwrap();
    let book = book(&root);
    let error = stage(&book, &root.path().join("work")).unwrap_err();
    assert!(error.to_string().contains("no cover artwork"));
}
