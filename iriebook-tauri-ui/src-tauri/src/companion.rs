//! Thin companion-text adapters. Composition, lookup, staleness and apply policy live in the
//! shared service and core managers.

use crate::state::AppStateHolder;
use iriebook_ui_common::companion_text::{
    CompanionActionView, CompanionApplyRequestView, CompanionTargetView, CompanionTextView,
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
pub fn companion_text_view(
    state: State<'_, AppStateHolder>,
    book_path: String,
    library_path: String,
) -> Result<CompanionTextView, String> {
    Ok(app_state(&state)?
        .companion_text()
        .view(&book_path, &library_path))
}

#[tauri::command]
#[specta::specta]
pub async fn companion_text_generate(
    state: State<'_, AppStateHolder>,
    book_path: String,
    library_path: String,
    target: CompanionTargetView,
) -> Result<CompanionActionView, String> {
    let service = app_state(&state)?.companion_text();
    Ok(service.generate(&book_path, &library_path, target).await)
}

#[tauri::command]
#[specta::specta]
pub fn companion_text_apply(
    state: State<'_, AppStateHolder>,
    book_path: String,
    library_path: String,
    request: CompanionApplyRequestView,
) -> Result<CompanionActionView, String> {
    Ok(app_state(&state)?
        .companion_text()
        .apply(&book_path, &library_path, request))
}

#[tauri::command]
#[specta::specta]
pub fn companion_text_reject(
    state: State<'_, AppStateHolder>,
    book_path: String,
    library_path: String,
    proposal_id: String,
) -> Result<CompanionActionView, String> {
    Ok(app_state(&state)?
        .companion_text()
        .reject(&book_path, &library_path, &proposal_id))
}
