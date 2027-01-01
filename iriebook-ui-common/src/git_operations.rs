//! Git operations module
//!
//! Async helper functions for git operations with event emission support.
//! These functions orchestrate repository operations and provide user-friendly
//! result messages for the UI layer.

use crate::git_state::{GitCommit, GitSyncStatus, GitWorkspaceMode};
use iriebook::managers::repository_manager::{RepositoryManager, SaveResult, SyncResult};
use iriebook::resource_access::{
    GitClient,
    remote_credentials::{GitHubRemoteCredentials, RemoteCredentialProvider},
    traits::GitAccess,
};
use iriebook::utilities::types::GitRebaseConflict;
use std::path::Path;

/// Result of a remote or local Git save/sync operation.
#[derive(Debug, Clone, PartialEq)]
pub enum GitOperationOutcome {
    /// Operation completed with a user-facing message.
    Completed(String),
    /// Automatic rebase conflicted and was canceled; local state is preserved.
    RebaseConflict(GitRebaseConflict),
}

fn completed(message: impl Into<String>) -> Result<GitOperationOutcome, String> {
    Ok(GitOperationOutcome::Completed(message.into()))
}

fn outcome_message(outcome: GitOperationOutcome) -> Result<String, String> {
    match outcome {
        GitOperationOutcome::Completed(message) => Ok(message),
        GitOperationOutcome::RebaseConflict(conflict) => Err(conflict.instructions),
    }
}

/// Resolve an available credential for the repository's configured remote.
fn remote_sync_credential(
    workspace_path: &Path,
    repo_manager: &RepositoryManager,
    credentials: &dyn RemoteCredentialProvider,
) -> Option<String> {
    let remote_url = repo_manager.remote_url(workspace_path)?;
    credentials.credential_for(&remote_url)
}

/// Core-owned workspace mode using an injected remote credential provider.
pub fn workspace_mode_with_provider(
    workspace_path: &Path,
    repo_manager: &RepositoryManager,
    credentials: &dyn RemoteCredentialProvider,
) -> GitWorkspaceMode {
    if remote_sync_credential(workspace_path, repo_manager, credentials).is_some() {
        GitWorkspaceMode::RemoteSync
    } else {
        GitWorkspaceMode::LocalRevision
    }
}

/// Workspace operation mode for the configured remote provider.
pub fn get_workspace_mode(
    workspace_path: &Path,
    repo_manager: &RepositoryManager,
) -> Result<GitWorkspaceMode, String> {
    Ok(workspace_mode_with_provider(
        workspace_path,
        repo_manager,
        &GitHubRemoteCredentials,
    ))
}

/// Sync repository: pull with rebase + retry pending push.
///
/// Only available when a remote is configured and its provider supplies
/// credentials. Local-only workspaces refuse remote sync.
pub async fn sync_repository(
    workspace_path: &Path,
    repo_manager: &RepositoryManager,
) -> Result<String, String> {
    sync_repository_with_provider(workspace_path, repo_manager, &GitHubRemoteCredentials).await
}

/// Sync with an injected remote credential provider, preserving structured conflict facts.
pub async fn sync_repository_outcome_with_provider(
    workspace_path: &Path,
    repo_manager: &RepositoryManager,
    credentials: &dyn RemoteCredentialProvider,
) -> Result<GitOperationOutcome, String> {
    let token = remote_sync_credential(workspace_path, repo_manager, credentials).ok_or_else(|| {
        "Get latest is unavailable until a remote is configured and its credentials are available"
            .to_string()
    })?;

    let result = repo_manager
        .sync_workspace(workspace_path, &token)
        .await
        .map_err(|e| format!("Sync failed: {}", e))?;

    match result {
        SyncResult::Synced => completed("Synced successfully"),
        SyncResult::SyncedAndPushed => completed("Synced and pushed pending commits"),
        SyncResult::SyncedPushFailed(msg) => completed(format!("Synced, but push failed: {}", msg)),
        SyncResult::RebaseConflict(conflict) => Ok(GitOperationOutcome::RebaseConflict(conflict)),
    }
}

