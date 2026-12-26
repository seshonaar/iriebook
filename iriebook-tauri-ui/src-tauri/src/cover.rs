//! Thin Cover panel commands. All policy lives in `iriebook-ui-common::cover_panel`.

use crate::state::AppStateHolder;
use iriebook::utilities::cover_field_config::{
    CoverFieldFormattingChoice, CoverFieldFormattingToggle,
};
use iriebook::utilities::types::PdfPageProfile;
use iriebook_ui_common::AppState;
use iriebook_ui_common::cover_designs_panel::{self, CoverDesignsState};
use iriebook_ui_common::cover_panel::{
    self, CoverArtworkSlot, CoverExportView, CoverFieldFormattingView, CoverFieldInput,
    CoverPanelFailure, CoverPanelState, CoverPreviewView, CoverSetupInput, CoverVariableView,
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
pub fn cover_set_artwork(
    app_state_holder: State<AppStateHolder>,
    book_path: String,
    slot: CoverArtworkSlot,
    source: String,
) -> Result<CoverPanelState, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    cover_panel::set_artwork(
        Path::new(&book_path),
        state.workspace_path(),
        slot,
        Path::new(&source),
    )
}

#[tauri::command]
#[specta::specta]
pub fn cover_clear_artwork(
    app_state_holder: State<AppStateHolder>,
    book_path: String,
    slot: CoverArtworkSlot,
) -> Result<CoverPanelState, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    cover_panel::clear_artwork(Path::new(&book_path), state.workspace_path(), slot)
}

#[tauri::command]
#[specta::specta]
pub fn cover_save_custom_variables(
    app_state_holder: State<AppStateHolder>,
    book_path: String,
    variables: Vec<CoverVariableView>,
) -> Result<CoverPanelState, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    cover_panel::save_custom_variables(Path::new(&book_path), state.workspace_path(), &variables)
}

#[tauri::command]
#[specta::specta]
pub fn cover_save_fields(
    app_state_holder: State<AppStateHolder>,
    book_path: String,
    fields: Vec<CoverFieldInput>,
) -> Result<CoverPanelState, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    cover_panel::save_fields(Path::new(&book_path), state.workspace_path(), &fields)
}

#[tauri::command]
#[specta::specta]
pub fn cover_toggle_field_formatting(
    formatting: CoverFieldFormattingChoice,
    toggle: CoverFieldFormattingToggle,
) -> CoverFieldFormattingView {
    cover_panel::toggle_field_formatting(formatting, toggle)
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
pub async fn cover_preview_front(
    app_state_holder: State<'_, AppStateHolder>,
    book_path: String,
) -> Result<CoverPreviewView, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    tauri::async_runtime::spawn_blocking(move || {
        cover_panel::preview_front(&state.cover_workflow(), Path::new(&book_path))
    })
    .await
    .map_err(|error| CoverPanelFailure {
        code: "resource_failure".to_string(),
        message: format!("cover preview worker failed: {error}"),
    })?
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
pub fn cover_profile_page_count(
    book_path: String,
    profile: PdfPageProfile,
) -> Result<Option<u32>, CoverPanelFailure> {
    cover_panel::read_profile_page_count(Path::new(&book_path), profile)
}

#[tauri::command]
#[specta::specta]
pub async fn cover_preview_wrap(
    app_state_holder: State<'_, AppStateHolder>,
    book_path: String,
    page_count: u32,
    profile: Option<PdfPageProfile>,
) -> Result<CoverWrapPreviewView, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    tauri::async_runtime::spawn_blocking(move || {
        cover_panel::preview_wrap_for(
            &state.cover_workflow(),
            Path::new(&book_path),
            page_count,
            profile,
        )
    })
    .await
    .map_err(|error| CoverPanelFailure {
        code: "resource_failure".to_string(),
        message: format!("cover preview worker failed: {error}"),
    })?
}

#[tauri::command]
#[specta::specta]
pub async fn cover_export_wrap(
    app_state_holder: State<'_, AppStateHolder>,
    book_path: String,
    page_count: u32,
    profile: Option<PdfPageProfile>,
) -> Result<CoverExportView, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    tauri::async_runtime::spawn_blocking(move || {
        let workflow = state.cover_workflow();
        let book = Path::new(&book_path);
        match profile {
            Some(profile) => cover_panel::export_profile_wrap(&workflow, book, profile, page_count),
            None => cover_panel::export_wrap(&workflow, book, page_count),
        }
    })
    .await
    .map_err(|error| CoverPanelFailure {
        code: "resource_failure".to_string(),
        message: format!("cover export worker failed: {error}"),
    })?
}

// ============= WORKSPACE COVER DESIGNS =============

#[tauri::command]
#[specta::specta]
pub fn cover_designs_state(
    app_state_holder: State<AppStateHolder>,
) -> Result<CoverDesignsState, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    cover_designs_panel::designs_state(state.workspace_path())
}

#[tauri::command]
#[specta::specta]
pub fn cover_design_create(
    app_state_holder: State<AppStateHolder>,
    name: String,
) -> Result<CoverDesignsState, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    cover_designs_panel::create_design(state.workspace_path(), &name)
}

#[tauri::command]
#[specta::specta]
pub fn cover_design_duplicate(
    app_state_holder: State<AppStateHolder>,
    from: String,
    to: String,
) -> Result<CoverDesignsState, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    cover_designs_panel::duplicate_design(state.workspace_path(), &from, &to)
}

#[tauri::command]
#[specta::specta]
pub fn cover_design_rename(
    app_state_holder: State<AppStateHolder>,
    from: String,
    to: String,
) -> Result<CoverDesignsState, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    cover_designs_panel::rename_design(state.workspace_path(), &from, &to)
}

#[tauri::command]
#[specta::specta]
pub fn cover_design_reset_to_default(
    app_state_holder: State<AppStateHolder>,
    name: String,
) -> Result<CoverDesignsState, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    cover_designs_panel::reset_design(state.workspace_path(), &name)
}

#[tauri::command]
#[specta::specta]
pub fn cover_design_delete(
    app_state_holder: State<AppStateHolder>,
    name: String,
) -> Result<CoverDesignsState, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    cover_designs_panel::delete_design(state.workspace_path(), &name)
}

#[tauri::command]
#[specta::specta]
pub fn cover_design_import(
    app_state_holder: State<AppStateHolder>,
    source: String,
    name: String,
) -> Result<CoverDesignsState, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    cover_designs_panel::import_design(
        state.workspace_path(),
        &state.cover_workflow(),
        Path::new(&source),
        &name,
    )
}

#[tauri::command]
#[specta::specta]
pub fn cover_design_path(
    app_state_holder: State<AppStateHolder>,
    name: String,
) -> Result<String, CoverPanelFailure> {
    let state = require_state(&app_state_holder)?;
    cover_designs_panel::open_design_path(state.workspace_path(), &name)
        .map(|path| path.to_string_lossy().into_owned())
}
