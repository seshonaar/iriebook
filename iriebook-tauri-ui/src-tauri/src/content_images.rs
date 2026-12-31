//! Thin Content images commands. Catalog and mutation policy live in
//! `iriebook-ui-common::content_images`.

use iriebook_ui_common::content_images as content_images_core;
use iriebook_ui_common::{
    ContentImageImportDecision, ContentImageImportOutcome, ContentImageLayoutSettings,
    ContentImageOptimizeOutcome, ContentImagesState,
};
use std::path::Path;

#[tauri::command]
#[specta::specta]
pub fn content_images_state(book_path: String) -> Result<ContentImagesState, String> {
    content_images_core::content_images_state(Path::new(&book_path))
}

#[tauri::command]
#[specta::specta]
pub fn content_images_import(
    book_path: String,
    source_paths: Vec<String>,
    decisions: Vec<ContentImageImportDecision>,
) -> Result<ContentImageImportOutcome, String> {
    content_images_core::content_images_import(Path::new(&book_path), &source_paths, &decisions)
}

#[tauri::command]
#[specta::specta]
pub fn content_images_replace(
    book_path: String,
    relative_path: String,
    source_path: String,
) -> Result<ContentImagesState, String> {
    content_images_core::content_images_replace(Path::new(&book_path), &relative_path, &source_path)
}

#[tauri::command]
#[specta::specta]
pub fn content_images_rename(
    book_path: String,
    relative_path: String,
    new_file_name: String,
) -> Result<ContentImagesState, String> {
    content_images_core::content_images_rename(
        Path::new(&book_path),
        &relative_path,
        &new_file_name,
    )
}

#[tauri::command]
#[specta::specta]
pub fn content_images_delete(
    book_path: String,
    relative_path: String,
) -> Result<ContentImagesState, String> {
    content_images_core::content_images_delete(Path::new(&book_path), &relative_path)
}

#[tauri::command]
#[specta::specta]
pub fn content_images_save_layout(
    book_path: String,
    relative_path: String,
    settings: ContentImageLayoutSettings,
) -> Result<ContentImagesState, String> {
    content_images_core::content_images_save_layout(
        Path::new(&book_path),
        &relative_path,
        &settings,
    )
}

#[tauri::command]
#[specta::specta]
pub fn content_images_optimize(book_path: String) -> Result<ContentImageOptimizeOutcome, String> {
    content_images_core::content_images_optimize(Path::new(&book_path))
}
