//! Book-related commands: scanning, covers, metadata, processing, and CRUD operations

use crate::state::AppStateHolder;
use iriebook::utilities::types::PdfProfileDocument;
use iriebook_ui_common::ui_state::{BookInfo, PublishEnabled, WordStatsEnabled};
use iriebook_ui_common::{
    AddBookError, AddBookErrorCode, AddBookResult, AnalysisResponse, BatchProcessor, BookConfig,
    BookListChangedEvent, BookMetadata, BookOutputLink, BookStyleOptions, ChangeBookResult,
    CoverReloadEvent, CoverStatus, PdfProfileState, ProcessingUpdateEvent, add_book_with_rescan,
    book_scanner, change_book_with_rescan, check_for_duplicate, collect_distinct_authors,
    collect_distinct_series, delete_book_with_rescan, get_available_book_outputs,
    get_pdf_profile_document, get_pdf_profile_state, load_book_config, load_metadata,
    pdf_profile_defaults, save_book_config, save_metadata, save_pdf_profile_document,
};
use std::path::PathBuf;
use tauri::State;
use tauri_specta::Event;

// ============= SCANNING =============

#[tauri::command]
#[specta::specta]
pub fn scan_books(
    app: tauri::AppHandle,
    path: String,
    app_state_holder: State<AppStateHolder>,
) -> Result<Vec<BookInfo>, String> {
    let path_buf = PathBuf::from(path);
    let books = book_scanner::scan_for_books(&path_buf).map_err(|e| e.to_string())?;

    // Initialize AppState with this workspace path
    app_state_holder.initialize(path_buf.clone())?;

    bind_cover_events(&app, &app_state_holder);

    Ok(books)
}

pub(crate) fn bind_cover_events(app: &tauri::AppHandle, app_state_holder: &AppStateHolder) {
    // Desktop event wiring follows whichever shared owner is now active.
    if let Some(app_state) = app_state_holder.get() {
        let app_handle = app.clone();
        let book_ui_manager = app_state.book_ui_manager();
        let mut manager = book_ui_manager.lock().unwrap();
        manager.set_on_cover_loaded(move |book_path| {
            let _ = CoverReloadEvent { book_path }.emit(&app_handle);
        });
    }
}

// ============= COVER IMAGES =============

#[tauri::command]
#[specta::specta]
pub fn load_cover_image(
    cover_path: Option<String>,
    app_state_holder: State<AppStateHolder>,
) -> Result<CoverStatus, String> {
    let cover_path = cover_path.ok_or_else(|| "No cover path provided".to_string())?;
    let path = PathBuf::from(&cover_path);

    if !path.exists() {
        return Ok(CoverStatus::Error {
            message: "Cover image not found".to_string(),
        });
    }

    let app_state = app_state_holder
        .get()
        .ok_or_else(|| "App state not initialized".to_string())?;

    let manager = app_state.book_ui_manager();
    let mut book_ui_manager = manager.lock().unwrap();
    let status = book_ui_manager.get_thumbnail(&path);

    Ok(status)
}

// ============= METADATA =============

#[tauri::command]
#[specta::specta]
pub fn load_book_metadata(book_path: String) -> Result<BookMetadata, String> {
    let path = PathBuf::from(book_path);
    load_metadata(&path)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Metadata not found".to_string())
}