/// Sync with an injected remote credential provider.
pub async fn sync_repository_with_provider(
    workspace_path: &Path,
    repo_manager: &RepositoryManager,
    credentials: &dyn RemoteCredentialProvider,
) -> Result<String, String> {
    outcome_message(
        sync_repository_outcome_with_provider(workspace_path, repo_manager, credentials).await?,
    )
}

/// Sync repository, preserving structured conflict facts for the UI prompt.
pub async fn sync_repository_outcome(
    workspace_path: &Path,
    repo_manager: &RepositoryManager,
) -> Result<GitOperationOutcome, String> {
    sync_repository_outcome_with_provider(workspace_path, repo_manager, &GitHubRemoteCredentials)
        .await
}

/// Save repository as a revision: local commit without remote, or commit + push
/// when the configured remote has available credentials.
pub async fn save_repository(
    workspace_path: &Path,
    message: &str,
    repo_manager: &RepositoryManager,
) -> Result<String, String> {
    save_repository_with_provider(
        workspace_path,
        message,
        repo_manager,
        &GitHubRemoteCredentials,
    )
    .await
}

/// Save with an injected remote credential provider, preserving structured conflict facts.
pub async fn save_repository_outcome_with_provider(
    workspace_path: &Path,
    message: &str,
    repo_manager: &RepositoryManager,
    credentials: &dyn RemoteCredentialProvider,
) -> Result<GitOperationOutcome, String> {
    let result = match remote_sync_credential(workspace_path, repo_manager, credentials) {
        Some(token) => {
            repo_manager
                .save_workspace(workspace_path, message, &token)
                .await
        }
        None => {
            repo_manager
                .save_local_workspace(workspace_path, message)
                .await
        }
    }
    .map_err(|e| format!("Save failed: {}", e))?;

    match result {
        SaveResult::SavedLocally => completed("Revision saved successfully"),
        SaveResult::SavedAndPushed => completed("Committed and pushed successfully"),
        SaveResult::SavedPushPending(msg) => completed(format!("Committed, push pending: {}", msg)),
        SaveResult::NothingToCommit => completed("No changes to commit"),
        SaveResult::RebaseConflict(conflict) => Ok(GitOperationOutcome::RebaseConflict(conflict)),
    }
}

/// Save with an injected remote credential provider.
pub async fn save_repository_with_provider(
    workspace_path: &Path,
    message: &str,
    repo_manager: &RepositoryManager,
    credentials: &dyn RemoteCredentialProvider,
) -> Result<String, String> {
    outcome_message(
        save_repository_outcome_with_provider(workspace_path, message, repo_manager, credentials)
            .await?,
    )
}

/// Save repository, preserving structured conflict facts for the UI prompt.
pub async fn save_repository_outcome(
    workspace_path: &Path,
    message: &str,
    repo_manager: &RepositoryManager,
) -> Result<GitOperationOutcome, String> {
    save_repository_outcome_with_provider(
        workspace_path,
        message,
        repo_manager,
        &GitHubRemoteCredentials,
    )
    .await
}

/// Reset local repository changes (discard uncommitted work)
pub async fn reset_repository(
    workspace_path: &Path,
    repo_manager: &RepositoryManager,
) -> Result<String, String> {
    repo_manager
        .reset_workspace(workspace_path)
        .await
        .map_err(|e| format!("Reset failed: {}", e))?;

    Ok("Local changes discarded".to_string())
}

/// Get commit history
///
/// # Arguments
/// * `workspace_path` - Path to the workspace repository
/// * `repo_manager` - Repository manager instance
/// * `limit` - Maximum number of commits to retrieve
///
/// # Returns
/// * `Ok(Vec<GitCommit>)` with commit history
/// * `Err(String)` with error message
pub async fn get_commit_history(
    workspace_path: &Path,
    repo_manager: &RepositoryManager,
    limit: usize,
    since_timestamp: Option<u32>,
) -> Result<Vec<GitCommit>, String> {
    repo_manager
        .get_history(workspace_path, limit, since_timestamp)
        .map_err(|e| format!("Failed to get commit history: {}", e))
}

