//! Thin source-freshness adapters. Projection, planning, operation reads and the
//! retirement transition live in `iriebook-ui-common` and the core managers.

use crate::state::AppStateHolder;
use iriebook_ui_common::editorial_commands::EditorWorkspace;
use iriebook_ui_common::translation_source_update::{
    SourceCoverageView, SourceRetirementRequest, SourceUpdateAdvanceRequest,
    SourceUpdateApplyRequest, SourceUpdateApplyView, SourceUpdateOperationView,
    SourceUpdatePreviewView, SourceUpdateProposalView, SourceUpdateResolutionRequest,
    SourceUpdateStartRequest, TranslationSourceUpdateFailedEvent,
    TranslationSourceUpdateFinishedEvent, TranslationSourceUpdateProgressEvent,
};
use tauri::State;
use tauri_specta::Event;

fn app_state(
    state: &State<'_, AppStateHolder>,
) -> Result<std::sync::Arc<iriebook_ui_common::AppState>, String> {
    state
        .get()
        .ok_or_else(|| "App state not initialized".to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn translation_source_coverage(
    state: State<'_, AppStateHolder>,
    book_path: String,
) -> Result<SourceCoverageView, String> {
    let service = app_state(&state)?.translation_source_update();
    crate::blocking::run("translation source coverage", move || {
        service
            .view(&book_path)
            .map_err(|error| format!("{error:#}"))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub fn translation_source_update_preview(
    state: State<'_, AppStateHolder>,
    book_path: String,
    request: SourceUpdateStartRequest,
) -> Result<SourceUpdatePreviewView, String> {
    app_state(&state)?
        .translation_source_update()
        .preview(&book_path, request)
        .map_err(|error| format!("{error:#}"))
}

/// Start or resume a run. Returns as soon as the run is scheduled; progress and the
/// verdict arrive as events, so navigating away cannot silently abort a dispatched batch.
#[tauri::command]
#[specta::specta]
pub async fn translation_source_update_start(
    app: tauri::AppHandle,
    state: State<'_, AppStateHolder>,
    book_path: String,
    operation: String,
    connection: Option<String>,
) -> Result<(), String> {
    let service = app_state(&state)?.translation_source_update();
    let progress_app = app.clone();
    service
        .start(
            &book_path,
            &operation,
            connection.as_deref(),
            std::sync::Arc::new(move |view: SourceUpdateOperationView| {
                let _ = TranslationSourceUpdateProgressEvent(view).emit(&progress_app);
            }),
            Box::new(move |result| match result {
                Ok(outcome) => {
                    let _ = TranslationSourceUpdateFinishedEvent(outcome).emit(&app);
                }
                Err(error) => {
                    let _ = TranslationSourceUpdateFailedEvent(error).emit(&app);
                }
            }),
        )
        .map_err(|error| format!("{error:#}"))?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn translation_source_update_cancel(
    state: State<'_, AppStateHolder>,
    book_path: String,
    operation: String,
) -> Result<SourceUpdateOperationView, String> {
    app_state(&state)?
        .translation_source_update()
        .cancel(&book_path, &operation)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_source_update_acknowledge(
    state: State<'_, AppStateHolder>,
    book_path: String,
    operation: String,
    batches: Vec<u32>,
) -> Result<SourceUpdateOperationView, String> {
    app_state(&state)?
        .translation_source_update()
        .acknowledge(&book_path, &operation, &batches)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub async fn translation_source_update_operations(
    state: State<'_, AppStateHolder>,
    book_path: String,
) -> Result<Vec<SourceUpdateOperationView>, String> {
    let service = app_state(&state)?.translation_source_update();
    crate::blocking::run("translation source operations", move || {
        service
            .operations(&book_path)
            .map_err(|error| format!("{error:#}"))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn translation_source_update_operation(
    state: State<'_, AppStateHolder>,
    book_path: String,
    operation: String,
) -> Result<SourceUpdateOperationView, String> {
    let service = app_state(&state)?.translation_source_update();
    crate::blocking::run("translation source operation", move || {
        service
            .operation(&book_path, &operation)
            .map_err(|error| format!("{error:#}"))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn translation_source_proposal(
    state: State<'_, AppStateHolder>,
    book_path: String,
    chapter: String,
) -> Result<Option<SourceUpdateProposalView>, String> {
    let service = app_state(&state)?.translation_source_update();
    crate::blocking::run("translation source proposal", move || {
        service
            .proposal(&book_path, &chapter)
            .map_err(|error| format!("{error:#}"))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub fn translation_source_apply(
    state: State<'_, AppStateHolder>,
    book_path: String,
    request: SourceUpdateApplyRequest,
) -> Result<SourceUpdateApplyView, String> {
    app_state(&state)?
        .translation_source_update()
        .apply_edit(&book_path, request)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_source_resolve(
    state: State<'_, AppStateHolder>,
    book_path: String,
    request: SourceUpdateResolutionRequest,
) -> Result<EditorWorkspace, String> {
    app_state(&state)?
        .translation_source_update()
        .resolve_manually(&book_path, request)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_source_advance(
    state: State<'_, AppStateHolder>,
    book_path: String,
    request: SourceUpdateAdvanceRequest,
) -> Result<EditorWorkspace, String> {
    app_state(&state)?
        .translation_source_update()
        .advance_coverage(&book_path, request)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_source_retire(
    state: State<'_, AppStateHolder>,
    book_path: String,
    request: SourceRetirementRequest,
) -> Result<EditorWorkspace, String> {
    app_state(&state)?
        .translation_source_update()
        .set_retired(&book_path, request)
        .map_err(|error| format!("{error:#}"))
}
