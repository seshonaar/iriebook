//! Real, offline Git repositories pin the non-destructive synchronization contract.

use iriebook::managers::repository_manager::{RepositoryManager, SaveResult, SyncResult};
use iriebook::resource_access::{git::GitClient, traits::GitAccess};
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

fn configure(path: &Path) {
    git(path, &["config", "user.name", "Sync Safety Test"]);
    git(path, &["config", "user.email", "sync@example.test"]);
}

struct Repositories {
    _root: TempDir,
    local: std::path::PathBuf,
    other: std::path::PathBuf,
}

impl Repositories {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        git(
            root.path(),
            &["init", "--bare", "--initial-branch=main", "remote"],
        );
        git(root.path(), &["clone", "remote", "other"]);
        let other = root.path().join("other");
        configure(&other);
        fs::write(other.join("manuscript.md"), "Original wording\n").unwrap();
        fs::write(other.join(".gitignore"), "irie/\nyard/\n").unwrap();
        git(&other, &["add", "."]);
        git(&other, &["commit", "-m", "Initial book"]);
        git(&other, &["push", "origin", "main"]);
        git(root.path(), &["clone", "remote", "local"]);
        let local = root.path().join("local");
        configure(&local);
        Self {
            _root: root,
            local,
            other,
        }
    }

    fn remote_change(&self) {
        fs::write(
            self.other.join("manuscript.md"),
            "Remote editorial change\n",
        )
        .unwrap();
        git(&self.other, &["add", "."]);
        git(&self.other, &["commit", "-m", "Remote edit"]);
        git(&self.other, &["push", "origin", "main"]);
    }

    fn remote_bare(&self) -> std::path::PathBuf {
        self._root.path().join("remote")
    }
}

#[tokio::test]
async fn sync_refuses_unsaved_work_without_touching_any_files() {
    for kind in ["tracked", "staged", "untracked"] {
        let repos = Repositories::new();
        repos.remote_change();
        let head = git(&repos.local, &["rev-parse", "HEAD"]);
        let draft = if kind == "untracked" {
            let directory = repos.local.join(".iriebook/translations");
            fs::create_dir_all(&directory).unwrap();
            directory.join("manual-instructions.md")
        } else {
            repos.local.join("manuscript.md")
        };
        fs::write(&draft, "Precious local editorial work\n").unwrap();
        if kind == "staged" {
            git(&repos.local, &["add", "."]);
        }
        let index = fs::read(repos.local.join(".git/index")).unwrap();
        let manager = RepositoryManager::new(Arc::new(GitClient));
        let result = manager.sync_workspace(&repos.local, "").await;

        assert!(result.is_err(), "{kind} work must block sync");
        assert!(result.unwrap_err().to_string().contains("Save"));
        assert_eq!(
            fs::read_to_string(draft).unwrap(),
            "Precious local editorial work\n"
        );
        assert_eq!(git(&repos.local, &["rev-parse", "HEAD"]), head);
        assert_eq!(fs::read(repos.local.join(".git/index")).unwrap(), index);
    }
}

#[test]
fn status_detects_staged_edits_and_hidden_untracked_project_files() {
    let repos = Repositories::new();
    fs::write(repos.local.join("manuscript.md"), "Staged correction\n").unwrap();
    git(&repos.local, &["add", "."]);
    assert!(GitClient.has_uncommitted_changes(&repos.local).unwrap());
    git(&repos.local, &["commit", "-m", "Correction"]);
    fs::create_dir_all(repos.local.join(".iriebook/translation")).unwrap();
    fs::write(repos.local.join(".iriebook/translation/edition.json"), "{}").unwrap();
    assert!(GitClient.has_uncommitted_changes(&repos.local).unwrap());
}

#[tokio::test]
async fn clean_sync_pulls_without_removing_ignored_publication_outputs() {
    let repos = Repositories::new();
    repos.remote_change();
    fs::create_dir(repos.local.join("yard")).unwrap();
    fs::write(repos.local.join("yard/book.epub"), "preview").unwrap();
    let manager = RepositoryManager::new(Arc::new(GitClient));

    assert_eq!(
        manager.sync_workspace(&repos.local, "").await.unwrap(),
        SyncResult::Synced
    );
    assert_eq!(
        fs::read_to_string(repos.local.join("manuscript.md")).unwrap(),
        "Remote editorial change\n"
    );
    assert_eq!(
        fs::read_to_string(repos.local.join("yard/book.epub")).unwrap(),
        "preview"
    );
}

