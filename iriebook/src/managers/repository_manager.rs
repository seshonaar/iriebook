//! Repository Manager
//!
//! Orchestrates high-level git workflows for the library folder.
//! This Manager coordinates version control operations but delegates
//! all low-level git operations to the GitAccess trait implementation.
//!
//! Workflows:
//! 1. Initialize workspace (clone from GitHub)
//! 2. Sync workspace (pull with rebase, retry pending pushes)
//! 3. Save workspace (commit and push changes)
//! 4. Query status and history

use crate::engines::rebase_conflict_instructions;
use crate::resource_access::file::OUTPUT_DIR_NAME;
use crate::resource_access::traits::{GitAccess, PullRebaseConflict, PullRebaseOutcome};
use crate::utilities::error::IrieBookError;
use crate::utilities::types::{GitCommit, GitRebaseConflict};
use std::path::Path;
use std::sync::Arc;
use tracing::{debug, info, instrument, warn};

/// Result of sync operation
#[derive(Debug, Clone, PartialEq)]
pub enum SyncResult {
    /// Successfully synced from remote
    Synced,
    /// Successfully synced and pushed pending commits
    SyncedAndPushed,
    /// Synced successfully but push failed (will retry later)
    SyncedPushFailed(String),
    /// Rebase stopped on conflicts and was canceled back to the previous local state
    RebaseConflict(GitRebaseConflict),
}

/// Result of save operation
#[derive(Debug, Clone, PartialEq)]
pub enum SaveResult {
    /// Successfully committed locally without a remote push
    SavedLocally,
    /// Successfully committed and pushed
    SavedAndPushed,
    /// Successfully committed but push pending (offline or failed)
    SavedPushPending(String),
    /// No changes to commit
    NothingToCommit,
    /// Rebase stopped on conflicts and was canceled; any local commit remains pending
    RebaseConflict(GitRebaseConflict),
}

/// Git repository status for UI display
#[derive(Debug, Clone, PartialEq)]
pub enum GitSyncStatus {
    /// Repository not initialized (.git not present)
    Uninitialized,
    /// Working directory clean, in sync with remote
    Clean,
    /// Has commits that need to be pushed
    NeedsPush,
    /// Remote has commits that need to be pulled
    NeedsPull,
    /// Has uncommitted changes
    Dirty,
}

/// Repository Manager for orchestrating git workflows
pub struct RepositoryManager {
    git_access: Arc<dyn GitAccess>,
}

fn recovery_conflict(conflict: PullRebaseConflict) -> GitRebaseConflict {
    let instructions = rebase_conflict_instructions(
        &conflict.repository_path,
        &conflict.branch,
        &conflict.remote_ref,
        &conflict.files,
    );
    GitRebaseConflict {
        repository_path: conflict.repository_path,
        branch: conflict.branch,
        remote_ref: conflict.remote_ref,
        files: conflict.files,
        instructions,
    }
}

impl RepositoryManager {
    /// Create a new repository manager
    ///
    /// # Arguments
    /// * `git_access` - Git access implementation (trait object)
    pub fn new(git_access: Arc<dyn GitAccess>) -> Self {
        Self { git_access }
    }

    /// Initialize workspace by cloning from GitHub
    ///
    /// # Arguments
    /// * `workspace_path` - Path where repository should be cloned
    /// * `github_url` - GitHub repository URL (HTTPS)
    /// * `token` - GitHub OAuth token for authentication
    ///
    /// # Returns
    /// * `Ok(())` if workspace initialized successfully
    /// * `Err(IrieBookError)` if initialization fails
    #[instrument(skip(self, token), fields(path = %workspace_path.display()))]
    pub async fn initialize_workspace(
        &self,
        workspace_path: &Path,
        github_url: &str,
        token: &str,
    ) -> Result<(), IrieBookError> {
        info!("Initializing workspace");

        // Clone repository
        self.git_access
            .clone_repository(github_url, workspace_path, token)?;
        debug!("Repository cloned");

        // Ensure .gitignore exists with irie/ and output folder
        self.ensure_gitignore(workspace_path)?;

        info!("Workspace initialized successfully");

        Ok(())
    }

