//! Thin replaceable desktop transport for cached shared editorial sessions.

use crate::state::AppStateHolder;
use iriebook_ui_common::editorial_commands::{self as api, *};
use tauri::State;

#[tauri::command]
#[specta::specta]
pub async fn editorial_get_latest(
    state: State<'_, AppStateHolder>,
    request: iriebook_ui_common::editorial_sync::EditorLatestRequest,
) -> Result<iriebook_ui_common::editorial_git::EditorGitResult, String> {
    let state = state.get().ok_or("App state not initialized")?;
    iriebook_ui_common::editorial_sync::latest(
        &state.editorial_sessions(),
        request,
        state.repository_manager().as_ref(),
    )
    .await
    .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn editorial_inspect_library_status(
    state: State<AppStateHolder>,
) -> Result<iriebook_ui_common::editorial_libraries::EditorLibraryStatus, String> {
    state.inspect_library_status()
}

#[tauri::command]
#[specta::specta]
pub fn editorial_confirm_library_status(
    state: State<AppStateHolder>,
    status: iriebook_ui_common::editorial_libraries::EditorLibraryStatus,
    displayed_library: String,
) -> Result<iriebook_ui_common::editorial_libraries::EditorLibraryAttachment, String> {
    state.confirm_library_status(status, displayed_library)
}

#[tauri::command]
#[specta::specta]
pub async fn editorial_inspect_status(
    state: State<'_, AppStateHolder>,
    library_path: String,
    request: EditorStatusQuery,
) -> Result<EditorSessionStatus, String> {
    let state = state.for_library(Some(&library_path))?;
    crate::blocking::run("editorial status", move || {
        api::inspect_status(&state.editorial_sessions(), request.edition_id)
            .map_err(|e| format!("{e:#}"))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn editorial_confirm_status(
    state: State<'_, AppStateHolder>,
    library_path: String,
    request: EditorStatusConfirmation,
) -> Result<EditorSessionStatus, String> {
    let state = state.for_library(Some(&library_path))?;
    crate::blocking::run("editorial status", move || {
        api::confirm_status(&state.editorial_sessions(), request).map_err(|e| format!("{e:#}"))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn editorial_live_recovery(
    state: State<'_, AppStateHolder>,
    library_path: String,
    request: EditorLiveRequest,
) -> Result<EditorOpening, String> {
    let state = state.for_library(Some(&library_path))?;
    crate::blocking::run("editorial recovery", move || {
        api::live_recovery(&state.editorial_sessions(), request).map_err(|e| format!("{e:#}"))
    })
    .await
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
pub async fn editorial_reconnect(
    state: State<'_, AppStateHolder>,
    library_path: String,
    request: EditorReconnectRequest,
) -> Result<EditorWorkspace, String> {
    let state = state.for_library(Some(&library_path))?;
    crate::blocking::run("editorial reconnect", move || {
        api::reconnect(&state.editorial_sessions(), request).map_err(|e| format!("{e:#}"))
    })
    .await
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
pub async fn editorial_inspect_open(
    state: State<'_, AppStateHolder>,
    book_path: String,
) -> Result<EditorOpening, String> {
    let state = state.get().ok_or("App state not initialized")?;
    crate::blocking::run("editorial opening", move || {
        api::inspect_open(&state.editorial_sessions(), &book_path).map_err(|e| format!("{e:#}"))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn editorial_recover_open(
    state: State<'_, AppStateHolder>,
    book_path: String,
) -> Result<EditorOpening, String> {
    let state = state.get().ok_or("App state not initialized")?;
    crate::blocking::run("editorial recovery", move || {
        api::recover_open(&state.editorial_sessions(), &book_path).map_err(|e| format!("{e:#}"))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn editorial_open(
    state: State<'_, AppStateHolder>,
    book_path: String,
) -> Result<EditorWorkspace, String> {
    let state = state.get().ok_or("App state not initialized")?;
    crate::blocking::run("editorial open", move || {
        api::open(&state.editorial_sessions(), &book_path).map_err(|e| format!("{e:#}"))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn editorial_checkpoints(
    state: State<'_, AppStateHolder>,
    book_path: String,
) -> Result<Vec<EditorCheckpoint>, String> {
    let state = state.get().ok_or("App state not initialized")?;
    crate::blocking::run("editorial checkpoints", move || {
        api::checkpoints(&state.editorial_sessions(), &book_path).map_err(|e| format!("{e:#}"))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn editorial_resume(
    state: State<'_, AppStateHolder>,
    book_path: String,
    checkpoint_id: String,
) -> Result<EditorWorkspace, String> {
    let state = state.get().ok_or("App state not initialized")?;
    crate::blocking::run("editorial resume", move || {
        api::resume(&state.editorial_sessions(), &book_path, &checkpoint_id)
            .map_err(|e| format!("{e:#}"))
    })
    .await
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
pub async fn editorial_settle(
    state: State<'_, AppStateHolder>,
    request: EditorWriteRequest,
    library_path: Option<String>,
) -> Result<EditorWriteResult, String> {
    let state = state.for_library(library_path.as_deref())?;
    tauri::async_runtime::spawn_blocking(move || {
        api::settle(&state.editorial_sessions(), request).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| format!("Editorial save worker failed: {e}"))?
}

#[tauri::command]
#[specta::specta]
pub fn editorial_metadata_refresh_preview(
    state: State<AppStateHolder>,
    request: MetadataRefreshRequest,
    library_path: Option<String>,
) -> Result<MetadataRefreshPreview, String> {
    let state = state.for_library(library_path.as_deref())?;
    api::metadata_refresh_preview(&state.editorial_sessions(), request)
        .map_err(|e| format!("{e:#}"))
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
