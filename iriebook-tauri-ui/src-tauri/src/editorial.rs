//! Thin replaceable desktop transport for cached shared editorial sessions.

use crate::state::AppStateHolder;
use iriebook_ui_common::editorial_commands::{self as api, *};
use tauri::State;

#[tauri::command]
#[specta::specta]
pub fn editorial_live_recovery(
    state: State<AppStateHolder>,
    library_path: String,
    request: EditorLiveRequest,
) -> Result<EditorOpening, String> {
    let state = state.for_library(Some(&library_path))?;
    api::live_recovery(&state.editorial_sessions(), request).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn editorial_switch_library(
    app: tauri::AppHandle,
    state: State<AppStateHolder>,
    request: iriebook_ui_common::editorial_libraries::EditorLibrarySwitchRequest,
) -> Result<iriebook_ui_common::editorial_libraries::EditorLibrarySwitchResult, String> {
    let result = state.switch_library(request)?;
    crate::books::bind_cover_events(&app, &state);
    Ok(result)
}

#[tauri::command]
#[specta::specta]
pub fn editorial_reconnect(
    state: State<AppStateHolder>,
    library_path: String,
    request: EditorReconnectRequest,
) -> Result<EditorWorkspace, String> {
    let state = state.for_library(Some(&library_path))?;
    api::reconnect(&state.editorial_sessions(), request).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
#[specta::specta]
pub async fn editorial_git_save(
    state: State<'_, AppStateHolder>,
    request: iriebook_ui_common::editorial_git::EditorGitRequest,
) -> Result<iriebook_ui_common::editorial_git::EditorGitResult, String> {
    let state = state.get().ok_or("App state not initialized")?;
    iriebook_ui_common::editorial_git::save(
        &state.editorial_sessions(),
        request,
        state.repository_manager().as_ref(),
    )
    .await
    .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn editorial_inspect_open(
    state: State<AppStateHolder>,
    book_path: String,
) -> Result<EditorOpening, String> {
    let state = state.get().ok_or("App state not initialized")?;
    api::inspect_open(&state.editorial_sessions(), &book_path).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn editorial_recover_open(
    state: State<AppStateHolder>,
    book_path: String,
) -> Result<EditorOpening, String> {
    let state = state.get().ok_or("App state not initialized")?;
    api::recover_open(&state.editorial_sessions(), &book_path).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn editorial_open(
    state: State<AppStateHolder>,
    book_path: String,
) -> Result<EditorWorkspace, String> {
    let state = state.get().ok_or("App state not initialized")?;
    api::open(&state.editorial_sessions(), &book_path).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn editorial_checkpoints(
    state: State<AppStateHolder>,
    book_path: String,
) -> Result<Vec<EditorCheckpoint>, String> {
    let state = state.get().ok_or("App state not initialized")?;
    api::checkpoints(&state.editorial_sessions(), &book_path).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn editorial_resume(
    state: State<AppStateHolder>,
    book_path: String,
    checkpoint_id: String,
) -> Result<EditorWorkspace, String> {
    let state = state.get().ok_or("App state not initialized")?;
    api::resume(&state.editorial_sessions(), &book_path, &checkpoint_id)
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn editorial_apply(
    state: State<AppStateHolder>,
    request: EditorRequest,
    library_path: Option<String>,
) -> Result<EditorWorkspace, String> {
    let state = state.for_library(library_path.as_deref())?;
    api::apply(&state.editorial_sessions(), request).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn editorial_settle(
    state: State<AppStateHolder>,
    request: EditorWriteRequest,
    library_path: Option<String>,
) -> Result<EditorWriteResult, String> {
    let state = state.for_library(library_path.as_deref())?;
    api::settle(&state.editorial_sessions(), request).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn editorial_source_preview(
    state: State<AppStateHolder>,
    request: EditorReviewRequest,
    library_path: Option<String>,
) -> Result<EditorSourcePreview, String> {
    let state = state.for_library(library_path.as_deref())?;
    api::source_preview(&state.editorial_sessions(), request).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn editorial_source_plan(
    state: State<AppStateHolder>,
    request: EditorReviewRequest,
    assignments: Vec<EditorAssignment>,
    library_path: Option<String>,
) -> Result<EditorSourcePlan, String> {
    let state = state.for_library(library_path.as_deref())?;
    api::source_plan(&state.editorial_sessions(), request, assignments)
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn editorial_recover(state: State<AppStateHolder>, book_path: String) -> Result<(), String> {
    let state = state.get().ok_or("App state not initialized")?;
    api::recover(&state.editorial_sessions(), &book_path).map_err(|e| format!("{e:#}"))
}