/// Get sync status
///
/// # Arguments
/// * `workspace_path` - Path to the workspace repository
/// * `repo_manager` - Repository manager instance
///
/// # Returns
/// * `Ok(GitSyncStatus)` with sync status
/// * `Err(String)` with error message
pub async fn get_sync_status(
    workspace_path: &Path,
    repo_manager: &RepositoryManager,
) -> Result<GitSyncStatus, String> {
    get_sync_status_with_provider(workspace_path, repo_manager, &GitHubRemoteCredentials).await
}

/// Get sync status with an injected remote credential provider.
pub async fn get_sync_status_with_provider(
    workspace_path: &Path,
    repo_manager: &RepositoryManager,
    credentials: &dyn RemoteCredentialProvider,
) -> Result<GitSyncStatus, String> {
    let status = repo_manager
        .get_sync_status(workspace_path)
        .map_err(|e| format!("Failed to get sync status: {}", e))?;

    let status = match status {
        iriebook::managers::repository_manager::GitSyncStatus::Uninitialized => {
            GitSyncStatus::Uninitialized
        }
        iriebook::managers::repository_manager::GitSyncStatus::Clean => GitSyncStatus::Clean,
        iriebook::managers::repository_manager::GitSyncStatus::NeedsPush => {
            GitSyncStatus::NeedsPush
        }
        iriebook::managers::repository_manager::GitSyncStatus::NeedsPull => {
            GitSyncStatus::NeedsPull
        }
        iriebook::managers::repository_manager::GitSyncStatus::Dirty => GitSyncStatus::Dirty,
    };

    let local_only = workspace_mode_with_provider(workspace_path, repo_manager, credentials)
        == GitWorkspaceMode::LocalRevision;
    Ok(match status {
        GitSyncStatus::Uninitialized => GitSyncStatus::Uninitialized,
        GitSyncStatus::Dirty => GitSyncStatus::Dirty,
        _ if local_only => GitSyncStatus::Clean,
        other => other,
    })
}

/// Clone a repository and initialize workspace
///
/// # Arguments
/// * `remote_url` - Remote repository URL
/// * `workspace_path` - Path where the workspace will be initialized
/// * `repo_manager` - Repository manager instance
///
/// # Returns
/// * `Ok(())` on success
/// * `Err(String)` with error message
pub async fn clone_repository(
    remote_url: &str,
    workspace_path: &Path,
    repo_manager: &RepositoryManager,
) -> Result<(), String> {
    let token = GitHubRemoteCredentials
        .credential_for(remote_url)
        .ok_or_else(|| "No credentials are available for this remote".to_string())?;

    repo_manager
        .initialize_workspace(workspace_path, remote_url, &token)
        .await
        .map_err(|e| format!("Clone failed: {}", e))
}

/// Check if a directory is a git repository
///
/// # Arguments
/// * `workspace_path` - Path to check
///
/// # Returns
/// * `Ok(true)` if directory is a git repository
/// * `Ok(false)` otherwise
pub fn check_initialized(workspace_path: &Path) -> Result<bool, String> {
    Ok(GitClient.is_repository(workspace_path))
}

/// Get the remote URL of a git repository
///
/// # Arguments
/// * `workspace_path` - Path to the repository
///
/// # Returns
/// * `Ok(String)` with remote URL
/// * `Err(String)` with error message
pub fn get_remote_url(workspace_path: &Path) -> Result<String, String> {
    GitClient
        .get_remote_url(workspace_path)
        .map_err(|e| format!("Failed to get remote URL: {}", e))
}

#[cfg(test)]
mod tests {
    // Note: These are integration tests that would require a real repository
    // For now, we're just testing that the functions are callable
    // Real tests would use a mock RepositoryManager

    #[test]
    fn test_module_compiles() {
        // This test just ensures the module compiles correctly
        // Real tests would need mocks or a test repository
    }
}
