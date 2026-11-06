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

use crate::state::AppStateHolder;
use iriebook_ui_common::translation_knowledge_import::{
    KnowledgeImportDecisionInput, KnowledgeImportOutcomeView, KnowledgeImportPreviewView,
    ManualInstructionCopyView,
};
use iriebook_ui_common::translation_knowledge_revision::{
    KnowledgeDecisionInput, KnowledgeRevisionApprovalView, KnowledgeRevisionFailedEvent,
    KnowledgeRevisionFinishedEvent, KnowledgeRevisionOperationView, KnowledgeRevisionProgressEvent,
    KnowledgeRevisionStartRequest, KnowledgeRevisionStartView, KnowledgeRevisionView,
};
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
pub fn translation_knowledge_revision_view(
    state: State<'_, AppStateHolder>,
    book_path: String,
    chapter: String,
) -> Result<KnowledgeRevisionView, String> {
    app_state(&state)?
        .translation_knowledge_revision()
        .view(&book_path, &chapter)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub async fn translation_knowledge_revision_start(
    app: tauri::AppHandle,
    state: State<'_, AppStateHolder>,
    book_path: String,
    request: KnowledgeRevisionStartRequest,
) -> Result<KnowledgeRevisionStartView, String> {
    let service = app_state(&state)?.translation_knowledge_revision();
    let progress_app = app.clone();
    service
        .start(
            &book_path,
            request,
            std::sync::Arc::new(move |view: KnowledgeRevisionOperationView| {
                let _ = KnowledgeRevisionProgressEvent(view).emit(&progress_app);
            }),
            Box::new(move |result| match result {
                Ok(outcome) => {
                    let _ = KnowledgeRevisionFinishedEvent(outcome).emit(&app);
                }
                Err(error) => {
                    let _ = KnowledgeRevisionFailedEvent(error).emit(&app);
                }
            }),
        )
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_knowledge_revision_apply(
    state: State<'_, AppStateHolder>,
    book_path: String,
    library_path: String,
    operation: String,
    decisions: Vec<KnowledgeDecisionInput>,
) -> Result<KnowledgeRevisionApprovalView, String> {
    app_state(&state)?
        .translation_knowledge_revision()
        .apply(&book_path, &library_path, &operation, decisions)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_knowledge_revision_reconcile(
    state: State<'_, AppStateHolder>,
    book_path: String,
    library_path: String,
    operation: String,
) -> Result<KnowledgeRevisionApprovalView, String> {
    app_state(&state)?
        .translation_knowledge_revision()
        .reconcile(&book_path, &library_path, &operation)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_knowledge_revision_cancel(
    state: State<'_, AppStateHolder>,
    book_path: String,
    operation: String,
) -> Result<KnowledgeRevisionOperationView, String> {
    app_state(&state)?
        .translation_knowledge_revision()
        .cancel(&book_path, &operation)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_knowledge_revision_acknowledge(
    state: State<'_, AppStateHolder>,
    book_path: String,
    operation: String,
    batches: Vec<u32>,
) -> Result<KnowledgeRevisionOperationView, String> {
    app_state(&state)?
        .translation_knowledge_revision()
        .acknowledge(&book_path, &operation, &batches)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_knowledge_import_preview(
    book_path: String,
    donor_path: String,
) -> Result<KnowledgeImportPreviewView, String> {
    iriebook_ui_common::translation_knowledge_import::preview(&book_path, &donor_path)
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_knowledge_import_adopt(
    book_path: String,
    donor_path: String,
    expected_donor_revision: Option<String>,
    expected_receiver_revision: Option<String>,
    decisions: Vec<KnowledgeImportDecisionInput>,
) -> Result<KnowledgeImportOutcomeView, String> {
    iriebook_ui_common::translation_knowledge_import::adopt(
        &book_path,
        &donor_path,
        expected_donor_revision.as_deref(),
        expected_receiver_revision.as_deref(),
        decisions,
    )
    .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
#[specta::specta]
pub fn translation_knowledge_import_copy_instructions(
    book_path: String,
    library_path: String,
    donor_path: String,
    expected_receiver: Option<String>,
) -> Result<ManualInstructionCopyView, String> {
    iriebook_ui_common::translation_knowledge_import::copy_manual_instructions(
        &book_path,
        &library_path,
        &donor_path,
        expected_receiver.as_deref(),
    )
    .map_err(|error| format!("{error:#}"))
}