    /// Sync workspace: verify clean working dir + rebase local commits + retry pending push
    ///
    /// Unsaved work must first be saved explicitly; syncing never discards it.
    /// Genuine conflicts remain available for external resolution.
    ///
    /// # Arguments
    /// * `workspace_path` - Path to the workspace repository
    /// * `token` - GitHub OAuth token for authentication
    ///
    /// # Returns
    /// * `Ok(SyncResult)` with sync result
    /// * `Err(IrieBookError)` if sync fails
    #[instrument(skip(self, token), fields(path = %workspace_path.display()))]
    pub async fn sync_workspace(
        &self,
        workspace_path: &Path,
        token: &str,
    ) -> Result<SyncResult, IrieBookError> {
        info!("Starting workspace sync");

        // Validate only: never reset, clean, or silently stash local editorial work.
        self.git_access.prepare_for_rebase(workspace_path)?;
        debug!("Prepared for rebase");

        // Pull with rebase: keeps local commits, merges with remote
        let outcome = self.git_access.pull_rebase_ours(workspace_path, token)?;
        if let PullRebaseOutcome::Conflict(conflict) = outcome {
            debug!("Sync rebase canceled after conflicts");
            return Ok(SyncResult::RebaseConflict(recovery_conflict(conflict)));
        }
        debug!("Pulled with rebase");

        // Retry pending push if any
        match self.has_pending_push(workspace_path) {
            Ok(true) => match self.git_access.push(workspace_path, token) {
                Ok(()) => {
                    info!("Sync complete with push");
                    Ok(SyncResult::SyncedAndPushed)
                }
                Err(e) => {
                    warn!(error = %e, "Sync complete but push failed");
                    Ok(SyncResult::SyncedPushFailed(e.to_string()))
                }
            },
            Ok(false) => {
                info!("Sync complete");
                Ok(SyncResult::Synced)
            }
            Err(e) => Err(e),
        }
    }

    /// Reset workspace local changes
    ///
    /// Discards all uncommitted local changes in the working tree and index.
    #[instrument(skip(self), fields(path = %workspace_path.display()))]
    pub async fn reset_workspace(&self, workspace_path: &Path) -> Result<(), IrieBookError> {
        info!("Resetting local changes");
        self.git_access.discard_local_changes(workspace_path)?;
        Ok(())
    }

    /// Save a local revision: optional local-repository initialization, then commit.
    ///
    /// Never contacts or pushes to a remote. When the folder is not initialized yet,
    /// creates a local repository and the standard `.gitignore`. Missing Git identity
    /// receives a repository-local fallback without overriding configured values.
    #[instrument(skip(self), fields(path = %workspace_path.display()))]
    pub async fn save_local_workspace(
        &self,
        workspace_path: &Path,
        message: &str,
    ) -> Result<SaveResult, IrieBookError> {
        info!("Saving local revision");

        if !self.git_access.is_repository(workspace_path) {
            self.git_access.initialize_repository(workspace_path)?;
            self.ensure_gitignore(workspace_path)?;
        }

        if !self.git_access.has_uncommitted_changes(workspace_path)? {
            debug!("No changes to commit");
            return Ok(SaveResult::NothingToCommit);
        }

        self.git_access
            .ensure_local_commit_identity(workspace_path)?;
        self.git_access.add_all(workspace_path)?;
        match self.git_access.commit(workspace_path, message) {
            Ok(commit_hash) => {
                debug!(hash = %commit_hash, "Local revision committed");
                Ok(SaveResult::SavedLocally)
            }
            Err(error) if error.to_string().contains("Nothing to commit") => {
                debug!("No stageable changes to commit after add_all");
                Ok(SaveResult::NothingToCommit)
            }
            Err(error) => Err(error),
        }
    }

    /// Configured remote URL for the repository, when present.
    pub fn remote_url(&self, workspace_path: &Path) -> Option<String> {
        self.git_access.get_remote_url(workspace_path).ok()
    }

