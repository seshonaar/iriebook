//! Thin translation connection and generation adapters.
//!
//! Every command delegates to the shared services in `iriebook-ui-common`. Nothing here
//! resolves a connection, caches settings, or decides what a status means.

use crate::state::AppStateHolder;
use iriebook_ui_common::translation_connections::{
    self as editor, ConnectionDraft, ConnectionModelView, ConnectionSettingsView,
};
use iriebook_ui_common::translation_generation::{
    AssembledGenerationView, GenerationOperationView, GenerationPreviewView,
    GenerationStartRequest, TranslationGenerationFailedEvent, TranslationGenerationFinishedEvent,
    TranslationGenerationProgressEvent,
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
pub async fn translation_connections_view(
    state: State<'_, AppStateHolder>,
) -> Result<ConnectionSettingsView, String> {
    let connections = app_state(&state)?.translation_connections();
    crate::blocking::run("translation connections", move || {
        editor::load(&connections).map_err(|error| format!("{error:#}"))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub fn translation_connections_upsert(
    state: State<'_, AppStateHolder>,
    draft: ConnectionDraft,
    expected_revision: String,
) -> Result<ConnectionSettingsView, String> {
    let connections = app_state(&state)?.translation_connections();
    editor::upsert(&connections, draft, &expected_revision).map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_connections_remove(
    state: State<'_, AppStateHolder>,
    id: String,
    expected_revision: String,
) -> Result<ConnectionSettingsView, String> {
    let connections = app_state(&state)?.translation_connections();
    editor::remove(&connections, &id, &expected_revision).map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_connections_duplicate(
    state: State<'_, AppStateHolder>,
    id: String,
    expected_revision: String,
) -> Result<ConnectionSettingsView, String> {
    let connections = app_state(&state)?.translation_connections();
    editor::duplicate(&connections, &id, &expected_revision).map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_connections_set_role(
    state: State<'_, AppStateHolder>,
    role: String,
    connection: Option<String>,
    expected_revision: String,
) -> Result<ConnectionSettingsView, String> {
    let connections = app_state(&state)?.translation_connections();
    editor::set_role(
        &connections,
        &role,
        connection.as_deref(),
        &expected_revision,
    )
    .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub async fn translation_connections_discover_models(
    state: State<'_, AppStateHolder>,
    draft: ConnectionDraft,
) -> Result<Vec<ConnectionModelView>, String> {
    let connections = app_state(&state)?.translation_connections();
    editor::discover_models(&connections, &draft)
        .await
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_connections_store_secret(
    state: State<'_, AppStateHolder>,
    id: String,
    secret: String,
) -> Result<ConnectionSettingsView, String> {
    let connections = app_state(&state)?.translation_connections();
    editor::store_secret(&connections, &id, &secret).map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_connections_clear_secret(
    state: State<'_, AppStateHolder>,
    id: String,
) -> Result<ConnectionSettingsView, String> {
    let connections = app_state(&state)?.translation_connections();
    editor::clear_secret(&connections, &id).map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_generation_preview(
    state: State<'_, AppStateHolder>,
    book_path: String,
    request: GenerationStartRequest,
) -> Result<GenerationPreviewView, String> {
    app_state(&state)?
        .translation_generation()
        .preview(&book_path, request)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_generation_regenerate(
    state: State<'_, AppStateHolder>,
    book_path: String,
    superseded: String,
    request: GenerationStartRequest,
) -> Result<GenerationPreviewView, String> {
    app_state(&state)?
        .translation_generation()
        .regenerate(&book_path, &superseded, request)
        .map_err(|error| format!("{error:#}"))
}

/// Start or resume a run. Returns as soon as the run is scheduled; progress and the verdict
/// arrive as events, so navigating away cannot silently abort a dispatched batch.
#[tauri::command]
#[specta::specta]
pub async fn translation_generation_start(
    app: tauri::AppHandle,
    state: State<'_, AppStateHolder>,
    book_path: String,
    operation: String,
    connection: Option<String>,
) -> Result<(), String> {
    let service = app_state(&state)?.translation_generation();
    let progress_app = app.clone();
    // Detachment is the service's guarantee, not this host's: the command only routes progress
    // and the verdict into events.
    service
        .start(
            book_path,
            operation,
            connection,
            std::sync::Arc::new(move |view: GenerationOperationView| {
                let _ = TranslationGenerationProgressEvent(view).emit(&progress_app);
            }),
            Box::new(move |result| match result {
                Ok(outcome) => {
                    let _ = TranslationGenerationFinishedEvent(outcome).emit(&app);
                }
                Err(error) => {
                    let _ = TranslationGenerationFailedEvent(error).emit(&app);
                }
            }),
        )
        .map_err(|error| format!("{error:#}"))?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn translation_generation_cancel(
    state: State<'_, AppStateHolder>,
    book_path: String,
    operation: String,
) -> Result<GenerationOperationView, String> {
    app_state(&state)?
        .translation_generation()
        .cancel(&book_path, &operation)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_generation_acknowledge(
    state: State<'_, AppStateHolder>,
    book_path: String,
    operation: String,
    batches: Vec<u32>,
) -> Result<GenerationOperationView, String> {
    app_state(&state)?
        .translation_generation()
        .acknowledge(&book_path, &operation, &batches)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub async fn translation_generation_operations(
    state: State<'_, AppStateHolder>,
    book_path: String,
) -> Result<Vec<GenerationOperationView>, String> {
    let service = app_state(&state)?.translation_generation();
    crate::blocking::run("translation generation", move || {
        service
            .operations(&book_path)
            .map_err(|error| format!("{error:#}"))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn translation_generation_operation(
    state: State<'_, AppStateHolder>,
    book_path: String,
    operation: String,
) -> Result<GenerationOperationView, String> {
    let service = app_state(&state)?.translation_generation();
    crate::blocking::run("translation generation", move || {
        service
            .operation(&book_path, &operation)
            .map_err(|error| format!("{error:#}"))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn translation_generation_set_knowledge_before(
    state: State<'_, AppStateHolder>,
    book_path: String,
    chapter: String,
) -> Result<(), String> {
    let service = app_state(&state)?.translation_generation();
    tauri::async_runtime::spawn_blocking(move || service.set_knowledge_before(&book_path, &chapter))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub async fn translation_generation_assembled(
    state: State<'_, AppStateHolder>,
    book_path: String,
    operation: String,
) -> Result<AssembledGenerationView, String> {
    let service = app_state(&state)?.translation_generation();
    crate::blocking::run("translation generation", move || {
        service
            .assembled(&book_path, &operation)
            .map_err(|error| format!("{error:#}"))
    })
    .await
}
