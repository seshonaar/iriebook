//! Real offline Git acceptance for the shared Save/Get latest operation
//! outcomes preserving canceled rebase conflict facts and instructions.

#![cfg(unix)]

use iriebook::managers::repository_manager::RepositoryManager;
use iriebook::resource_access::{GitClient, remote_credentials::RemoteCredentialProvider};
use iriebook_ui_common::git_operations::{
    GitOperationOutcome, save_repository_outcome_with_provider, save_repository_with_provider,
    sync_repository_outcome_with_provider, sync_repository_with_provider,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tempfile::TempDir;

struct StaticCredentials;

impl RemoteCredentialProvider for StaticCredentials {
    fn credential_for(&self, _remote_url: &str) -> Option<String> {
        Some(String::new())
    }
}

fn git(path: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?} in {} failed:\nstdout: {}\nstderr: {}",
        path.display(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

fn configure(path: &Path) {
    git(path, &["config", "user.name", "Rebase Outcome Test"]);
    git(
        path,
        &["config", "user.email", "rebase-outcome@example.test"],
    );
    git(path, &["config", "commit.gpgsign", "false"]);
}

fn commit_all(path: &Path, message: &str) {
    git(path, &["add", "-A"]);
    git(path, &["commit", "--quiet", "-m", message]);
}

struct Repos {
    _root: TempDir,
    remote: PathBuf,
    other: PathBuf,
    local: PathBuf,
}

impl Repos {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let remote = root.path().join("remote.git");
        git(
            root.path(),
            &[
                "init",
                "--bare",
                "--quiet",
                "--initial-branch=main",
                remote.to_str().unwrap(),
            ],
        );
        git(
            root.path(),
            &[
                "clone",
                "--quiet",
                &format!("file://{}", remote.display()),
                "other",
            ],
        );
        let other = root.path().join("other");
        configure(&other);
        fs::write(other.join("manuscript.md"), "Original wording\n").unwrap();
        commit_all(&other, "Initial synthetic library");
        git(&other, &["push", "--quiet", "origin", "main"]);

        git(
            root.path(),
            &[
                "clone",
                "--quiet",
                &format!("file://{}", remote.display()),
                "local",
            ],
        );
        let local = root.path().join("local");
        configure(&local);
        Self {
            _root: root,
            remote,
            other,
            local,
        }
    }

    fn remote_edit(&self) -> String {
        fs::write(self.other.join("manuscript.md"), "Remote wording\n").unwrap();
        commit_all(&self.other, "Remote edit");
        git(&self.other, &["push", "--quiet", "origin", "main"]);
        git(&self.other, &["rev-parse", "HEAD"])
    }

    fn remote_tip(&self) -> String {
        git(
            self.remote.parent().unwrap(),
            &[
                "--git-dir",
                self.remote.to_str().unwrap(),
                "rev-parse",
                "refs/heads/main",
            ],
        )
    }

    fn assert_rebase_canceled_and_local_kept(&self, expected_content: &str, expected_head: &str) {
        assert!(!self.local.join(".git/rebase-merge").exists());
        assert!(!self.local.join(".git/rebase-apply").exists());
        assert_eq!(git(&self.local, &["ls-files", "--unmerged"]), "");
        assert_eq!(git(&self.local, &["status", "--porcelain"]), "");
        assert_eq!(git(&self.local, &["rev-parse", "HEAD"]), expected_head);
        assert_eq!(
            fs::read_to_string(self.local.join("manuscript.md")).unwrap(),
            expected_content
        );
        let content = fs::read_to_string(self.local.join("manuscript.md")).unwrap();
        assert!(!content.contains("<<<<<<<"));
        assert!(!content.contains(">>>>>>>"));
    }
}

fn manager() -> RepositoryManager {
    RepositoryManager::new(Arc::new(GitClient))
}

fn assert_conflict_facts(repos: &Repos, conflict: &iriebook::utilities::types::GitRebaseConflict) {
    assert_eq!(conflict.repository_path, repos.local.display().to_string());
    assert_eq!(conflict.branch, "main");
    assert_eq!(conflict.remote_ref, "origin/main");
    assert_eq!(conflict.files, vec!["manuscript.md".to_string()]);
    let quoted = format!("'{}'", repos.local.display());
    assert!(
        conflict
            .instructions
            .contains(&format!("git -C {quoted} fetch origin"))
    );
    assert!(
        conflict
            .instructions
            .contains(&format!("git -C {quoted} rebase 'origin/main'"))
    );
    assert!(
        conflict
            .instructions
            .contains(&format!("git -C {quoted} rebase --continue"))
    );
    assert!(conflict.instructions.contains("- manuscript.md"));
}

#[tokio::test]
async fn save_outcome_preserves_canceled_conflict_and_legacy_wrapper_carries_instructions() {
    let repos = Repos::new();
    let remote_tip = repos.remote_edit();
    fs::write(repos.local.join("manuscript.md"), "Local save wording\n").unwrap();
    let manager = manager();

    let outcome = save_repository_outcome_with_provider(
        &repos.local,
        "Save local edit",
        &manager,
        &StaticCredentials,
    )
    .await
    .unwrap();
    let GitOperationOutcome::RebaseConflict(conflict) = outcome else {
        panic!("Save conflict must preserve structured RebaseConflict outcome");
    };
    assert_conflict_facts(&repos, &conflict);
    let local_head = git(&repos.local, &["rev-parse", "HEAD"]);
    assert_eq!(
        git(&repos.local, &["log", "-1", "--format=%s", "HEAD"]),
        "Save local edit"
    );
    assert_ne!(local_head, remote_tip);
    repos.assert_rebase_canceled_and_local_kept("Local save wording\n", &local_head);
    assert_eq!(repos.remote_tip(), remote_tip);

    let legacy_error = save_repository_with_provider(
        &repos.local,
        "Retry local edit",
        &manager,
        &StaticCredentials,
    )
    .await
    .unwrap_err();
    assert_eq!(legacy_error, conflict.instructions);
    repos.assert_rebase_canceled_and_local_kept("Local save wording\n", &local_head);
    assert_eq!(repos.remote_tip(), remote_tip);
}

#[tokio::test]
async fn sync_outcome_preserves_canceled_conflict_and_legacy_wrapper_carries_instructions() {
    let repos = Repos::new();
    let remote_tip = repos.remote_edit();
    fs::write(repos.local.join("manuscript.md"), "Local wording\n").unwrap();
    commit_all(&repos.local, "Local edit");
    let local_head = git(&repos.local, &["rev-parse", "HEAD"]);
    let manager = manager();

    let outcome = sync_repository_outcome_with_provider(&repos.local, &manager, &StaticCredentials)
        .await
        .unwrap();
    let GitOperationOutcome::RebaseConflict(conflict) = outcome else {
        panic!("Get latest conflict must preserve structured RebaseConflict outcome");
    };
    assert_conflict_facts(&repos, &conflict);
    repos.assert_rebase_canceled_and_local_kept("Local wording\n", &local_head);
    assert_eq!(repos.remote_tip(), remote_tip);

    let legacy_error = sync_repository_with_provider(&repos.local, &manager, &StaticCredentials)
        .await
        .unwrap_err();
    assert_eq!(legacy_error, conflict.instructions);
    repos.assert_rebase_canceled_and_local_kept("Local wording\n", &local_head);
    assert_eq!(repos.remote_tip(), remote_tip);
}