    /// Save workspace: commit + push
    ///
    /// # Arguments
    /// * `workspace_path` - Path to the workspace repository
    /// * `message` - Commit message
    /// * `token` - GitHub OAuth token for authentication
    ///
    /// # Returns
    /// * `Ok(SaveResult)` with save result
    /// * `Err(IrieBookError)` if save fails
    #[instrument(skip(self, token), fields(path = %workspace_path.display()))]
    pub async fn save_workspace(
        &self,
        workspace_path: &Path,
        message: &str,
        token: &str,
    ) -> Result<SaveResult, IrieBookError> {
        info!("Saving workspace");

        // Check if there are changes to commit
        let mut committed = false;
        let has_changes = self.git_access.has_uncommitted_changes(workspace_path)?;

        if has_changes {
            self.git_access.add_all(workspace_path)?;
            match self.git_access.commit(workspace_path, message) {
                Ok(commit_hash) => {
                    committed = true;
                    debug!(hash = %commit_hash, "Changes committed");
                }
                Err(e) if e.to_string().contains("Nothing to commit") => {
                    debug!("No stageable changes to commit after add_all");
                }
                Err(e) => return Err(e),
            }
        } else {
            debug!("No changes to commit");
        }

        // Integrate remote changes before pushing, whether local work was just
        // committed or only pending. This avoids non-fast-forward push failures.
        let outcome = self.git_access.pull_rebase_ours(workspace_path, token)?;
        if let PullRebaseOutcome::Conflict(conflict) = outcome {
            debug!("Save rebase canceled after conflicts");
            return Ok(SaveResult::RebaseConflict(recovery_conflict(conflict)));
        }

        // Try to push (whether new commit or pending)
        match self.git_access.push(workspace_path, token) {
            Ok(()) => {
                info!("Saved and pushed");
                Ok(SaveResult::SavedAndPushed)
            }
            Err(e) => {
                // Mark as pending push for next sync/save
                if committed {
                    warn!(error = %e, "Saved but push pending");
                    Ok(SaveResult::SavedPushPending(e.to_string()))
                } else {
                    debug!("Nothing to commit and push failed");
                    Ok(SaveResult::NothingToCommit)
                }
            }
        }
    }

    /// Get commit history
    ///
    /// # Arguments
    /// * `workspace_path` - Path to the workspace repository
    /// * `limit` - Maximum number of commits to retrieve
    ///
    /// # Returns
    /// * `Ok(Vec<GitCommit>)` with commit history
    /// * `Err(IrieBookError)` if operation fails
    pub fn get_history(
        &self,
        workspace_path: &Path,
        limit: usize,
        since_timestamp: Option<u32>,
    ) -> Result<Vec<GitCommit>, IrieBookError> {
        self.git_access
            .get_log(workspace_path, limit, since_timestamp)
    }

    /// Get repository sync status
    ///
    /// # Arguments
    /// * `workspace_path` - Path to the workspace repository
    ///
    /// # Returns
    /// * `Ok(GitSyncStatus)` with sync status
    /// * `Err(IrieBookError)` if operation fails
    pub fn get_sync_status(&self, workspace_path: &Path) -> Result<GitSyncStatus, IrieBookError> {
        if !self.git_access.is_repository(workspace_path) {
            return Ok(GitSyncStatus::Uninitialized);
        }

        let status = self.git_access.get_status(workspace_path)?;

        // Without a remote, local commits are complete revisions rather than pending pushes.
        if self.remote_url(workspace_path).is_none() {
            return Ok(if status.has_uncommitted {
                GitSyncStatus::Dirty
            } else {
                GitSyncStatus::Clean
            });
        }

        // Determine sync status based on git status
        let sync_status = match (
            status.has_uncommitted,
            status.ahead_by > 0,
            status.behind_by > 0,
        ) {
            (true, _, _) => GitSyncStatus::Dirty,
            (false, true, _) => GitSyncStatus::NeedsPush,
            (false, false, true) => GitSyncStatus::NeedsPull,
            (false, false, false) => GitSyncStatus::Clean,
        };

        Ok(sync_status)
    }

    /// Ensure .gitignore exists with proper exclusions
    ///
    /// # Arguments
    /// * `workspace_path` - Path to the workspace repository
    ///
    /// # Returns
    /// * `Ok(())` if .gitignore created/updated successfully
    /// * `Err(IrieBookError)` if operation fails
    fn ensure_gitignore(&self, workspace_path: &Path) -> Result<(), IrieBookError> {
        use std::io::Write;

        let gitignore_path = workspace_path.join(".gitignore");
        let existing = match std::fs::read_to_string(&gitignore_path) {
            Ok(content) => content,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(source) => {
                return Err(IrieBookError::FileRead {
                    path: gitignore_path.display().to_string(),
                    source,
                });
            }
        };
        let mut additions = String::new();
        for rule in ["irie/".to_string(), format!("{}/", OUTPUT_DIR_NAME)] {
            if !existing.lines().any(|line| line.trim() == rule) {
                additions.push_str(&rule);
                additions.push('\n');
            }
        }
        if additions.is_empty() {
            return Ok(());
        }
        if !existing.is_empty() && !existing.ends_with('\n') {
            additions.insert(0, '\n');
        }

        // Preserve repository-specific exclusions (especially credentials and local settings).
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&gitignore_path)
            .and_then(|mut file| file.write_all(additions.as_bytes()))
            .map_err(|source| IrieBookError::FileWrite {
                path: gitignore_path.display().to_string(),
                source,
            })?;

