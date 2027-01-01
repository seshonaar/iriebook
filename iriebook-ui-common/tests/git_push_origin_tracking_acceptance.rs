//! Real offline Git acceptance for token-authenticated Save through the shared
//! remote credential provider pushing via `origin` and reporting clean status.

#![cfg(unix)]

use iriebook::managers::repository_manager::{GitSyncStatus, RepositoryManager};
use iriebook::resource_access::{
    GitClient, remote_credentials::RemoteCredentialProvider, traits::GitAccess,
};
use iriebook_ui_common::git_operations::{
    GitOperationOutcome, save_repository_outcome_with_provider,
};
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

struct StaticCredentials;

impl RemoteCredentialProvider for StaticCredentials {
    fn credential_for(&self, remote_url: &str) -> Option<String> {
        (remote_url == ORIGIN_URL).then(|| TOKEN.to_string())
    }
}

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
        git(&local, &["config", "user.name", "Provider Push Test"]);
        git(
            &local,
            &["config", "user.email", "provider-push@example.test"],
        );
        git(&local, &["config", "commit.gpgsign", "false"]);
        git(&local, &["remote", "add", "origin", ORIGIN_URL]);
        fs::write(local.join("manuscript.md"), "Initial wording\n").unwrap();
        git(&local, &["add", "-A"]);
        git(
            &local,
            &["commit", "--quiet", "-m", "Initial synthetic library"],
        );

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
}

#[tokio::test]
async fn save_through_provider_uses_token_origin_push_and_reports_success_and_clean_status() {
    let _env = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let (repos, _rewrite) = Repos::new();
    let manager = RepositoryManager::new(Arc::new(GitClient));
    fs::write(
        repos.local.join("manuscript.md"),
        "Provider-saved wording\n",
    )
    .unwrap();

    let outcome = save_repository_outcome_with_provider(
        &repos.local,
        "Save via provider",
        &manager,
        &StaticCredentials,
    )
    .await
    .unwrap();
    assert_eq!(
        outcome,
        GitOperationOutcome::Completed("Committed and pushed successfully".to_string())
    );

    let head = git(&repos.local, &["rev-parse", "HEAD"]);
    assert_eq!(
        git_dir(&repos.remote, &["rev-parse", "refs/heads/main"]),
        head
    );
    assert_eq!(
        git(&repos.local, &["rev-parse", "refs/remotes/origin/main"]),
        head,
        "origin/main must be refreshed by the provider-triggered push"
    );
    let status = GitClient.get_status(&repos.local).unwrap();
    assert_eq!(
        (status.ahead_by, status.behind_by, status.has_uncommitted),
        (0, 0, false)
    );
    assert_eq!(
        manager.get_sync_status(&repos.local).unwrap(),
        GitSyncStatus::Clean
    );

    assert_eq!(
        git(&repos.local, &["config", "--get", "remote.origin.url"]),
        ORIGIN_URL
    );
    let config = fs::read_to_string(repos.local.join(".git/config")).unwrap();
    assert!(
        !config.contains(TOKEN),
        "token must not be stored in Git config:\n{config}"
    );
    assert!(
        !config.contains("extraheader"),
        "one-command auth header must not be persisted:\n{config}"
    );
    assert_eq!(
        git_dir(
            &repos.remote,
            &["cat-file", "-p", "refs/heads/main:manuscript.md"]
        ),
        "Provider-saved wording"
    );
}
