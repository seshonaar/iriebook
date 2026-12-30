//! Acceptance for the tracked book-list pinning contract in
//! `docs/book-list-pinning.md`.

use std::fs;
use std::path::Path;

fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn pinning_contract_documents_persistence_ordering_gesture_and_restoration() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let docs = fs::read_to_string(root.join("docs/book-list-pinning.md"))
        .expect("read docs/book-list-pinning.md");
    let docs = collapsed(&docs);

    for expected in [
        "# Book-list pinning",
        "Pinning keeps selected books at the top of the main book list.",
        "Pins are unversioned user state: they are stored in the local session file as `pinned_book_paths`, never in a book folder, manuscript metadata, or Git.",
        "Multiple books may be pinned. Pinning or unpinning one book toggles only that book.",
        "The collection is ordered with pinned books first, then unpinned books. Within both blocks, the existing collection order is preserved: author, collection (series), group position, then title.",
        "A pin change immediately reorders the list while keeping the currently viewed book pointed at the same book. Clicking the pin control does not open or select the book.",
        "The pin control is revealed on row hover or keyboard focus. A pinned row keeps a filled pin marker visible without hovering.",
        "Refreshing or rescanning the library preserves pin state for matching books, including books whose path moved when their registered identity still matches.",
        "Session restoration applies saved pins before ordering the collection. Legacy session files without a pinned-books field restore with no pins. Pinned paths that no longer exist are ignored and removed on session validation.",
    ] {
        assert!(
            docs.contains(expected),
            "docs/book-list-pinning.md must document {expected:?}"
        );
    }
}