        Ok(())
    }

    /// Check if there are commits that need to be pushed
    ///
    /// # Arguments
    /// * `workspace_path` - Path to the workspace repository
    ///
    /// # Returns
    /// * `Ok(true)` if there are commits ahead of remote
    /// * `Ok(false)` if repository is in sync
    /// * `Err(IrieBookError)` if operation fails
    fn has_pending_push(&self, workspace_path: &Path) -> Result<bool, IrieBookError> {
        let status = self.git_access.get_status(workspace_path)?;
        Ok(status.ahead_by > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utilities::types::GitStatus;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    // Mock implementation of GitAccess for testing
    struct MockGitAccess {
        is_repo: bool,
        has_uncommitted: bool,
        ahead_by: usize,
        behind_by: usize,
    }

    impl GitAccess for MockGitAccess {
        fn clone_repository(
            &self,
            _url: &str,
            _path: &Path,
            _token: &str,
        ) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn get_remote_url(&self, _repo_path: &Path) -> Result<String, IrieBookError> {
            Ok("https://github.com/user/repo.git".to_string())
        }

        fn is_repository(&self, _path: &Path) -> bool {
            self.is_repo
        }

        fn initialize_repository(&self, _path: &Path) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn ensure_local_commit_identity(&self, _repo_path: &Path) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn add_all(&self, _repo_path: &Path) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn commit(&self, _repo_path: &Path, _message: &str) -> Result<String, IrieBookError> {
            Ok("abc123".to_string())
        }

        fn pull_rebase_ours(
            &self,
            _repo_path: &Path,
            _token: &str,
        ) -> Result<PullRebaseOutcome, IrieBookError> {
            Ok(PullRebaseOutcome::UpToDate)
        }

        fn push(&self, _repo_path: &Path, _token: &str) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn get_log(
            &self,
            _repo_path: &Path,
            _limit: usize,
            _since_timestamp: Option<u32>,
        ) -> Result<Vec<GitCommit>, IrieBookError> {
            Ok(vec![])
        }

        fn get_status(&self, _repo_path: &Path) -> Result<GitStatus, IrieBookError> {
            Ok(GitStatus {
                ahead_by: self.ahead_by,
                behind_by: self.behind_by,
                has_uncommitted: self.has_uncommitted,
            })
        }

        fn has_uncommitted_changes(&self, _repo_path: &Path) -> Result<bool, IrieBookError> {
            Ok(self.has_uncommitted)
        }

        fn get_changed_files(
            &self,
            _repo_path: &Path,
            _commit_hash: &str,
        ) -> Result<Vec<String>, IrieBookError> {
            Ok(vec![])
        }

        fn discard_local_changes(&self, _repo_path: &Path) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn prepare_for_rebase(&self, _repo_path: &Path) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn get_folder_status(
            &self,
            _repo_path: &Path,
            _folder_path: &Path,
        ) -> Result<bool, IrieBookError> {
            Ok(false)
        }

        fn get_all_changed_files(
            &self,
            _repo_path: &Path,
        ) -> Result<Vec<std::path::PathBuf>, IrieBookError> {
            Ok(vec![])
        }
    }

    #[test]
    fn sync_status_uninitialized_when_not_repo() {
        let mock_git = Arc::new(MockGitAccess {
            is_repo: false,
            has_uncommitted: false,
            ahead_by: 0,
            behind_by: 0,
        });

        let manager = RepositoryManager::new(mock_git);
        let status = manager.get_sync_status(Path::new("/tmp/test")).unwrap();

        assert_eq!(status, GitSyncStatus::Uninitialized);
    }

    #[test]
    fn sync_status_clean_when_no_changes() {
        let mock_git = Arc::new(MockGitAccess {
            is_repo: true,
            has_uncommitted: false,
            ahead_by: 0,
            behind_by: 0,
        });

        let manager = RepositoryManager::new(mock_git);
        let status = manager.get_sync_status(Path::new("/tmp/test")).unwrap();

        assert_eq!(status, GitSyncStatus::Clean);
    }

    #[test]
    fn sync_status_dirty_when_uncommitted_changes() {
        let mock_git = Arc::new(MockGitAccess {
            is_repo: true,
            has_uncommitted: true,
            ahead_by: 0,
            behind_by: 0,
        });

        let manager = RepositoryManager::new(mock_git);
        let status = manager.get_sync_status(Path::new("/tmp/test")).unwrap();

        assert_eq!(status, GitSyncStatus::Dirty);
    }

    #[test]
    fn sync_status_needs_push_when_ahead() {
        let mock_git = Arc::new(MockGitAccess {
            is_repo: true,
            has_uncommitted: false,
            ahead_by: 2,
            behind_by: 0,
        });

        let manager = RepositoryManager::new(mock_git);
        let status = manager.get_sync_status(Path::new("/tmp/test")).unwrap();

        assert_eq!(status, GitSyncStatus::NeedsPush);
    }

    #[test]
    fn sync_status_needs_pull_when_behind() {
        let mock_git = Arc::new(MockGitAccess {
            is_repo: true,
            has_uncommitted: false,
            ahead_by: 0,
            behind_by: 3,
        });

        let manager = RepositoryManager::new(mock_git);
        let status = manager.get_sync_status(Path::new("/tmp/test")).unwrap();

        assert_eq!(status, GitSyncStatus::NeedsPull);
    }

    struct SaveTestMockGitAccess {
        has_uncommitted_sequence: Mutex<Vec<bool>>,
        commit_returns_nothing: bool,
        pull_outcome: PullRebaseOutcome,
        add_all_calls: AtomicUsize,
        commit_calls: AtomicUsize,
        pull_rebase_calls: AtomicUsize,
        push_calls: AtomicUsize,
    }

    impl SaveTestMockGitAccess {
        fn new(has_uncommitted_sequence: Vec<bool>, commit_returns_nothing: bool) -> Self {
            Self {
                has_uncommitted_sequence: Mutex::new(has_uncommitted_sequence),
                commit_returns_nothing,
                pull_outcome: PullRebaseOutcome::Rebased,
                add_all_calls: AtomicUsize::new(0),
                commit_calls: AtomicUsize::new(0),
                pull_rebase_calls: AtomicUsize::new(0),
                push_calls: AtomicUsize::new(0),
            }
        }

        fn with_pull_outcome(mut self, outcome: PullRebaseOutcome) -> Self {
            self.pull_outcome = outcome;
            self
        }
    }

    impl GitAccess for SaveTestMockGitAccess {
        fn clone_repository(
            &self,
            _url: &str,
            _path: &Path,
            _token: &str,
        ) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn get_remote_url(&self, _repo_path: &Path) -> Result<String, IrieBookError> {
            Ok("https://github.com/user/repo.git".to_string())
        }

        fn is_repository(&self, _path: &Path) -> bool {
            true
        }

        fn initialize_repository(&self, _path: &Path) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn ensure_local_commit_identity(&self, _repo_path: &Path) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn add_all(&self, _repo_path: &Path) -> Result<(), IrieBookError> {
            self.add_all_calls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }

        fn commit(&self, _repo_path: &Path, _message: &str) -> Result<String, IrieBookError> {
            self.commit_calls.fetch_add(1, Ordering::SeqCst);
            if self.commit_returns_nothing {
                return Err(IrieBookError::Git("Nothing to commit".to_string()));
            }
            Ok("abc123".to_string())
        }

        fn pull_rebase_ours(
            &self,
            _repo_path: &Path,
            _token: &str,
        ) -> Result<PullRebaseOutcome, IrieBookError> {
            self.pull_rebase_calls.fetch_add(1, Ordering::SeqCst);
            Ok(self.pull_outcome.clone())
        }

        fn push(&self, _repo_path: &Path, _token: &str) -> Result<(), IrieBookError> {
            self.push_calls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }

        fn get_log(
            &self,
            _repo_path: &Path,
            _limit: usize,
            _since_timestamp: Option<u32>,
        ) -> Result<Vec<GitCommit>, IrieBookError> {
            Ok(vec![])
        }

        fn get_status(&self, _repo_path: &Path) -> Result<GitStatus, IrieBookError> {
            Ok(GitStatus {
                ahead_by: 0,
                behind_by: 0,
                has_uncommitted: false,
            })
        }

        fn has_uncommitted_changes(&self, _repo_path: &Path) -> Result<bool, IrieBookError> {
            let mut sequence = self.has_uncommitted_sequence.lock().unwrap();
            if sequence.is_empty() {
                Ok(false)
            } else {
                Ok(sequence.remove(0))
            }
        }

        fn get_changed_files(
            &self,
            _repo_path: &Path,
            _commit_hash: &str,
        ) -> Result<Vec<String>, IrieBookError> {
            Ok(vec![])
        }

        fn discard_local_changes(&self, _repo_path: &Path) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn prepare_for_rebase(&self, _repo_path: &Path) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn get_folder_status(
            &self,
            _repo_path: &Path,
            _folder_path: &Path,
        ) -> Result<bool, IrieBookError> {
            Ok(false)
        }

        fn get_all_changed_files(
            &self,
            _repo_path: &Path,
        ) -> Result<Vec<std::path::PathBuf>, IrieBookError> {
            Ok(vec![])
        }
    }

    #[tokio::test]
    async fn save_workspace_no_changes_rebases_and_pushes() {
        let mock_git = Arc::new(SaveTestMockGitAccess::new(vec![false], false));
        let manager = RepositoryManager::new(mock_git.clone());

        let result = manager
            .save_workspace(Path::new("/tmp/test"), "msg", "token")
            .await
            .unwrap();

        assert_eq!(result, SaveResult::SavedAndPushed);
        assert_eq!(mock_git.add_all_calls.load(Ordering::SeqCst), 0);
        assert_eq!(mock_git.commit_calls.load(Ordering::SeqCst), 0);
        assert_eq!(mock_git.pull_rebase_calls.load(Ordering::SeqCst), 1);
        assert_eq!(mock_git.push_calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn save_workspace_skips_empty_commit_when_changes_disappear_after_add_all() {
        let mock_git = Arc::new(SaveTestMockGitAccess::new(vec![true], true));
        let manager = RepositoryManager::new(mock_git.clone());

        let result = manager
            .save_workspace(Path::new("/tmp/test"), "msg", "token")
            .await
            .unwrap();

        assert_eq!(result, SaveResult::SavedAndPushed);
        assert_eq!(mock_git.add_all_calls.load(Ordering::SeqCst), 1);
        assert_eq!(mock_git.commit_calls.load(Ordering::SeqCst), 1);
        assert_eq!(mock_git.pull_rebase_calls.load(Ordering::SeqCst), 1);
        assert_eq!(mock_git.push_calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn save_workspace_with_changes_commits_rebases_and_pushes() {
        let mock_git = Arc::new(SaveTestMockGitAccess::new(vec![true], false));
        let manager = RepositoryManager::new(mock_git.clone());

        let result = manager
            .save_workspace(Path::new("/tmp/test"), "msg", "token")
            .await
            .unwrap();

        assert_eq!(result, SaveResult::SavedAndPushed);
        assert_eq!(mock_git.add_all_calls.load(Ordering::SeqCst), 1);
        assert_eq!(mock_git.commit_calls.load(Ordering::SeqCst), 1);
        assert_eq!(mock_git.pull_rebase_calls.load(Ordering::SeqCst), 1);
        assert_eq!(mock_git.push_calls.load(Ordering::SeqCst), 1);
    }

    fn conflict_outcome() -> PullRebaseOutcome {
        PullRebaseOutcome::Conflict(PullRebaseConflict {
            repository_path: "/tmp/test".to_string(),
            branch: "master".to_string(),
            remote_ref: "origin/master".to_string(),
            files: vec!["manuscript.md".to_string()],
        })
    }

    #[tokio::test]
    async fn save_workspace_conflict_keeps_local_commit_and_returns_recovery_prompt() {
        let mock_git = Arc::new(
            SaveTestMockGitAccess::new(vec![true], false).with_pull_outcome(conflict_outcome()),
        );
        let manager = RepositoryManager::new(mock_git.clone());

        let result = manager
            .save_workspace(Path::new("/tmp/test"), "msg", "token")
            .await
            .unwrap();

        let SaveResult::RebaseConflict(conflict) = result else {
            panic!("expected rebase conflict, got {result:?}");
        };
        assert_eq!(conflict.repository_path, "/tmp/test");
        assert_eq!(conflict.branch, "master");
        assert_eq!(conflict.remote_ref, "origin/master");
        assert_eq!(conflict.files, vec!["manuscript.md"]);
        assert!(conflict.instructions.contains("Repository: /tmp/test"));
        assert!(
            conflict
                .instructions
                .contains("git -C '/tmp/test' rebase 'origin/master'")
        );
        assert!(conflict.instructions.contains("- manuscript.md"));
        assert_eq!(mock_git.add_all_calls.load(Ordering::SeqCst), 1);
        assert_eq!(mock_git.commit_calls.load(Ordering::SeqCst), 1);
        assert_eq!(mock_git.pull_rebase_calls.load(Ordering::SeqCst), 1);
        assert_eq!(mock_git.push_calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn sync_workspace_conflict_returns_recovery_prompt_without_push() {
        let mock_git = Arc::new(
            SaveTestMockGitAccess::new(vec![], false).with_pull_outcome(conflict_outcome()),
        );
        let manager = RepositoryManager::new(mock_git.clone());

        let result = manager
            .sync_workspace(Path::new("/tmp/test"), "token")
            .await
            .unwrap();

        let SyncResult::RebaseConflict(conflict) = result else {
            panic!("expected rebase conflict, got {result:?}");
        };
        assert!(conflict.instructions.contains("Repository: /tmp/test"));
        assert!(conflict.instructions.contains("origin/master"));
        assert_eq!(mock_git.pull_rebase_calls.load(Ordering::SeqCst), 1);
        assert_eq!(mock_git.push_calls.load(Ordering::SeqCst), 0);
    }

    struct ResetTestMockGitAccess {
        discard_calls: AtomicUsize,
    }

    impl ResetTestMockGitAccess {
        fn new() -> Self {
            Self {
                discard_calls: AtomicUsize::new(0),
            }
        }
    }

    impl GitAccess for ResetTestMockGitAccess {
        fn clone_repository(
            &self,
            _url: &str,
            _path: &Path,
            _token: &str,
        ) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn get_remote_url(&self, _repo_path: &Path) -> Result<String, IrieBookError> {
            Ok("https://github.com/user/repo.git".to_string())
        }

        fn is_repository(&self, _path: &Path) -> bool {
            true
        }

        fn initialize_repository(&self, _path: &Path) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn ensure_local_commit_identity(&self, _repo_path: &Path) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn add_all(&self, _repo_path: &Path) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn commit(&self, _repo_path: &Path, _message: &str) -> Result<String, IrieBookError> {
            Ok("abc123".to_string())
        }

        fn pull_rebase_ours(
            &self,
            _repo_path: &Path,
            _token: &str,
        ) -> Result<PullRebaseOutcome, IrieBookError> {
            Ok(PullRebaseOutcome::UpToDate)
        }

        fn push(&self, _repo_path: &Path, _token: &str) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn get_log(
            &self,
            _repo_path: &Path,
            _limit: usize,
            _since_timestamp: Option<u32>,
        ) -> Result<Vec<GitCommit>, IrieBookError> {
            Ok(vec![])
        }

        fn get_status(&self, _repo_path: &Path) -> Result<GitStatus, IrieBookError> {
            Ok(GitStatus {
                ahead_by: 0,
                behind_by: 0,
                has_uncommitted: false,
            })
        }

        fn has_uncommitted_changes(&self, _repo_path: &Path) -> Result<bool, IrieBookError> {
            Ok(false)
        }

        fn get_changed_files(
            &self,
            _repo_path: &Path,
            _commit_hash: &str,
        ) -> Result<Vec<String>, IrieBookError> {
            Ok(vec![])
        }

        fn discard_local_changes(&self, _repo_path: &Path) -> Result<(), IrieBookError> {
            self.discard_calls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }

        fn prepare_for_rebase(&self, _repo_path: &Path) -> Result<(), IrieBookError> {
            Ok(())
        }

        fn get_folder_status(
            &self,
            _repo_path: &Path,
            _folder_path: &Path,
        ) -> Result<bool, IrieBookError> {
            Ok(false)
        }

        fn get_all_changed_files(
            &self,
            _repo_path: &Path,
        ) -> Result<Vec<std::path::PathBuf>, IrieBookError> {
            Ok(vec![])
        }
    }

    #[tokio::test]
    async fn reset_workspace_discards_local_changes() {
        let mock_git = Arc::new(ResetTestMockGitAccess::new());
        let manager = RepositoryManager::new(mock_git.clone());

        manager
            .reset_workspace(Path::new("/tmp/test"))
            .await
            .unwrap();

        assert_eq!(mock_git.discard_calls.load(Ordering::SeqCst), 1);
    }
}