#[tokio::test]
async fn conflicting_commits_cancel_rebase_and_return_copyable_recovery_instructions() {
    let repos = Repositories::new();
    repos.remote_change();
    fs::write(
        repos.local.join("manuscript.md"),
        "Local editorial change\n",
    )
    .unwrap();
    git(&repos.local, &["add", "."]);
    git(&repos.local, &["commit", "-m", "Local edit"]);
    let local_commit = git(&repos.local, &["rev-parse", "HEAD"]);
    let branch = git(&repos.local, &["branch", "--show-current"]);
    // Personal Git settings must not hide conflicts or stash drafts automatically.
    git(&repos.local, &["config", "rebase.autoStash", "true"]);
    git(&repos.local, &["config", "rerere.enabled", "true"]);
    let manager = RepositoryManager::new(Arc::new(GitClient));

    let SyncResult::RebaseConflict(conflict) =
        manager.sync_workspace(&repos.local, "").await.unwrap()
    else {
        panic!("expected a canceled rebase conflict");
    };
    assert_eq!(conflict.repository_path, repos.local.display().to_string());
    assert_eq!(conflict.branch, branch);
    assert_eq!(conflict.remote_ref, format!("origin/{branch}"));
    assert_eq!(conflict.files, vec!["manuscript.md"]);
    assert!(
        conflict
            .instructions
            .contains(&repos.local.display().to_string())
    );
    assert!(conflict.instructions.contains(&format!("origin/{branch}")));
    assert!(conflict.instructions.contains("manuscript.md"));
    assert!(!repos.local.join(".git/rebase-merge").exists());
    assert_eq!(
        fs::read_to_string(repos.local.join("manuscript.md")).unwrap(),
        "Local editorial change\n"
    );
    assert_eq!(git(&repos.local, &["rev-parse", "HEAD"]), local_commit);

    // Resolution happens outside IrieBook using the copyable instructions, then
    // the next sync pushes the linearly rebased local commit.
    let status = std::process::Command::new("git")
        .args(["rebase", &format!("origin/{branch}")])
        .current_dir(&repos.local)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .unwrap();
    assert!(!status.status.success());
    fs::write(
        repos.local.join("manuscript.md"),
        "Resolved local and remote wording\n",
    )
    .unwrap();
    git(&repos.local, &["add", "manuscript.md"]);
    git(&repos.local, &["rebase", "--continue"]);
    assert_eq!(
        manager.sync_workspace(&repos.local, "").await.unwrap(),
        SyncResult::SyncedAndPushed
    );
}

#[test]
fn preparation_never_removes_git_locks_or_in_progress_operations() {
    for state in [
        "index.lock",
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-merge",
        "rebase-apply",
        "sequencer",
    ] {
        let repos = Repositories::new();
        let path = repos.local.join(".git").join(state);
        let directory = matches!(state, "rebase-merge" | "rebase-apply" | "sequencer");
        if directory {
            fs::create_dir(&path).unwrap();
            fs::write(path.join("editor-work"), "keep").unwrap();
        } else {
            fs::write(&path, "keep").unwrap();
        }
        assert!(
            GitClient.prepare_for_rebase(&repos.local).is_err(),
            "{state}"
        );
        let preserved = if directory {
            path.join("editor-work")
        } else {
            path
        };
        assert_eq!(fs::read_to_string(preserved).unwrap(), "keep");
    }
}

#[test]
fn linked_worktree_lock_is_respected() {
    let repos = Repositories::new();
    let worktree = repos._root.path().join("linked");
    git(
        &repos.local,
        &[
            "worktree",
            "add",
            "-b",
            "linked",
            worktree.to_str().unwrap(),
        ],
    );
    let lock = git(&worktree, &["rev-parse", "--git-path", "index.lock"]);
    fs::write(&lock, "other git process").unwrap();
    assert!(GitClient.prepare_for_rebase(&worktree).is_err());
    assert_eq!(fs::read_to_string(lock).unwrap(), "other git process");
}

