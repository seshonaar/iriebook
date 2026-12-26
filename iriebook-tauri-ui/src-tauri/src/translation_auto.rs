//! Thin book-wide auto-translation transport.
//!
//! The application service owns chapter selection, generation, application, acceptance, and
//! cancellation. This module only routes commands and events.

use crate::state::AppStateHolder;
use iriebook_ui_common::translation_auto::{
    AutoTranslationPreviewView, AutoTranslationProgressView, AutoTranslationRequest,
    TranslationAutoFailedEvent, TranslationAutoFinishedEvent, TranslationAutoProgressEvent,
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
pub async fn translation_auto_preview(
    state: State<'_, AppStateHolder>,
    request: AutoTranslationRequest,
) -> Result<AutoTranslationPreviewView, String> {
    let service = app_state(&state)?.translation_auto();
    crate::blocking::run("translation auto preview", move || {
        service
            .preview(&request)
            .map_err(|error| format!("{error:#}"))
    })
    .await
}

/// Start a detached run. The command returns as soon as the run is scheduled; progress and the
/// final outcome arrive as events, so leaving the screen cannot abort a dispatched provider call.
#[tauri::command]
#[specta::specta]
pub async fn translation_auto_start(
    app: tauri::AppHandle,
    state: State<'_, AppStateHolder>,
    request: AutoTranslationRequest,
) -> Result<String, String> {
    let service = app_state(&state)?.translation_auto();
    let book_path = request.book_path.clone();
    let finish_book_path = book_path.clone();
    let progress_app = app.clone();
    let finish_app = app.clone();
    match service.start(
        request,
        std::sync::Arc::new(move |view: AutoTranslationProgressView| {
            let _ = TranslationAutoProgressEvent(view).emit(&progress_app);
        }),
        Box::new(move |result| match result {
            Ok(outcome) => {
                let _ = TranslationAutoFinishedEvent(outcome).emit(&finish_app);
            }
            Err(error) => {
                let _ = TranslationAutoFailedEvent {
                    book_path: finish_book_path.clone(),
                    error,
                }
                .emit(&finish_app);
            }
        }),
    ) {
        Ok(run_id) => Ok(run_id),
        Err(error) => {
            let message = format!("{error:#}");
            let _ = TranslationAutoFailedEvent {
                book_path,
                error: message.clone(),
            }
            .emit(&app);
            Err(message)
        }
    }
}

#[tauri::command]
#[specta::specta]
pub fn translation_auto_cancel(
    state: State<'_, AppStateHolder>,
    book_path: String,
    run_id: String,
) -> Result<(), String> {
    app_state(&state)?
        .translation_auto()
        .cancel(&book_path, &run_id)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub async fn translation_auto_status(
    state: State<'_, AppStateHolder>,
    book_path: String,
) -> Result<Option<AutoTranslationProgressView>, String> {
    let service = app_state(&state)?.translation_auto();
    crate::blocking::run("translation auto status", move || {
        Ok(service.status(&book_path))
    })
    .await
}
