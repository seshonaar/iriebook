//! Acceptance for book-list pinning policy and session persistence.
//!
//! Covers the real core seams independently of the inline unit tests:
//! multiple pins and full collection ordering within both blocks, refresh
//! preservation across identity path moves with the viewed book following the
//! reorder, pin toggles that keep viewed/selected state, and session JSON
//! roundtrip/legacy validation behavior.

use iriebook::utilities::types::{BookMetadata, PublicationOptions};
use iriebook_ui_common::{
    book_catalog::BookIdentity,
    book_reconciliation::{reconcile_books, restore_books, toggle_pinned_book},
    session::SessionData,
    ui_state::{BookInfo, BookPath, FolderPath},
};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn book_with(
    path: &str,
    title: &str,
    author: &str,
    series: Option<&str>,
    position: Option<u32>,
    selected: bool,
    pinned: bool,
) -> BookInfo {
    let mut book = BookInfo::new(PathBuf::from(path).into(), title.into());
    book.selected = selected;
    book.pinned = pinned;
    book.metadata = Some(BookMetadata {
        title: title.into(),
        author: author.into(),
        belongs_to_collection: series.map(str::to_owned),
        group_position: position,
        ..Default::default()
    });
    book
}

fn paths(books: &[BookInfo]) -> Vec<&str> {
    books
        .iter()
        .map(|book| book.path.as_path().to_str().unwrap())
        .collect()
}

#[test]
fn session_json_roundtrip_keeps_multiple_pins_and_legacy_sessions_default_and_validate() {
    let root = TempDir::new().unwrap();
    let first = root.path().join("first.md");
    let second = root.path().join("second.md");
    let missing = root.path().join("missing.md");
    fs::write(&first, "# First\n").unwrap();
    fs::write(&second, "# Second\n").unwrap();

    let saved = SessionData::new(
        FolderPath::from(root.path().to_path_buf()),
        vec![BookPath::from(second.clone())],
        vec![
            BookPath::from(first.clone()),
            BookPath::from(second.clone()),
            BookPath::from(missing),
        ],
        true,
        PublicationOptions::default(),
    );

    let json = serde_json::to_string_pretty(&saved).unwrap();
    let raw: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        raw["pinned_book_paths"].as_array().unwrap().len(),
        3,
        "saved session JSON must persist every pinned_book_paths entry"
    );
    let roundtripped: SessionData = serde_json::from_str(&json).unwrap();
    assert_eq!(roundtripped, saved);

    let validated = roundtripped.validate().expect("existing folder validates");
    assert_eq!(
        validated.pinned_book_paths,
        vec![
            BookPath::from(first.clone()),
            BookPath::from(second.clone())
        ],
        "validation removes only pinned paths that no longer exist"
    );
    assert_eq!(
        validated.selected_book_paths,
        vec![BookPath::from(second.clone())]
    );

    let legacy: SessionData = serde_json::from_value(serde_json::json!({
        "folder_path": root.path(),
        "selected_book_paths": [second],
        "current_book_mode": true,
        "publication_options": PublicationOptions::default(),
    }))
    .unwrap();
    assert!(
        legacy.pinned_book_paths.is_empty(),
        "legacy session files without pinned_book_paths restore with no pins"
    );
    let legacy_validated = legacy.validate().expect("legacy session still validates");
    assert!(legacy_validated.pinned_book_paths.is_empty());
    assert_eq!(
        legacy_validated.selected_book_paths,
        vec![BookPath::from(second)]
    );
}

