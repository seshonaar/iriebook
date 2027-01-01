//! Real offline Git acceptance for token-authenticated pushes through `origin`
//! updating remote-tracking status without persisting credentials.

#![cfg(unix)]

use iriebook::managers::repository_manager::{
    GitSyncStatus, RepositoryManager, SaveResult, SyncResult,
};
use iriebook::resource_access::git::GitClient;
use iriebook::resource_access::traits::GitAccess;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

const ORIGIN_URL: &str = "https://github.com/example/repo.git";
const TOKEN: &str = "ghp_secret";
const TOKENIZED_URL: &str = "https://ghp_secret@github.com/example/repo.git";

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

struct GitRewriteGuard {
    previous_path: OsString,
}

impl Drop for GitRewriteGuard {
    fn drop(&mut self) {
        // All tests in this binary serialize PATH use through ENV_LOCK.
        unsafe {
            std::env::set_var("PATH", &self.previous_path);
        }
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

fn git_dir(git_dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg(format!("--git-dir={}", git_dir.display()))
        .args(args)
        .current_dir(git_dir.parent().unwrap())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git --git-dir={} {args:?} failed: {}",
        git_dir.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

fn configure(path: &Path) {
    git(path, &["config", "user.name", "Push Origin Test"]);
    git(path, &["config", "user.email", "push-origin@example.test"]);
    git(path, &["config", "commit.gpgsign", "false"]);
}

fn commit_all(path: &Path, message: &str) {
    git(path, &["add", "-A"]);
    git(path, &["commit", "--quiet", "-m", message]);
}

fn manager() -> RepositoryManager {
    RepositoryManager::new(Arc::new(GitClient))
}

/// Route HTTPS Git transport in child Git processes to local bare repositories
/// without adding transport rewrites to the repository config. The application
/// process's `gix` view of `origin` remains the real HTTPS URL, while child Git
/// sees both the configured origin URL and the legacy tokenized URL form.
fn install_git_rewrite(root: &Path, remote: &Path, token_remote: &Path) -> GitRewriteGuard {
    let previous_path = std::env::var_os("PATH").unwrap_or_default();
    let real_git = String::from_utf8(
        Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_string();
    assert!(!real_git.is_empty(), "git must be available on PATH");

    let bin = root.join("test-bin");
    fs::create_dir_all(&bin).unwrap();
    let wrapper = bin.join("git");
    let script = format!(
        "#!/bin/sh\n\
         export GIT_CONFIG_COUNT=2\n\
         export GIT_CONFIG_KEY_0={}\n\
         export GIT_CONFIG_VALUE_0={}\n\
         export GIT_CONFIG_KEY_1={}\n\
         export GIT_CONFIG_VALUE_1={}\n\
         export GIT_CONFIG_GLOBAL=/dev/null\n\
         export GIT_CONFIG_NOSYSTEM=1\n\
         exec {} \"$@\"\n",
        shell_quote(&format!("url.file://{}.insteadOf", remote.display())),
        shell_quote(ORIGIN_URL),
        shell_quote(&format!("url.file://{}.insteadOf", token_remote.display())),
        shell_quote(TOKENIZED_URL),
        shell_quote(&real_git),
    );
    fs::write(&wrapper, script).unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();

    let mut path = OsString::from(bin.as_os_str());
    if !previous_path.is_empty() {
        path.push(":");
        path.push(&previous_path);
    }
    // All tests in this binary serialize PATH use through ENV_LOCK.
    unsafe {
        std::env::set_var("PATH", path);
    }
    GitRewriteGuard { previous_path }
}

struct Repos {
    _root: tempfile::TempDir,
    remote: PathBuf,
    local: PathBuf,
}

impl Repos {
    fn new() -> (Self, GitRewriteGuard) {
        let root = tempfile::TempDir::new().unwrap();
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
        let token_remote = root.path().join("remote-token.git");
        std::os::unix::fs::symlink("remote.git", &token_remote).unwrap();

        let local = root.path().join("library");
        git(
            root.path(),
            &[
                "init",
                "--quiet",
                "--initial-branch=main",
                local.to_str().unwrap(),
            ],
        );
        configure(&local);
        git(&local, &["remote", "add", "origin", ORIGIN_URL]);
        fs::write(local.join("manuscript.md"), "Initial wording\n").unwrap();
        commit_all(&local, "Initial synthetic library");

        let guard = install_git_rewrite(root.path(), &remote, &token_remote);
        git(
            &local,
            &["push", "--quiet", "--set-upstream", "origin", "main"],
        );
        (
            Self {
                _root: root,
                remote,
                local,
            },
            guard,
        )
    }

    fn remote_tip(&self) -> String {
        git_dir(&self.remote, &["rev-parse", "refs/heads/main"])
    }

    fn assert_tracking_matches_clean(&self, manager: &RepositoryManager, head: &str) {
        assert_eq!(self.remote_tip(), head);
        assert_eq!(
            git(&self.local, &["rev-parse", "refs/remotes/origin/main"]),
            head,
            "origin/main must track the pushed commit"
        );
        assert_eq!(git(&self.local, &["status", "--porcelain"]), "");
        let status = GitClient.get_status(&self.local).unwrap();
        assert_eq!(
            (status.ahead_by, status.behind_by, status.has_uncommitted),
            (0, 0, false),
            "status must be clean immediately after push"
        );
        assert_eq!(
            manager.get_sync_status(&self.local).unwrap(),
            GitSyncStatus::Clean
        );
    }

    fn assert_config_has_no_token(&self) {
        assert_eq!(
            git(&self.local, &["config", "--get", "remote.origin.url"]),
            ORIGIN_URL
        );
        let config = fs::read_to_string(self.local.join(".git/config")).unwrap();
        assert!(
            !config.contains(TOKEN),
            "token must not be stored in Git config:\n{config}"
        );
        assert!(
            !config.contains("extraheader"),
            "one-command auth header must not be persisted:\n{config}"
        );
    }
}

#[test]
fn token_push_through_origin_updates_remote_tracking_and_keeps_token_out_of_config() {
    let _env = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let (repos, _rewrite) = Repos::new();
    fs::write(repos.local.join("local.md"), "Local addition\n").unwrap();
    commit_all(&repos.local, "Local addition");
    let head = git(&repos.local, &["rev-parse", "HEAD"]);

    let before = GitClient.get_status(&repos.local).unwrap();
    assert_eq!((before.ahead_by, before.behind_by), (1, 0));

    GitClient.push(&repos.local, TOKEN).unwrap();

    let manager = manager();
    repos.assert_tracking_matches_clean(&manager, &head);
    repos.assert_config_has_no_token();
    assert_eq!(
        git_dir(
            &repos.remote,
            &["cat-file", "-p", "refs/heads/main:local.md"]
        ),
        "Local addition"
    );
}

#[tokio::test]
async fn save_workspace_with_token_pushes_through_origin_and_clean_status() {
    let _env = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let (repos, _rewrite) = Repos::new();
    let manager = manager();
    fs::write(repos.local.join("manuscript.md"), "Saved wording\n").unwrap();

    let result = manager
        .save_workspace(&repos.local, "Save origin tracking", TOKEN)
        .await
        .unwrap();
    assert_eq!(result, SaveResult::SavedAndPushed);

    let head = git(&repos.local, &["rev-parse", "HEAD"]);
    assert_eq!(
        git(&repos.local, &["log", "-1", "--format=%s", "HEAD"]),
        "Save origin tracking"
    );
    assert_eq!(
        git(&repos.local, &["rev-list", "--count", "origin/main..HEAD"]),
        "0"
    );
    repos.assert_tracking_matches_clean(&manager, &head);
    repos.assert_config_has_no_token();
    assert_eq!(
        git_dir(
            &repos.remote,
            &["cat-file", "-p", "refs/heads/main:manuscript.md"]
        ),
        "Saved wording"
    );
}

#[tokio::test]
async fn sync_pending_push_with_token_uses_origin_and_clears_ahead_status() {
    let _env = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let (repos, _rewrite) = Repos::new();
    let manager = manager();
    fs::write(repos.local.join("local.md"), "Pending local work\n").unwrap();
    assert_eq!(
        manager
            .save_local_workspace(&repos.local, "Local pending revision")
            .await
            .unwrap(),
        SaveResult::SavedLocally
    );
    let head = git(&repos.local, &["rev-parse", "HEAD"]);
    assert_eq!(
        manager.get_sync_status(&repos.local).unwrap(),
        GitSyncStatus::NeedsPush
    );

    assert_eq!(
        manager.sync_workspace(&repos.local, TOKEN).await.unwrap(),
        SyncResult::SyncedAndPushed
    );
    repos.assert_tracking_matches_clean(&manager, &head);
    repos.assert_config_has_no_token();
    assert_eq!(
        git_dir(
            &repos.remote,
            &["cat-file", "-p", "refs/heads/main:local.md"]
        ),
        "Pending local work"
    );
}
