//! Thin edition-publication adapters. Readiness, confirmation and attempt policy live in the
//! shared service and core managers.

use crate::state::AppStateHolder;
use iriebook_ui_common::publication_views::{
    PublicationAcknowledgementView, PublicationActionView, PublicationPreviewView, PublicationView,
};
use tauri::State;

fn app_state(
    state: &State<'_, AppStateHolder>,
) -> Result<std::sync::Arc<iriebook_ui_common::AppState>, String> {
    state
        .get()
        .ok_or_else(|| "App state not initialized".to_string())
}

#[tauri::command]
#[specta::specta]
pub fn publication_view(
    state: State<'_, AppStateHolder>,
    book_path: String,
    library_path: String,
) -> Result<PublicationView, String> {
    let app_state = app_state(&state)?;
    Ok(app_state
        .publication()
        .view(&book_path, &library_path, state.publication_options()))
}

#[tauri::command]
#[specta::specta]
pub fn publication_start(
    state: State<'_, AppStateHolder>,
    book_path: String,
    library_path: String,
    acknowledgement: PublicationAcknowledgementView,
) -> Result<PublicationActionView, String> {
    let app_state = app_state(&state)?;
    Ok(app_state.publication().start(
        &book_path,
        &library_path,
        state.publication_options(),
        acknowledgement,
    ))
}

#[tauri::command]
#[specta::specta]
pub fn publication_confirm(
    state: State<'_, AppStateHolder>,
    book_path: String,
    library_path: String,
    attempt_id: String,
    acknowledgement: PublicationAcknowledgementView,
) -> Result<PublicationActionView, String> {
    let app_state = app_state(&state)?;
    Ok(app_state.publication().confirm(
        &book_path,
        &library_path,
        &attempt_id,
        acknowledgement,
        state.publication_options(),
    ))
}

#[tauri::command]
#[specta::specta]
pub fn publication_resume(
    state: State<'_, AppStateHolder>,
    book_path: String,
    library_path: String,
    attempt_id: String,
) -> Result<PublicationActionView, String> {
    let app_state = app_state(&state)?;
    Ok(app_state.publication().resume(
        &book_path,
        &library_path,
        &attempt_id,
        state.publication_options(),
    ))
}

#[tauri::command]
#[specta::specta]
pub fn publication_abandon(
    state: State<'_, AppStateHolder>,
    book_path: String,
    library_path: String,
    attempt_id: String,
) -> Result<PublicationActionView, String> {
    let app_state = app_state(&state)?;
    Ok(app_state.publication().abandon(
        &book_path,
        &library_path,
        &attempt_id,
        state.publication_options(),
    ))
}

#[tauri::command]
#[specta::specta]
pub fn publication_preview(
    state: State<'_, AppStateHolder>,
    book_path: String,
    library_path: String,
) -> Result<PublicationPreviewView, String> {
    let app_state = app_state(&state)?;
    Ok(app_state.publication_preview().preview(
        &book_path,
        &library_path,
        state.publication_options(),
    ))
}
