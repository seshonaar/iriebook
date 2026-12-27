use iriebook::managers::repository_manager::{GitSyncStatus, RepositoryManager, SaveResult};
use iriebook::resource_access::{GitClient, traits::GitAccess};
use std::{fs, path::Path, process::Command, sync::Arc};
use tempfile::TempDir;

fn git(path: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

fn book_library() -> TempDir {
    let temp = TempDir::new().unwrap();
    fs::create_dir(temp.path().join("book")).unwrap();
    fs::write(temp.path().join("book/chapter.md"), "# Chapter 1\n").unwrap();
    temp
}

#[tokio::test]
async fn local_save_initializes_repository_gitignore_and_commits_without_remote() {
    let temp = book_library();
    let manager = RepositoryManager::new(Arc::new(GitClient));
    assert!(!GitClient.is_repository(temp.path()));

    let result = manager
        .save_local_workspace(temp.path(), "First revision")
        .await
        .unwrap();

    assert_eq!(result, SaveResult::SavedLocally);
    assert!(GitClient.is_repository(temp.path()));
    assert!(GitClient.get_remote_url(temp.path()).is_err());
    let gitignore = fs::read_to_string(temp.path().join(".gitignore")).unwrap();
    assert!(gitignore.lines().any(|line| line.trim() == "irie/"));
    assert!(gitignore.lines().any(|line| line.trim() == "yard/"));
    assert_eq!(
        git(temp.path(), &["log", "-1", "--pretty=%s"]),
        "First revision"
    );
    assert_eq!(
        manager.get_sync_status(temp.path()).unwrap(),
        GitSyncStatus::Clean
    );
    assert_eq!(git(temp.path(), &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn local_save_commits_subsequent_changes_and_treats_local_commits_as_clean() {
    let temp = book_library();
    let manager = RepositoryManager::new(Arc::new(GitClient));
    manager
        .save_local_workspace(temp.path(), "First revision")
        .await
        .unwrap();

    fs::write(
        temp.path().join("book/chapter.md"),
        "# Chapter 1\nRevised\n",
    )
    .unwrap();
    assert_eq!(
        manager.get_sync_status(temp.path()).unwrap(),
        GitSyncStatus::Dirty
    );

    assert_eq!(
        manager
            .save_local_workspace(temp.path(), "Revise chapter")
            .await
            .unwrap(),
        SaveResult::SavedLocally
    );
    assert_eq!(
        manager.get_sync_status(temp.path()).unwrap(),
        GitSyncStatus::Clean
    );
    assert_eq!(
        git(temp.path(), &["log", "-1", "--pretty=%s"]),
        "Revise chapter"
    );

    assert_eq!(
        manager
            .save_local_workspace(temp.path(), "Empty revision")
            .await
            .unwrap(),
        SaveResult::NothingToCommit
    );
    assert_eq!(git(temp.path(), &["rev-list", "--count", "HEAD"]), "2");
}

#[tokio::test]
async fn local_save_uses_repository_local_identity_fallback_when_missing() {
    let temp = book_library();
    git(temp.path(), &["init"]);
    git(temp.path(), &["config", "--local", "user.name", ""]);
    git(temp.path(), &["config", "--local", "user.email", ""]);
    let manager = RepositoryManager::new(Arc::new(GitClient));

    manager
        .save_local_workspace(temp.path(), "Fallback identity")
        .await
        .unwrap();

    assert_eq!(
        git(temp.path(), &["config", "--local", "--get", "user.name"]),
        "IrieBook"
    );
    assert_eq!(
        git(temp.path(), &["config", "--local", "--get", "user.email"]),
        "iriebook@local"
    );
    assert_eq!(
        git(temp.path(), &["log", "-1", "--pretty=%an <%ae>"]),
        "IrieBook <iriebook@local>"
    );
}

#[tokio::test]
async fn local_save_preserves_configured_identity() {
    let temp = book_library();
    git(temp.path(), &["init"]);
    git(
        temp.path(),
        &["config", "--local", "user.name", "Ada Author"],
    );
    git(
        temp.path(),
        &["config", "--local", "user.email", "ada@example.test"],
    );
    let manager = RepositoryManager::new(Arc::new(GitClient));

    manager
        .save_local_workspace(temp.path(), "Preserve identity")
        .await
        .unwrap();

    assert_eq!(
        git(temp.path(), &["config", "--local", "--get", "user.name"]),
        "Ada Author"
    );
    assert_eq!(
        git(temp.path(), &["config", "--local", "--get", "user.email"]),
        "ada@example.test"
    );
}
