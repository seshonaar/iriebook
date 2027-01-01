//! Get Latest orchestration. Editors settle before the pull, through the same
//! machine-local reservation that guards Save to GitHub and library switching.
use crate::{
    editorial_git::{EditorGitInput, EditorGitResult},
    editorial_sessions::EditorialSessions,
    git_operations::GitOperationOutcome,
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
///
/// A pull cannot run over uncommitted work: settlement itself writes tracked
/// editorial state, so the workflow must ask the repository whether the tree is
/// still pullable instead of attempting a refusal it cannot recover from.
pub trait EditorialRepositoryLatest: Sync {
    fn has_local_changes(
        &self,
        path: &Path,
    ) -> impl Future<Output = std::result::Result<bool, String>> + Send;

    fn latest(
        &self,
        path: &Path,
    ) -> impl Future<Output = std::result::Result<GitOperationOutcome, String>> + Send;
}

impl EditorialRepositoryLatest for RepositoryManager {
    async fn has_local_changes(&self, path: &Path) -> std::result::Result<bool, String> {
        match self.get_sync_status(path) {
            Ok(iriebook::managers::repository_manager::GitSyncStatus::Dirty) => Ok(true),
            Ok(_) => Ok(false),
            Err(error) => Err(format!("Cannot inspect the working tree: {error}")),
        }
    }

    async fn latest(&self, path: &Path) -> std::result::Result<GitOperationOutcome, String> {
        crate::git_operations::sync_repository_outcome(path, self).await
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
    let (message, error, conflict) = if failed {
        (
            None,
            Some(
                "Editor settlement failed; Get Latest was not started. Preserved input requires explicit review or retry."
                    .into(),
            ),
            None,
        )
    } else {
        // Editorial files are tracked, so a settlement that wrote anything leaves the
        // tree dirty and the repository deliberately refuses to pull over it. Report
        // that two-step contract instead of surfacing an unrecoverable refusal.
        match source.has_local_changes(path).await {
            Err(error) => (None, Some(error), None),
            Ok(true) => (
                None,
                Some("Editorial work is now saved in this library but is not committed. Use Save to GitHub first, then Get Latest; the repository refuses to pull over uncommitted work.".into()),
                None,
            ),
            Ok(false) => match source.latest(path).await {
                Ok(GitOperationOutcome::Completed(message)) => (Some(message), None, None),
                Ok(GitOperationOutcome::RebaseConflict(conflict)) => {
                    (None, None, Some(conflict))
                }
                Err(error) => (None, Some(error), None),
            },
        }
    };
    Ok(EditorGitResult {
        settlements,
        message,
        error,
        conflict,
    })
}
