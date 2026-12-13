use super::*;
use std::fs;
use tempfile::TempDir;

fn book(directory: &TempDir) -> PathBuf {
    let book = directory.path().join("book.md");
    fs::write(&book, b"# Book").unwrap();
    book
}

fn write_edge(book: &Path, edge: PrintedEdge, bytes: &[u8]) {
    fs::write(
        crate::resource_access::file::get_book_folder(book).join(file_name(edge)),
        bytes,
    )
    .unwrap();
}

#[test]
fn all_three_edge_pictures_are_required_together() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    write_edge(&book, PrintedEdge::Top, b"top");
    write_edge(&book, PrintedEdge::Side, b"side");

    let artwork = resolve(&book);
    assert!(!artwork.all_present());
    assert!(
        stage(&book, &directory.path().join("staged"))
            .unwrap()
            .is_none()
    );
}

#[test]
fn a_complete_set_stages_and_hashes_the_same_bytes() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    write_edge(&book, PrintedEdge::Top, b"top-bytes");
    write_edge(&book, PrintedEdge::Side, b"side-bytes");
    write_edge(&book, PrintedEdge::Bottom, b"bottom-bytes");

    let staged = stage(&book, &directory.path().join("staged"))
        .unwrap()
        .expect("a complete set stages");

    assert_eq!(fs::read(&staged.top).unwrap(), b"top-bytes");
    assert_eq!(fs::read(&staged.side).unwrap(), b"side-bytes");
    assert_eq!(fs::read(&staged.bottom).unwrap(), b"bottom-bytes");
    assert_eq!(
        staged.digests,
        PrintedEdgeDigests {
            top_sha256: sha256_hex_bytes(b"top-bytes"),
            side_sha256: sha256_hex_bytes(b"side-bytes"),
            bottom_sha256: sha256_hex_bytes(b"bottom-bytes"),
        }
    );
}

#[test]
fn digests_are_empty_for_missing_pictures() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    write_edge(&book, PrintedEdge::Side, b"side-bytes");

    let digests = digests(&book);
    assert!(digests.top_sha256.is_empty());
    assert!(!digests.side_sha256.is_empty());
    assert!(digests.bottom_sha256.is_empty());
}

#[test]
fn every_edge_names_its_own_slot_and_file() {
    assert_eq!(slot(PrintedEdge::Top), ArtworkSlot::EdgeTop);
    assert_eq!(slot(PrintedEdge::Side), ArtworkSlot::EdgeSide);
    assert_eq!(slot(PrintedEdge::Bottom), ArtworkSlot::EdgeBottom);
    assert_eq!(file_name(PrintedEdge::Top), "cover-edge-top.jpg");
    assert_eq!(file_name(PrintedEdge::Side), "cover-edge-side.jpg");
    assert_eq!(file_name(PrintedEdge::Bottom), "cover-edge-bottom.jpg");
}
