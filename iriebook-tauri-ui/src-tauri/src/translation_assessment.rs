//! Thin assessment adapters. Planning, the verification gate, findings projection and apply
//! semantics live in `iriebook-ui-common` and the core manager.

use crate::state::AppStateHolder;
use iriebook_ui_common::translation_assessment::{
    AssessmentApplyView, AssessmentOperationView, AssessmentPreviewView, AssessmentStartRequest,
    AssessmentStartView, AssessmentView, TranslationAssessmentFailedEvent,
    TranslationAssessmentFinishedEvent, TranslationAssessmentProgressEvent,
};
use iriebook_ui_common::translation_overlays::OverlayView;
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
pub async fn translation_assessment_view(
    state: State<'_, AppStateHolder>,
    book_path: String,
    library_path: String,
    chapter: String,
    current_text: String,
) -> Result<AssessmentView, String> {
    let service = app_state(&state)?.translation_assessment();
    crate::blocking::run("translation assessment", move || {
        service
            .view(&book_path, &library_path, &chapter, &current_text)
            .map_err(|error| format!("{error:#}"))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn translation_assessment_start(
    app: tauri::AppHandle,
    state: State<'_, AppStateHolder>,
    book_path: String,
    request: AssessmentStartRequest,
) -> Result<AssessmentStartView, String> {
    let service = app_state(&state)?.translation_assessment();
    let progress_app = app.clone();
    let result = service
        .start(
            &book_path,
            request,
            std::sync::Arc::new(move |view: AssessmentOperationView| {
                let _ = TranslationAssessmentProgressEvent(view).emit(&progress_app);
            }),
            Box::new(move |result| match result {
                Ok(outcome) => {
                    let _ = TranslationAssessmentFinishedEvent(outcome).emit(&app);
                }
                Err(error) => {
                    let _ = TranslationAssessmentFailedEvent(error).emit(&app);
                }
            }),
        )
        .map_err(|error| format!("{error:#}"))?;
    Ok(result)
}

#[tauri::command]
#[specta::specta]
pub fn translation_assessment_cancel(
    state: State<'_, AppStateHolder>,
    book_path: String,
    operation: String,
) -> Result<AssessmentOperationView, String> {
    app_state(&state)?
        .translation_assessment()
        .cancel(&book_path, &operation)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_assessment_acknowledge(
    state: State<'_, AppStateHolder>,
    book_path: String,
    operation: String,
    batches: Vec<u32>,
) -> Result<AssessmentOperationView, String> {
    app_state(&state)?
        .translation_assessment()
        .acknowledge(&book_path, &operation, &batches)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_assessment_preview(
    state: State<'_, AppStateHolder>,
    book_path: String,
    chapter: String,
    report_operation: String,
    finding_id: String,
    current_text: String,
) -> Result<AssessmentPreviewView, String> {
    app_state(&state)?
        .translation_assessment()
        .preview_finding(
            &book_path,
            &chapter,
            &report_operation,
            &finding_id,
            &current_text,
        )
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_assessment_apply(
    state: State<'_, AppStateHolder>,
    book_path: String,
    finding_id: String,
    token: String,
    expected_revision: String,
    current_text: String,
) -> Result<AssessmentApplyView, String> {
    app_state(&state)?
        .translation_assessment()
        .apply_finding(
            &book_path,
            &finding_id,
            &token,
            &expected_revision,
            &current_text,
        )
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub async fn translation_overlays(
    state: State<'_, AppStateHolder>,
    book_path: String,
    library_path: String,
    chapter: String,
    source_text: String,
    translation_text: String,
) -> Result<OverlayView, String> {
    let app = app_state(&state)?;
    let assessment = app.translation_assessment();
    let source_update = app.translation_source_update();
    crate::blocking::run("translation overlays", move || {
        iriebook_ui_common::translation_overlays::overlays_with_source(
            &assessment,
            Some(&source_update),
            &book_path,
            &library_path,
            &chapter,
            &source_text,
            &translation_text,
        )
        .map_err(|error| format!("{error:#}"))
    })
    .await
}
