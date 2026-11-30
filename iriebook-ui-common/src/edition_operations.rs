//! Creation and rescan orchestration; the desktop adapter makes only one call.

use crate::{
    AppState, book_catalog::BookIdentity, book_scanner::scan_for_books, ui_state::BookInfo,
};
use anyhow::{Context, Result, ensure};
use iriebook::managers::edition_manager::CreateEditionRequest;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct EditionCreationRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_name: Option<String>,
    pub name: String,
    pub source_language: String,
    pub target_language: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct EditionCreationResult {
    pub books: Vec<BookInfo>,
    pub created_path: String,
}

pub fn create_edition_with_rescan(
    state: &AppState,
    source: &Path,
    request: EditionCreationRequest,
) -> Result<EditionCreationResult> {
    let workspace = state.workspace_path();
    let canonical_root = workspace.canonicalize()?;
    let canonical_source = source.canonicalize()?;
    ensure!(
        canonical_source.starts_with(&canonical_root),
        "Original manuscript must be inside the active library"
    );
    let books = scan_for_books(workspace)?;
    let book = books
        .iter()
        .find(|book| book.path.as_path().canonicalize().ok().as_ref() == Some(&canonical_source))
        .context("Select a discovered original manuscript")?;
    ensure!(
        matches!(&book.identity, BookIdentity::Original { issues, .. } if issues.is_empty()),
        "Select an original with unambiguous identity, not an edition"
    );
    let created = state.edition_manager().create(
        book.path.as_path(),
        CreateEditionRequest {
            folder_name: request.folder_name,
            name: request.name,
            source_language: request.source_language,
            target_language: request.target_language,
        },
    )?;
    let books = scan_for_books(workspace).with_context(|| format!("Edition was created at {} but the library could not be rescanned; Refresh before retrying", created.manuscript_path.display()))?;
    Ok(EditionCreationResult {
        books,
        created_path: created.manuscript_path.to_string_lossy().into_owned(),
    })
}
