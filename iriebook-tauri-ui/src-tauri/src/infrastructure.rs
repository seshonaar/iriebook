//! Infrastructure commands: session management, dialogs, and system utilities

use crate::external_open;
use crate::state::AppStateHolder;
use iriebook::utilities::types::{
    PdfPageProfile, PdfPageProfileInfo, PublicationOptions, available_pdf_page_profiles,
};
use iriebook_ui_common::BookSatelliteFile;
use iriebook_ui_common::session::{SessionData, save_session as save_session_impl};
use std::path::Path;
#[cfg(feature = "e2e-mocks")]
use std::path::PathBuf;
use tauri::State;

// ============= SESSION MANAGEMENT =============

#[tauri::command]
#[specta::specta]
pub fn load_session(
    app_state_holder: State<'_, AppStateHolder>,
) -> Result<Option<SessionData>, String> {
    // In e2e-mocks mode, check for IRIEBOOK_WORKSPACE env var
    // If set, return a fake session with that workspace path
    #[cfg(feature = "e2e-mocks")]
    {
        eprintln!("[E2E] load_session: checking for IRIEBOOK_WORKSPACE env var");
        match std::env::var("IRIEBOOK_WORKSPACE") {
            Ok(workspace) => {
                eprintln!("[E2E] load_session: found IRIEBOOK_WORKSPACE={}", workspace);
                return Ok(Some(SessionData {
                    folder_path: workspace.into(),
                    selected_book_paths: vec![],
                    pinned_book_paths: vec![],
                    current_book_mode: true,
                    publication_options: PublicationOptions::default(),
                }));
            }
            Err(e) => {
                eprintln!("[E2E] load_session: IRIEBOOK_WORKSPACE not found: {:?}", e);
            }
        }
        eprintln!("[E2E] load_session: returning None (no env var)");
        Ok(None)
    }

    #[cfg(not(feature = "e2e-mocks"))]
    {
        let session = iriebook_ui_common::session::load_session().map_err(|e| e.to_string())?;
        let options = session
            .as_ref()
            .map(|s| s.publication_options)
            .unwrap_or_default();
        app_state_holder.set_publication_options(options);
        Ok(session)
    }
}

#[tauri::command]
#[specta::specta]
pub fn save_session(
    session: SessionData,
    app_state_holder: State<'_, AppStateHolder>,
) -> Result<(), String> {
    app_state_holder.set_publication_options(session.publication_options);
    save_session_impl(&session).map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub fn set_publication_options(
    publication_options: PublicationOptions,
    app_state_holder: State<'_, AppStateHolder>,
) -> Result<(), String> {
    app_state_holder.set_publication_options(publication_options);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn set_pdf_profile(
    profile: PdfPageProfile,
    app_state_holder: State<'_, AppStateHolder>,
) -> Result<(), String> {
    app_state_holder.set_pdf_profile(profile);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn get_pdf_page_profiles() -> Result<Vec<PdfPageProfileInfo>, String> {
    Ok(available_pdf_page_profiles())
}

// ============= FILE/FOLDER DIALOGS =============

#[tauri::command]
#[specta::specta]
pub fn select_folder() -> Result<Option<String>, String> {
    match rfd::FileDialog::new().pick_folder() {
        Some(folder) => Ok(Some(
            folder.to_str().ok_or("Invalid folder path")?.to_string(),
        )),
        None => Ok(None),
    }
}

#[tauri::command]
#[specta::specta]
pub fn select_file(
    title: String,
    filters: Vec<(String, Vec<String>)>,
) -> Result<Option<String>, String> {
    let mut dialog = rfd::FileDialog::new().set_title(&title);

    // Add file filters
    for (name, extensions) in filters {
        dialog = dialog.add_filter(&name, &extensions);
    }

    match dialog.pick_file() {
        Some(file) => Ok(Some(file.to_str().ok_or("Invalid file path")?.to_string())),
        None => Ok(None),
    }
}

#[tauri::command]
#[specta::specta]
pub fn select_files(
    title: String,
    filters: Vec<(String, Vec<String>)>,
) -> Result<Vec<String>, String> {
    let mut dialog = rfd::FileDialog::new().set_title(&title);

    for (name, extensions) in filters {
        dialog = dialog.add_filter(&name, &extensions);
    }

    match dialog.pick_files() {
        Some(files) => files
            .into_iter()
            .map(|file| {
                file.to_str()
                    .map(str::to_string)
                    .ok_or_else(|| "Invalid file path".to_string())
            })
            .collect(),
        None => Ok(Vec::new()),
    }
}

// ============= SYSTEM UTILITIES =============

#[tauri::command]
#[specta::specta]
pub fn open_folder(path: String) -> Result<(), String> {
    external_open::open_path(Path::new(&path)).map_err(|e| format!("Failed to open folder: {e}"))
}

#[tauri::command]
#[specta::specta]
pub fn open_file(path: String) -> Result<(), String> {
    external_open::open_path(Path::new(&path)).map_err(|e| format!("Failed to open file: {e}"))
}

#[tauri::command]
#[specta::specta]
pub fn get_book_satellite_files() -> Result<Vec<BookSatelliteFile>, String> {
    Ok(iriebook_ui_common::known_book_satellite_files())
}

#[tauri::command]
#[specta::specta]
pub fn open_book_satellite_file(book_path: String, file_name: String) -> Result<(), String> {
    let path = iriebook_ui_common::ensure_book_satellite_file(Path::new(&book_path), &file_name)
        .map_err(|e| e.to_string())?;
    external_open::open_path(&path).map_err(|e| format!("Failed to open file: {e}"))
}

#[tauri::command]
#[specta::specta]
pub async fn open_browser(url: String) -> Result<(), String> {
    external_open::open_text_target(&url).map_err(|e| format!("Failed to open browser: {e}"))
}

#[tauri::command]
#[specta::specta]
pub fn open_authoring_guide() -> Result<(), String> {
    let data_dir = dirs::data_local_dir()
        .ok_or_else(|| "Could not resolve local data directory".to_string())?
        .join("iriebook");
    let path = iriebook_ui_common::write_help_page(&data_dir).map_err(|e| e.to_string())?;
    external_open::open_path(&path).map_err(|e| format!("Failed to open help page: {e}"))
}

// ============= TEST SUPPORT (E2E MOCK INITIALIZER) =============

#[cfg(feature = "e2e-mocks")]
#[tauri::command]
#[specta::specta]
pub fn init_mock_state(
    state: State<'_, AppStateHolder>,
    workspace_path: String,
) -> Result<(), String> {
    state.initialize_with_mocks(PathBuf::from(workspace_path))
}

#[cfg(not(feature = "e2e-mocks"))]
#[tauri::command]
#[specta::specta]
pub fn init_mock_state(
    _state: State<'_, AppStateHolder>,
    _workspace_path: String,
) -> Result<(), String> {
    Err("e2e-mocks feature disabled".into())
}
