//! Framework-independent collection continuity rules, shared by any UI implementation.

use crate::{book_catalog::BookIdentity, ui_state::BookInfo};
use serde::Serialize;
use specta::Type;

#[derive(Debug, Clone, Serialize, Type)]
pub struct ReconciledBooks {
    pub books: Vec<BookInfo>,
    pub viewed_book_index: Option<u32>,
}

fn identity(book: &BookInfo) -> Option<(&str, &str)> {
    match &book.identity {
        BookIdentity::Translation { edition_id, .. } => Some(("edition", edition_id)),
        BookIdentity::Original { source_id, .. } => source_id.as_deref().map(|id| ("source", id)),
    }
}

fn counterpart<'a>(
    book: &BookInfo,
    from: &[BookInfo],
    into: &'a [BookInfo],
) -> Option<&'a BookInfo> {
    let id = identity(book);
    if let Some(id) = id {
        let mut candidates = into.iter().filter(|b| identity(b) == Some(id));
        let first = candidates.next();
        if first.is_some()
            && candidates.next().is_none()
            && from.iter().filter(|b| identity(b) == Some(id)).count() == 1
        {
            return first;
        }
    }
    into.iter().find(|b| {
        b.path == book.path && (id.is_none() || identity(b).is_none() || identity(b) == id)
    })
}

/// Preserve independent processing checkboxes and the current book across discovery.
/// Identity wins only when unique on both sides; legacy registration and duplicates
/// may use the same path, but a conflicting registered identity never does.
pub fn reconcile_books(
    previous: &[BookInfo],
    mut incoming: Vec<BookInfo>,
    viewed_index: Option<u32>,
) -> ReconciledBooks {
    // Match against the original incoming snapshot, before sorting or changing flags.
    let selections: Vec<_> = incoming
        .iter()
        .map(|book| {
            counterpart(book, &incoming, previous)
                .map(|old| old.selected)
                .unwrap_or(book.selected)
        })
        .collect();
    for (book, selected) in incoming.iter_mut().zip(selections) {
        book.selected = selected;
    }
    incoming.sort_by(|a, b| {
        // Explicit comparisons keep sorting deterministic across desktop/web locales.
        a.metadata
            .as_ref()
            .map(|m| m.author.as_str())
            .unwrap_or("")
            .cmp(b.metadata.as_ref().map(|m| m.author.as_str()).unwrap_or(""))
            .then_with(|| {
                a.metadata
                    .as_ref()
                    .and_then(|m| m.belongs_to_collection.as_deref())
                    .unwrap_or("")
                    .cmp(
                        b.metadata
                            .as_ref()
                            .and_then(|m| m.belongs_to_collection.as_deref())
                            .unwrap_or(""),
                    )
            })
            .then_with(|| {
                a.metadata
                    .as_ref()
                    .and_then(|m| m.group_position)
                    .map(u64::from)
                    .unwrap_or(u64::MAX)
                    .cmp(
                        &b.metadata
                            .as_ref()
                            .and_then(|m| m.group_position)
                            .map(u64::from)
                            .unwrap_or(u64::MAX),
                    )
            })
            .then_with(|| title(a).cmp(title(b)))
    });
    let viewed_book_index = viewed_index
        .and_then(|index| previous.get(index as usize))
        .and_then(|book| counterpart(book, previous, &incoming))
        .and_then(|current| incoming.iter().position(|b| std::ptr::eq(b, current)))
        .and_then(|index| u32::try_from(index).ok());
    ReconciledBooks {
        books: incoming,
        viewed_book_index,
    }
}

fn title(book: &BookInfo) -> &str {
    book.metadata
        .as_ref()
        .map(|m| m.title.as_str())
        .filter(|title| !title.is_empty())
        .unwrap_or(&book.display_name)
}

/// Restore a saved session using the same ordering as subsequent refreshes.
pub fn restore_books(mut books: Vec<BookInfo>, selected_paths: &[String]) -> ReconciledBooks {
    for book in &mut books {
        book.selected = selected_paths
            .iter()
            .any(|path| book.path.as_path() == std::path::Path::new(path));
    }
    let mut result = reconcile_books(&[], books, None);
    result.viewed_book_index = result
        .books
        .iter()
        .position(|book| book.selected)
        .or_else(|| (!result.books.is_empty()).then_some(0))
        .and_then(|index| u32::try_from(index).ok());
    result
}
