//! Thin manual-instruction and knowledge-entry adapters.
//!
//! Path resolution, view shaping and input parsing live in `iriebook-ui-common`. These commands
//! only translate the IPC request into one shared call and a string error.

use iriebook_ui_common::translation_knowledge::{
    self as knowledge, InstructionsView, KnowledgeEntryDraft, KnowledgeView,
};

#[tauri::command]
#[specta::specta]
pub fn translation_instructions_view(
    book_path: String,
    library_path: String,
) -> Result<InstructionsView, String> {
    knowledge::instructions_view(&book_path, &library_path).map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_instructions_save(
    book_path: String,
    library_path: String,
    level: String,
    expected_hash: Option<String>,
    text: String,
) -> Result<InstructionsView, String> {
    knowledge::save_instructions(
        &book_path,
        &library_path,
        &level,
        expected_hash.as_deref(),
        &text,
    )
    .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_knowledge_view(book_path: String) -> Result<KnowledgeView, String> {
    knowledge::knowledge_view(&book_path).map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_knowledge_add(
    book_path: String,
    expected_revision: Option<String>,
    draft: KnowledgeEntryDraft,
) -> Result<KnowledgeView, String> {
    knowledge::add(&book_path, expected_revision.as_deref(), draft)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_knowledge_replace(
    book_path: String,
    expected_revision: Option<String>,
    id: String,
    draft: KnowledgeEntryDraft,
) -> Result<KnowledgeView, String> {
    knowledge::replace(&book_path, expected_revision.as_deref(), &id, draft)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_knowledge_set_status(
    book_path: String,
    expected_revision: Option<String>,
    id: String,
    status: String,
) -> Result<KnowledgeView, String> {
    knowledge::set_status(&book_path, expected_revision.as_deref(), &id, &status)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_knowledge_remove(
    book_path: String,
    expected_revision: Option<String>,
    id: String,
) -> Result<KnowledgeView, String> {
    knowledge::remove(&book_path, expected_revision.as_deref(), &id)
        .map_err(|error| format!("{error:#}"))
}
