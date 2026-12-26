//! Thin Content images commands. Catalog policy lives in `iriebook-ui-common::content_images`.

use iriebook_ui_common::content_images::ContentImagesState;
use std::path::Path;

#[tauri::command]
#[specta::specta]
pub fn content_images_state(book_path: String) -> Result<ContentImagesState, String> {
    iriebook_ui_common::content_images_state(Path::new(&book_path))
}
