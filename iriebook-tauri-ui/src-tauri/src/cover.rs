//! Thin Cover panel commands. All policy lives in `iriebook-ui-common::cover_panel`.

use crate::state::AppStateHolder;
use iriebook::utilities::types::PdfPageProfile;
use iriebook_ui_common::AppState;
use iriebook_ui_common::cover_panel::{
    self, CoverPanelFailure, CoverPanelState, CoverPreviewView, CoverSetupInput,
    CoverWrapPreviewView,
};
use std::path::Path;
use std::sync::Arc;
use tauri::State;

fn require_state(
    app_state_holder: &State<AppStateHolder>,
) -> Result<Arc<AppState>, CoverPanelFailure> {
    app_state_holder.get().ok_or_else(|| CoverPanelFailure {
        code: "resource_failure".to_string(),
        message: "App state not initialized".to_string(),
    })
}

#[tauri::command]
#[specta::specta]
pub fn cover_panel_state(
    app_state_holder: State<AppStateHolder>,
    book_path: String,
    profile: Option<PdfPageProfile>,
) -> Result<CoverPanelState, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    let book = Path::new(&book_path);
    match profile {
        Some(profile) => cover_panel::profile_panel_state(book, state.workspace_path(), profile),
        None => cover_panel::panel_state(book, state.workspace_path()),
    }
}

#[tauri::command]
#[specta::specta]
pub fn cover_associate_design(
    app_state_holder: State<AppStateHolder>,
    book_path: String,
    name: String,
) -> Result<CoverPanelState, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    cover_panel::associate_design(&state.cover_workflow(), Path::new(&book_path), &name)
}

#[tauri::command]
#[specta::specta]
pub fn cover_save_setup(
    app_state_holder: State<AppStateHolder>,
    book_path: String,
    input: CoverSetupInput,
    profile: Option<PdfPageProfile>,
) -> Result<CoverPanelState, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    let book = Path::new(&book_path);
    match profile {
        Some(profile) => {
            cover_panel::save_profile_setup(book, state.workspace_path(), profile, &input)
        }
        None => cover_panel::save_setup(book, state.workspace_path(), &input),
    }
}

#[tauri::command]
#[specta::specta]
pub fn cover_preview_front(
    app_state_holder: State<AppStateHolder>,
    book_path: String,
) -> Result<CoverPreviewView, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    cover_panel::preview_front(&state.cover_workflow(), Path::new(&book_path))
}

#[tauri::command]
#[specta::specta]
pub fn cover_adopt_front(
    app_state_holder: State<AppStateHolder>,
    book_path: String,
    preview_sha256: String,
) -> Result<CoverPanelState, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    cover_panel::adopt_approved_front(
        &state.cover_workflow(),
        &state.book_ui_manager(),
        Path::new(&book_path),
        &preview_sha256,
    )
}

#[tauri::command]
#[specta::specta]
pub fn cover_preview_wrap(
    app_state_holder: State<AppStateHolder>,
    book_path: String,
    page_count: u32,
    profile: Option<PdfPageProfile>,
) -> Result<CoverWrapPreviewView, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    cover_panel::preview_wrap_for(
        &state.cover_workflow(),
        Path::new(&book_path),
        page_count,
        profile,
    )
}

#[tauri::command]
#[specta::specta]
pub fn cover_export_wrap(
    app_state_holder: State<AppStateHolder>,
    book_path: String,
    page_count: u32,
    profile: Option<PdfPageProfile>,
) -> Result<CoverPanelState, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    let workflow = state.cover_workflow();
    let book = Path::new(&book_path);
    match profile {
        Some(profile) => cover_panel::export_profile_wrap(&workflow, book, profile, page_count),
        None => cover_panel::export_wrap(&workflow, book, page_count),
    }
}
