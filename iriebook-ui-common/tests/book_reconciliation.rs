use iriebook_ui_common::{
    book_catalog::BookIdentity,
    book_reconciliation::{reconcile_books, restore_books},
    ui_state::BookInfo,
};

fn book(path: &str, title: &str, selected: bool) -> BookInfo {
    let mut book = BookInfo::new(std::path::PathBuf::from(path).into(), title.into());
    book.selected = selected;
    book
}

fn edition(path: &str, selected: bool) -> BookInfo {
    let mut book = book(path, "English", selected);
    book.identity = BookIdentity::Translation {
        edition_id: "edition-id".into(),
        source_id: "source-id".into(),
        name: "English".into(),
        source_language: "ro".into(),
        target_language: "en".into(),
        source_path: None,
        issues: vec![],
    };
    book
}

#[test]
fn refresh_preserves_current_book_and_checkboxes_across_sort_changes() {
    let source = book("/source.md", "Z original", true);
    let result = reconcile_books(
        std::slice::from_ref(&source),
        vec![
            book("/new.md", "A edition", false),
            book("/source.md", "Z original", false),
        ],
        Some(0),
    );
    assert_eq!(
        result.books[result.viewed_book_index.unwrap() as usize].path,
        source.path
    );
    assert!(result.books[1].selected);
    assert!(!result.books[0].selected);
}

#[test]
fn unambiguous_identity_follows_path_moves() {
    let result = reconcile_books(
        &[edition("/old.md", true)],
        vec![edition("/moved.md", false)],
        Some(0),
    );
    assert_eq!(result.viewed_book_index, Some(0));
    assert!(result.books[0].selected);
}

#[test]
fn registering_a_source_id_preserves_legacy_selection() {
    let old = book("/source.md", "Original", true);
    let mut registered = old.clone();
    registered.selected = false;
    registered.identity = BookIdentity::Original {
        source_id: Some("source-id".into()),
        issues: vec![],
    };
    let result = reconcile_books(&[old], vec![registered], Some(0));
    assert_eq!(result.viewed_book_index, Some(0));
    assert!(result.books[0].selected);
}

#[test]
fn duplicate_ids_never_choose_an_arbitrary_path() {
    let result = reconcile_books(
        &[edition("/old.md", true)],
        vec![edition("/one.md", false), edition("/two.md", false)],
        Some(0),
    );
    assert_eq!(result.viewed_book_index, None);
    assert!(result.books.iter().all(|b| !b.selected));
    let result = reconcile_books(
        &[edition("/same.md", true)],
        vec![edition("/same.md", false), edition("/other.md", false)],
        Some(0),
    );
    assert!(
        result
            .books
            .iter()
            .find(|b| b.path.as_path().to_str() == Some("/same.md"))
            .unwrap()
            .selected
    );
}

#[test]
fn changed_identity_at_the_same_path_is_not_the_previous_book() {
    let mut replacement = edition("/same.md", false);
    if let BookIdentity::Translation { edition_id, .. } = &mut replacement.identity {
        *edition_id = "replacement".into();
    }
    let result = reconcile_books(&[edition("/same.md", true)], vec![replacement], Some(0));
    assert_eq!(result.viewed_book_index, None);
    assert!(!result.books[0].selected);
}

#[test]
fn deleted_or_out_of_range_current_book_is_cleared() {
    assert_eq!(
        reconcile_books(&[book("/old.md", "Old", true)], vec![], Some(0)).viewed_book_index,
        None
    );
    assert_eq!(
        reconcile_books(&[], vec![book("/new.md", "New", true)], Some(99)).viewed_book_index,
        None
    );
}

#[test]
fn collection_order_is_author_series_position_then_title() {
    fn entry(
        path: &str,
        author: &str,
        series: Option<&str>,
        position: Option<u32>,
        title: &str,
    ) -> BookInfo {
        let mut b = book(path, title, false);
        b.metadata = Some(iriebook::utilities::types::BookMetadata {
            author: author.into(),
            belongs_to_collection: series.map(str::to_owned),
            group_position: position,
            title: title.into(),
            ..Default::default()
        });
        b
    }
    let result = reconcile_books(
        &[],
        vec![
            entry("/6", "Z", None, None, "A"),
            entry("/5", "A", Some("Series"), None, "A"),
            entry("/4", "A", Some("Series"), Some(u32::MAX), "A"),
            entry("/3", "A", Some("Series"), Some(1), "Z"),
            entry("/2", "A", Some("Series"), Some(1), "A"),
            entry("/1", "A", None, None, "Z"),
        ],
        None,
    );
    let paths: Vec<_> = result
        .books
        .iter()
        .map(|b| b.path.as_path().to_str().unwrap())
        .collect();
    assert_eq!(paths, ["/1", "/2", "/3", "/4", "/5", "/6"]);
}

#[test]
fn session_restoration_selects_saved_paths_and_views_first_selected_in_shared_order() {
    let result = restore_books(
        vec![book("/z", "Z", false), book("/a", "A", true)],
        &["/z".into(), "/missing".into()],
    );
    assert_eq!(result.viewed_book_index, Some(1));
    assert!(!result.books[0].selected);
    assert!(result.books[1].selected);
    assert_eq!(
        restore_books(vec![book("/a", "A", true)], &[]).viewed_book_index,
        Some(0)
    );
    assert_eq!(restore_books(vec![], &[]).viewed_book_index, None);
}
