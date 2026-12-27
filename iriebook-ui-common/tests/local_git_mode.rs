use iriebook::managers::repository_manager::RepositoryManager;
use iriebook::resource_access::{
    GitClient,
    remote_credentials::{GitHubRemoteCredentials, RemoteCredentialProvider},
    traits::GitAccess,
};
use iriebook_ui_common::{
    GitSyncStatus, GitWorkspaceMode,
    git_operations::{
        get_sync_status_with_provider, save_repository_with_provider,
        sync_repository_with_provider, workspace_mode_with_provider,
    },
};
use std::{fs, path::Path, process::Command, sync::Arc};
use tempfile::TempDir;

struct StaticCredentials(Option<&'static str>);

impl RemoteCredentialProvider for StaticCredentials {
    fn credential_for(&self, _remote_url: &str) -> Option<String> {
        self.0.map(str::to_string)
    }
}

fn git(path: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(args)
        .current_dir(path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn github_repo() -> TempDir {
    let temp = TempDir::new().unwrap();
    git(temp.path(), &["init"]);
    git(
        temp.path(),
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/user/repo.git",
        ],
    );
    temp
}

#[test]
fn workspace_mode_requires_both_remote_and_provider_credentials() {
    let manager = RepositoryManager::new(Arc::new(GitClient));
    let empty = TempDir::new().unwrap();
    let authenticated = StaticCredentials(Some("token"));

    assert_eq!(
        workspace_mode_with_provider(empty.path(), &manager, &authenticated),
        GitWorkspaceMode::LocalRevision
    );

    let repo = github_repo();
    assert_eq!(
        workspace_mode_with_provider(repo.path(), &manager, &authenticated),
        GitWorkspaceMode::RemoteSync
    );
    assert_eq!(
        workspace_mode_with_provider(repo.path(), &manager, &StaticCredentials(None)),
        GitWorkspaceMode::LocalRevision
    );
}

#[test]
fn non_github_remote_stays_local_with_github_provider() {
    let temp = TempDir::new().unwrap();
    git(temp.path(), &["init"]);
    git(
        temp.path(),
        &[
            "remote",
            "add",
            "origin",
            "https://gitlab.com/user/repo.git",
        ],
    );
    let manager = RepositoryManager::new(Arc::new(GitClient));

    assert_eq!(
        workspace_mode_with_provider(temp.path(), &manager, &GitHubRemoteCredentials),
        GitWorkspaceMode::LocalRevision
    );
}

#[tokio::test]
async fn local_save_initializes_and_keeps_remote_sync_unavailable() {
    let temp = TempDir::new().unwrap();
    fs::create_dir(temp.path().join("book")).unwrap();
    fs::write(temp.path().join("book/chapter.md"), "# Chapter\n").unwrap();
    let manager = RepositoryManager::new(Arc::new(GitClient));
    let local_credentials = StaticCredentials(None);

    let message = save_repository_with_provider(
        temp.path(),
        "Save local revision",
        &manager,
        &local_credentials,
    )
    .await
    .unwrap();

    assert_eq!(message, "Revision saved successfully");
    assert!(GitClient.is_repository(temp.path()));
    assert!(GitClient.get_remote_url(temp.path()).is_err());
    assert_eq!(
        get_sync_status_with_provider(temp.path(), &manager, &local_credentials)
            .await
            .unwrap(),
        GitSyncStatus::Clean
    );
    assert!(
        sync_repository_with_provider(temp.path(), &manager, &local_credentials)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn remote_workspace_without_credentials_saves_locally_and_reports_clean_status() {
    let temp = TempDir::new().unwrap();
    fs::write(temp.path().join("chapter.md"), "# Chapter\n").unwrap();
    let manager = RepositoryManager::new(Arc::new(GitClient));
    let local_credentials = StaticCredentials(None);

    let first =
        save_repository_with_provider(temp.path(), "Revise locally", &manager, &local_credentials)
            .await
            .unwrap();
    assert_eq!(first, "Revision saved successfully");
    assert_eq!(
        get_sync_status_with_provider(temp.path(), &manager, &local_credentials)
            .await
            .unwrap(),
        GitSyncStatus::Clean
    );

    // A remote configured later still stays local-only without provider credentials.
    git(
        temp.path(),
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/user/repo.git",
        ],
    );
    fs::write(temp.path().join("chapter.md"), "# Chapter\nEdited\n").unwrap();
    let second = save_repository_with_provider(
        temp.path(),
        "Second local revision",
        &manager,
        &local_credentials,
    )
    .await
    .unwrap();
    assert_eq!(second, "Revision saved successfully");
    assert_eq!(
        get_sync_status_with_provider(temp.path(), &manager, &local_credentials)
            .await
            .unwrap(),
        GitSyncStatus::Clean
    );
}