#[tauri::command]
#[specta::specta]
pub fn save_book_metadata(book_path: String, metadata: BookMetadata) -> Result<(), String> {
    let path = PathBuf::from(book_path);
    save_metadata(&path, &metadata).map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub fn load_book_config_file(book_path: String) -> Result<BookConfig, String> {
    let path = PathBuf::from(book_path);
    load_book_config(&path)
        .map_err(|e| e.to_string())
        .map(|config| config.unwrap_or_default())
}

#[tauri::command]
#[specta::specta]
pub fn save_book_config_file(book_path: String, config: BookConfig) -> Result<(), String> {
    let path = PathBuf::from(book_path);
    save_book_config(&path, &config).map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub fn get_book_style_options(book_path: String) -> Result<BookStyleOptions, String> {
    let path = PathBuf::from(book_path);
    iriebook_ui_common::get_book_style_options(&path)
}

#[tauri::command]
#[specta::specta]
pub fn save_book_style_options(book_path: String, options: BookStyleOptions) -> Result<(), String> {
    let path = PathBuf::from(book_path);
    iriebook_ui_common::save_book_style_options(&path, &options)
}

#[tauri::command]
#[specta::specta]
pub fn replace_cover_image(
    app: tauri::AppHandle,
    book_path: String,
    new_cover_path: String,
    app_state_holder: State<AppStateHolder>,
) -> Result<(), String> {
    let book = PathBuf::from(book_path);
    let source = PathBuf::from(new_cover_path);
    let app_state = app_state_holder
        .get()
        .ok_or_else(|| "App state not initialized".to_string())?;
    let manager = app_state.book_ui_manager();
    let mut book_ui_manager = manager.lock().unwrap();

    book_ui_manager.replace_cover_image(&book, &source)?;
    let _ = BookListChangedEvent {}.emit(&app);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn get_book_pdf_profile(
    book_path: String,
    app_state_holder: State<AppStateHolder>,
) -> Result<PdfProfileState, String> {
    let path = PathBuf::from(book_path);
    let profile = app_state_holder.publication_options().pdf_profile;
    get_pdf_profile_state(&path, profile)
}

#[tauri::command]
#[specta::specta]
pub fn get_book_pdf_profile_document(
    book_path: String,
    app_state_holder: State<AppStateHolder>,
) -> Result<PdfProfileDocument, String> {
    let path = PathBuf::from(book_path);
    let profile = app_state_holder.publication_options().pdf_profile;
    get_pdf_profile_document(&path, profile)
}

#[tauri::command]
#[specta::specta]
pub fn get_book_pdf_profile_defaults(
    app_state_holder: State<AppStateHolder>,
) -> PdfProfileDocument {
    let profile = app_state_holder.publication_options().pdf_profile;
    pdf_profile_defaults(profile)
}

#[tauri::command]
#[specta::specta]
pub fn save_book_pdf_profile_document(
    book_path: String,
    document: PdfProfileDocument,
    app_state_holder: State<AppStateHolder>,
) -> Result<(), String> {
    let path = PathBuf::from(book_path);
    let profile = app_state_holder.publication_options().pdf_profile;
    save_pdf_profile_document(&path, profile, &document)
}

// ============= BOOK VIEWING =============

#[tauri::command]
#[specta::specta]
pub async fn get_book_outputs(
    book_path: String,
    app_state_holder: State<'_, AppStateHolder>,
) -> Result<Vec<BookOutputLink>, String> {
    let options = app_state_holder.publication_options();
    crate::blocking::run("book output freshness", move || {
        let path = PathBuf::from(book_path);
        get_available_book_outputs(&path, options).map_err(|e| e.to_string())
    })
    .await
}

// ============= PROCESSING =============

#[tauri::command]
#[specta::specta]
pub async fn start_processing(
    app: tauri::AppHandle,
    app_state_holder: State<'_, AppStateHolder>,
    books: Vec<BookInfo>,
    publish_enabled: bool,
    word_stats_enabled: bool,
) -> Result<(), String> {
    let app_state = app_state_holder
        .get()
        .ok_or_else(|| "App state not initialized".to_string())?;

    // Use BatchProcessor from ui-common - all orchestration logic is there
    BatchProcessor::process_books(
        books,
        Some(app_state.workspace_path().to_path_buf()),
        PublishEnabled::new(publish_enabled),
        WordStatsEnabled::new(word_stats_enabled),
        app_state_holder.publication_options(),
        move |event| {
            let _ = ProcessingUpdateEvent(event).emit(&app);
        },
    )
    .await
}

// ============= COLLECTION CRUD =============

#[tauri::command]
#[specta::specta]
pub fn add_book(
    state: State<'_, AppStateHolder>,
    workspace_root: String,
    source_md: String,
) -> Result<AddBookResult, AddBookError> {
    let workspace = PathBuf::from(workspace_root);
    let source = PathBuf::from(source_md);
    let app_state = state.get().ok_or_else(|| AddBookError {
        code: AddBookErrorCode::Unknown,
        message: "App state not initialized".to_string(),
    })?;

    add_book_with_rescan(&workspace, &source, &app_state.epub_import_manager())
}

#[tauri::command]
#[specta::specta]
pub fn check_duplicate(
    workspace_root: String,
    md_filename: String,
) -> Result<Option<String>, String> {
    let workspace = PathBuf::from(workspace_root);

    check_for_duplicate(&workspace, &md_filename).map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub fn delete_book(book_path: String, workspace_root: String) -> Result<Vec<BookInfo>, String> {
    let book = PathBuf::from(book_path);
    let workspace = PathBuf::from(workspace_root);

    delete_book_with_rescan(&book, &workspace).map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub fn change_book_file(
    book_path: String,
    new_source: String,
    workspace_root: String,
) -> Result<ChangeBookResult, String> {
    let book = PathBuf::from(book_path);
    let source = PathBuf::from(new_source);
    let workspace = PathBuf::from(workspace_root);

    change_book_with_rescan(&book, &source, &workspace).map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub fn get_book_analysis(
    state: State<'_, AppStateHolder>,
    book_path: String,
    library_path: String,
    force_refresh: bool,
) -> Result<AnalysisResponse, String> {
    let app_state = state.for_library(Some(&library_path))?;
    app_state.analysis_service().get_or_compute(
        &PathBuf::from(book_path),
        std::path::Path::new(&library_path),
        force_refresh,
    )
}

#[tauri::command]
#[specta::specta]
pub fn get_autocomplete_authors(books: Vec<BookInfo>) -> Result<Vec<String>, String> {
    Ok(collect_distinct_authors(&books))
}

#[tauri::command]
#[specta::specta]
pub fn get_autocomplete_series(books: Vec<BookInfo>) -> Result<Vec<String>, String> {
    Ok(collect_distinct_series(&books))
}