#[tokio::test]
async fn save_commits_staged_work_and_hidden_project_state_for_another_clone() {
    let repos = Repositories::new();
    fs::write(
        repos.local.join("manuscript.md"),
        "Staged editorial correction\n",
    )
    .unwrap();
    git(&repos.local, &["add", "manuscript.md"]);
    let manager = RepositoryManager::new(Arc::new(GitClient));
    assert_eq!(
        manager
            .save_workspace(&repos.local, "Staged correction", "")
            .await
            .unwrap(),
        SaveResult::SavedAndPushed
    );
    fs::create_dir_all(repos.local.join(".iriebook/translations")).unwrap();
    fs::write(
        repos.local.join(".iriebook/translations/project.json"),
        "{\"format_version\":1}\n",
    )
    .unwrap();
    assert_eq!(
        manager
            .save_workspace(&repos.local, "Portable project state", "")
            .await
            .unwrap(),
        SaveResult::SavedAndPushed
    );
    let clone = repos._root.path().join("continuation");
    git(
        repos._root.path(),
        &["clone", "remote", clone.to_str().unwrap()],
    );
    assert_eq!(
        fs::read_to_string(clone.join("manuscript.md")).unwrap(),
        "Staged editorial correction\n"
    );
    assert_eq!(
        fs::read_to_string(clone.join(".iriebook/translations/project.json")).unwrap(),
        "{\"format_version\":1}\n"
    );
}

#[tokio::test]
async fn save_rebases_committed_local_work_over_remote_changes_before_push() {
    let repos = Repositories::new();
    repos.remote_change();
    let remote_tip = git(&repos.other, &["rev-parse", "HEAD"]);
    fs::write(repos.local.join("local.md"), "Local addition\n").unwrap();
    let manager = RepositoryManager::new(Arc::new(GitClient));
    assert_eq!(
        manager
            .save_workspace(&repos.local, "Add local file", "")
            .await
            .unwrap(),
        SaveResult::SavedAndPushed
    );
    assert_eq!(git(&repos.local, &["rev-parse", "HEAD~1"]), remote_tip);
    assert_eq!(
        git(&repos.local, &["show", "HEAD:local.md"]),
        "Local addition"
    );
    assert_eq!(
        git(&repos.local, &["show", "HEAD:manuscript.md"]),
        "Remote editorial change"
    );
    assert_eq!(
        git(&repos.remote_bare(), &["rev-parse", "main"]),
        git(&repos.local, &["rev-parse", "HEAD"])
    );
}

#[tokio::test]
async fn save_conflict_cancels_rebase_keeps_local_commit_and_reports_recovery() {
    let repos = Repositories::new();
    repos.remote_change();
    let remote_before = git(&repos.other, &["rev-parse", "HEAD"]);
    fs::write(repos.local.join("manuscript.md"), "Local save wording\n").unwrap();
    let manager = RepositoryManager::new(Arc::new(GitClient));
    let SaveResult::RebaseConflict(conflict) = manager
        .save_workspace(&repos.local, "Save local edit", "")
        .await
        .unwrap()
    else {
        panic!("expected a canceled rebase conflict");
    };
    assert_eq!(conflict.branch, "main");
    assert_eq!(conflict.remote_ref, "origin/main");
    assert_eq!(conflict.files, vec!["manuscript.md"]);
    assert!(conflict.instructions.contains("origin/main"));
    assert!(conflict.instructions.contains("manuscript.md"));
    assert!(!repos.local.join(".git/rebase-merge").exists());
    assert_eq!(
        fs::read_to_string(repos.local.join("manuscript.md")).unwrap(),
        "Local save wording\n"
    );
    assert_eq!(
        git(&repos.local, &["log", "-1", "--format=%s"]),
        "Save local edit"
    );
    assert_eq!(git(&repos.other, &["rev-parse", "HEAD"]), remote_before);
    assert_eq!(
        git(&repos.remote_bare(), &["rev-parse", "main"]),
        remote_before
    );
}

#[tokio::test]
async fn initialization_preserves_repository_ignore_rules() {
    let repos = Repositories::new();
    let rules = "# Private machine files\n.env\n*.secret\n";
    fs::write(repos.other.join(".gitignore"), rules).unwrap();
    git(&repos.other, &["add", ".gitignore"]);
    git(&repos.other, &["commit", "-m", "Protect private files"]);
    git(&repos.other, &["push", "origin", "main"]);
    let clone = repos._root.path().join("initialized");
    let remote = repos._root.path().join("remote");
    let manager = RepositoryManager::new(Arc::new(GitClient));
    manager
        .initialize_workspace(&clone, remote.to_str().unwrap(), "")
        .await
        .unwrap();
    let content = fs::read_to_string(clone.join(".gitignore")).unwrap();
    assert!(
        content.starts_with(rules),
        "Existing ignore rules must not be overwritten"
    );
    assert!(content.lines().any(|line| line == "irie/"));
    assert!(content.lines().any(|line| line == "yard/"));
    fs::write(clone.join(".env"), "local credentials").unwrap();
    assert_eq!(git(&clone, &["check-ignore", ".env"]), ".env");
}
