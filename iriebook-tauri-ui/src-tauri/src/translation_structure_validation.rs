//! Thin structure-validation adapter. Rules and saved-chapter projection live in
//! `iriebook-ui-common`; this module only exposes the typed command.

use crate::state::AppStateHolder;
use iriebook_ui_common::translation_structure_validation::{
    StructureValidationChapter, StructureValidationCorrectionApplyView,
    StructureValidationCorrectionRequest, StructureValidationView, apply_correction, validate,
};
use tauri::State;

#[tauri::command]
#[specta::specta]
pub fn translation_structure_validation(
    chapters: Vec<StructureValidationChapter>,
    target_language: Option<String>,
) -> Result<StructureValidationView, String> {
    Ok(validate(&chapters, target_language.as_deref()))
}

#[tauri::command]
#[specta::specta]
pub fn translation_structure_correction_apply(
    state: State<'_, AppStateHolder>,
    book_path: String,
    request: StructureValidationCorrectionRequest,
) -> Result<StructureValidationCorrectionApplyView, String> {
    let app = state
        .get()
        .ok_or_else(|| "App state not initialized".to_string())?;
    apply_correction(&app.editorial_sessions(), &book_path, request)
        .map_err(|error| format!("{error:#}"))
}