#[test]
fn multiple_pins_sort_first_and_keep_full_collection_order_in_both_blocks() {
    let pinned_a = book_with(
        "/pinned-a",
        "Pinned None",
        "Alice",
        None,
        None,
        false,
        false,
    );
    let pinned_b = book_with(
        "/pinned-b",
        "Pinned Pos Two",
        "Alice",
        Some("Series"),
        Some(2),
        false,
        false,
    );
    let pinned_c = book_with(
        "/pinned-c",
        "Pinned Pos One A",
        "Alice",
        Some("Series"),
        Some(1),
        false,
        false,
    );
    let pinned_d = book_with(
        "/pinned-d",
        "Pinned Pos One Z",
        "Alice",
        Some("Series"),
        Some(1),
        false,
        false,
    );
    let pinned_e = book_with(
        "/pinned-e",
        "Pinned No Pos",
        "Alice",
        Some("Series"),
        None,
        false,
        false,
    );
    let pinned_f = book_with("/pinned-f", "Pinned Bob", "Bob", None, None, false, false);

    let unpinned_a = book_with(
        "/unpinned-a",
        "Unpinned None",
        "Alice",
        None,
        None,
        false,
        false,
    );
    let unpinned_b = book_with(
        "/unpinned-b",
        "Unpinned Pos Two",
        "Alice",
        Some("Series"),
        Some(2),
        false,
        false,
    );
    let unpinned_c = book_with(
        "/unpinned-c",
        "Unpinned Pos One",
        "Alice",
        Some("Series"),
        Some(1),
        false,
        false,
    );
    let unpinned_d = book_with(
        "/unpinned-d",
        "Unpinned Bob",
        "Bob",
        None,
        None,
        false,
        false,
    );

    let books = vec![
        unpinned_d, pinned_c, unpinned_a, pinned_f, pinned_e, pinned_d, unpinned_b, pinned_b,
        pinned_a, unpinned_c,
    ];
    let pinned_paths: Vec<String> = [
        "/pinned-a",
        "/pinned-b",
        "/pinned-c",
        "/pinned-d",
        "/pinned-e",
        "/pinned-f",
        "/missing-pin",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();

    let restored = restore_books(books, &[], &pinned_paths);

    assert_eq!(
        paths(&restored.books),
        vec![
            "/pinned-a",
            "/pinned-c",
            "/pinned-d",
            "/pinned-b",
            "/pinned-e",
            "/pinned-f",
            "/unpinned-a",
            "/unpinned-c",
            "/unpinned-b",
            "/unpinned-d",
        ],
        "pinned block comes first, then existing author/series/position/title order within both blocks"
    );
    for book in &restored.books {
        let expected = book
            .path
            .as_path()
            .to_str()
            .unwrap()
            .starts_with("/pinned-");
        assert_eq!(book.pinned, expected, "pin state for {:?}", book.path);
    }
}

#[test]
fn refresh_preserves_pins_selection_and_viewed_book_across_identity_path_move() {
    let mut old_moved = BookInfo::new(PathBuf::from("/old/moved.md").into(), "Moved".into());
    old_moved.selected = true;
    old_moved.pinned = true;
    old_moved.identity = BookIdentity::Original {
        source_id: Some("source-moving".into()),
        issues: vec![],
    };
    old_moved.metadata = Some(BookMetadata {
        title: "Moved".into(),
        author: "Moved Author".into(),
        ..Default::default()
    });
    let mut old_pinned = book_with(
        "/library/zeta.md",
        "Zeta",
        "Alpha Author",
        None,
        None,
        false,
        true,
    );
    old_pinned.identity = BookIdentity::Original {
        source_id: Some("source-zeta".into()),
        issues: vec![],
    };
    let previous = vec![old_moved, old_pinned];

    let mut incoming_new = book_with(
        "/library/new.md",
        "New",
        "Aardvark Author",
        None,
        None,
        false,
        false,
    );
    incoming_new.identity = BookIdentity::Original {
        source_id: Some("source-new".into()),
        issues: vec![],
    };
    let mut incoming_moved = book_with(
        "/moved/new-path.md",
        "Moved",
        "Moved Author",
        None,
        None,
        false,
        false,
    );
    incoming_moved.identity = BookIdentity::Original {
        source_id: Some("source-moving".into()),
        issues: vec![],
    };
    let mut incoming_zeta = book_with(
        "/library/zeta.md",
        "Zeta",
        "Alpha Author",
        None,
        None,
        false,
        false,
    );
    incoming_zeta.identity = BookIdentity::Original {
        source_id: Some("source-zeta".into()),
        issues: vec![],
    };

    let refreshed = reconcile_books(
        &previous,
        vec![incoming_new, incoming_moved, incoming_zeta],
        Some(0),
    );

    assert_eq!(
        paths(&refreshed.books),
        vec!["/library/zeta.md", "/moved/new-path.md", "/library/new.md"],
        "pinned books remain first and keep collection order after refresh"
    );
    let moved = refreshed
        .books
        .iter()
        .find(|book| book.path.as_path() == Path::new("/moved/new-path.md"))
        .unwrap();
    assert!(moved.pinned, "pin follows a uniquely identified path move");
    assert!(
        moved.selected,
        "selection follows the same identity across the path move"
    );
    assert!(
        refreshed
            .books
            .iter()
            .find(|book| book.path.as_path() == Path::new("/library/zeta.md"))
            .unwrap()
            .pinned
    );
    assert_eq!(
        refreshed.viewed_book_index,
        Some(1),
        "the moved viewed book follows its new sorted index"
    );
    assert_eq!(
        refreshed.books[1].path.as_path(),
        Path::new("/moved/new-path.md")
    );
    assert!(
        refreshed
            .books
            .iter()
            .find(|book| book.path.as_path() == Path::new("/library/new.md"))
            .unwrap()
            .pinned
            == false
    );
}

#[test]
fn toggling_pins_allows_multiple_pins_keeps_viewed_book_and_never_changes_selection() {
    let alpha = book_with("/alpha", "Alpha", "Alpha Author", None, None, false, false);
    let bravo = book_with("/bravo", "Bravo", "Bravo Author", None, None, true, false);
    let charlie = book_with(
        "/charlie",
        "Charlie",
        "Charlie Author",
        None,
        None,
        false,
        false,
    );

    let first = toggle_pinned_book(
        vec![alpha.clone(), bravo.clone(), charlie.clone()],
        Some(1),
        Path::new("/charlie"),
    )
    .unwrap();
    assert_eq!(paths(&first.books), vec!["/charlie", "/alpha", "/bravo"]);
    assert!(first.books[0].pinned);
    assert!(!first.books[1].pinned && !first.books[2].pinned);
    assert_eq!(
        first.books.iter().filter(|book| book.selected).count(),
        1,
        "toggling a pin must not select or deselect a book"
    );
    assert!(
        first
            .books
            .iter()
            .find(|book| book.path.as_path() == Path::new("/bravo"))
            .unwrap()
            .selected
    );
    assert_eq!(first.viewed_book_index, Some(2));
    assert_eq!(
        first.books[2].path.as_path(),
        Path::new("/bravo"),
        "viewed book follows its moved index"
    );

    let second = toggle_pinned_book(
        first.books.clone(),
        first.viewed_book_index,
        Path::new("/alpha"),
    )
    .unwrap();
    assert_eq!(paths(&second.books), vec!["/alpha", "/charlie", "/bravo"]);
    assert!(second.books[0].pinned && second.books[1].pinned);
    assert!(
        !second.books[2].pinned,
        "adding a pin leaves prior pins intact"
    );
    assert_eq!(second.viewed_book_index, Some(2));
    assert_eq!(
        second.books[2].path.as_path(),
        Path::new("/bravo"),
        "viewed book follows reordering when other books are pinned"
    );
    assert_eq!(second.books.iter().filter(|book| book.selected).count(), 1);

    let third = toggle_pinned_book(
        second.books,
        second.viewed_book_index,
        Path::new("/charlie"),
    )
    .unwrap();
    assert_eq!(paths(&third.books), vec!["/alpha", "/bravo", "/charlie"]);
    assert!(third.books[0].pinned && !third.books[1].pinned && !third.books[2].pinned);
    assert_eq!(third.viewed_book_index, Some(1));
    assert_eq!(
        third.books[1].path.as_path(),
        Path::new("/bravo"),
        "unpinning keeps the same viewed book and its selected state"
    );
    assert!(third.books[1].selected);
}
