//! Thin manual-instruction adapters.
//!
//! Path resolution, view shaping and input parsing live in `iriebook-ui-common`. These commands
//! only translate the IPC request into one shared call and a string error.

use iriebook_ui_common::translation_instructions::{self, InstructionsView};

#[tauri::command]
#[specta::specta]
pub async fn translation_instructions_view(
    book_path: String,
    library_path: String,
) -> Result<InstructionsView, String> {
    crate::blocking::run("translation instructions", move || {
        translation_instructions::instructions_view(&book_path, &library_path)
            .map_err(|error| format!("{error:#}"))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn translation_instructions_save(
    book_path: String,
    library_path: String,
    level: String,
    expected_hash: Option<String>,
    text: String,
) -> Result<InstructionsView, String> {
    crate::blocking::run("translation instructions save", move || {
        translation_instructions::save_instructions(
            &book_path,
            &library_path,
            &level,
            expected_hash.as_deref(),
            &text,
        )
        .map_err(|error| format!("{error:#}"))
    })
    .await
}
