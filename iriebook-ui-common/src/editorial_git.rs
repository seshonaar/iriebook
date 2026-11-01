//! Save-before-Git orchestration. The adapter submits exact editor buffers once;
//! this shared workflow settles them before invoking the injected repository boundary.
use crate::{
    editorial_commands::{EditorChapterInput, EditorWriteResult},
    editorial_sessions::EditorialSessions,
};
use anyhow::{Result, ensure};
use iriebook::{
    managers::repository_manager::RepositoryManager,
    utilities::{editorial_drafts::EditorialToken, translation::EditionId},
};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{future::Future, path::Path};

#[derive(Debug, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct EditorGitInput {
    #[specta(type = String)]
    pub edition_id: EditionId,
    #[specta(type = String)]
    pub expected_revision: EditorialToken,
    pub edit: Option<EditorChapterInput>,
}

#[derive(Debug, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct EditorGitRequest {
    pub workspace_path: String,
    pub message: String,
    pub editors: Vec<EditorGitInput>,
}

#[derive(Debug, Serialize, Type)]
pub struct EditorGitOutcome {
    #[specta(type = String)]
    pub edition_id: EditionId,
    pub settlement: Option<EditorWriteResult>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Type)]
pub struct EditorGitResult {
    pub settlements: Vec<EditorGitOutcome>,
    pub message: Option<String>,
    pub error: Option<String>,
}

pub trait EditorialRepositorySave: Sync {
    fn save(
        &self,
        path: &Path,
        message: &str,
    ) -> impl Future<Output = std::result::Result<String, String>> + Send;
}

impl EditorialRepositorySave for RepositoryManager {
    async fn save(&self, path: &Path, message: &str) -> std::result::Result<String, String> {
        crate::git_operations::save_repository(path, message, self).await
    }
}

pub async fn save<P: EditorialRepositorySave>(
    sessions: &EditorialSessions,
    request: EditorGitRequest,
    publisher: &P,
) -> Result<EditorGitResult> {
    ensure!(
        !request.message.trim().is_empty(),
        "A Git commit message is required"
    );
    let path = Path::new(&request.workspace_path);
    let lease = sessions.reserve_settlement(path, &request.editors)?;
    let (settlements, failed) = lease.settle_all(request.editors);
    let (message, error) = if failed {
        (None, Some("Editor settlement failed; Git was not started. Preserved input requires explicit review or retry.".into()))
    } else {
        match publisher.save(path, &request.message).await {
            Ok(message) => (Some(message), None),
            Err(error) => (None, Some(error)),
        }
    };
    Ok(EditorGitResult {
        settlements,
        message,
        error,
    })
}
