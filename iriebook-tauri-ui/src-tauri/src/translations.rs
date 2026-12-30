//! Thin translation catalog and creation adapters.

use crate::state::AppStateHolder;
use iriebook_ui_common::{
    BookInfo,
    book_catalog::{BookListView, book_list_view},
    edition_operations::{
        EditionCreationRequest, EditionCreationResult, create_edition_with_rescan,
    },
};
use std::path::Path;
use tauri::State;

#[tauri::command]
#[specta::specta]
pub fn reconcile_book_collection(
    previous: Vec<BookInfo>,
    incoming: Vec<BookInfo>,
    viewed_index: Option<u32>,
) -> iriebook_ui_common::book_reconciliation::ReconciledBooks {
    iriebook_ui_common::book_reconciliation::reconcile_books(&previous, incoming, viewed_index)
}

#[tauri::command]
#[specta::specta]
pub fn restore_book_collection(
    books: Vec<BookInfo>,
    selected_paths: Vec<String>,
    pinned_paths: Vec<String>,
) -> iriebook_ui_common::book_reconciliation::ReconciledBooks {
    iriebook_ui_common::book_reconciliation::restore_books(books, &selected_paths, &pinned_paths)
}

#[tauri::command]
#[specta::specta]
pub fn toggle_book_pin(
    books: Vec<BookInfo>,
    viewed_index: Option<u32>,
    book_path: String,
) -> Result<iriebook_ui_common::book_reconciliation::ReconciledBooks, String> {
    iriebook_ui_common::book_reconciliation::toggle_pinned_book(
        books,
        viewed_index,
        Path::new(&book_path),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub fn get_book_list_view(books: Vec<BookInfo>, filter: String) -> Result<BookListView, String> {
    book_list_view(&books, &filter).map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub fn create_translation_edition(
    state: State<AppStateHolder>,
    source_path: String,
    request: EditionCreationRequest,
) -> Result<EditionCreationResult, String> {
    let state = state.get().ok_or("App state not initialized")?;
    create_edition_with_rescan(&state, Path::new(&source_path), request)
        .map_err(|e| format!("{e:#}"))
}
