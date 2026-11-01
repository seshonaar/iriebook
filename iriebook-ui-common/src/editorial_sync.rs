//! Get Latest orchestration. Editors settle before the pull, through the same
//! machine-local reservation that guards Save to GitHub and library switching.
use crate::{
    editorial_git::{EditorGitInput, EditorGitResult},
    editorial_sessions::EditorialSessions,
};
use anyhow::Result;
use iriebook::managers::repository_manager::RepositoryManager;
use serde::Deserialize;
use specta::Type;
use std::{future::Future, path::Path};

/// A pull has no commit message; editor buffers and library scope are identical
/// to the Save batch, so both reuse the shared settlement outcome types.
#[derive(Debug, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct EditorLatestRequest {
    pub workspace_path: String,
    pub editors: Vec<EditorGitInput>,
}

/// Injected repository boundary so the shared workflow is testable without a
/// remote and so credential/Git volatility stays outside editorial policy.
pub trait EditorialRepositoryLatest: Sync {
    fn latest(
        &self,
        path: &Path,
    ) -> impl Future<Output = std::result::Result<String, String>> + Send;
}

impl EditorialRepositoryLatest for RepositoryManager {
    async fn latest(&self, path: &Path) -> std::result::Result<String, String> {
        crate::git_operations::sync_repository(path, self).await
    }
}

pub async fn latest<P: EditorialRepositoryLatest>(
    sessions: &EditorialSessions,
    request: EditorLatestRequest,
    source: &P,
) -> Result<EditorGitResult> {
    let path = Path::new(&request.workspace_path);
    let lease = sessions.reserve_settlement(path, &request.editors)?;
    let (settlements, failed) = lease.settle_all(request.editors);
    let (message, error) = if failed {
        (None, Some("Editor settlement failed; Get Latest was not started. Preserved input requires explicit review or retry.".into()))
    } else {
        match source.latest(path).await {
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
