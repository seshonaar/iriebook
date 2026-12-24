//! Real offline Git acceptance for rebase conflict variants and recovery.

#![cfg(unix)]

use iriebook::managers::repository_manager::{RepositoryManager, SyncResult};
use iriebook::resource_access::git::GitClient;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;
use tempfile::TempDir;

fn run_git(path: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .args(args)
        .current_dir(path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap()
}

fn git(path: &Path, args: &[&str]) -> String {
    let output = run_git(path, args);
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
    git(path, &["config", "user.name", "Rebase Conflict Test"]);
    git(
        path,
        &["config", "user.email", "rebase-conflict@example.test"],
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
    fn new(initial_files: &[(&str, &str)]) -> Self {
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
        for (name, content) in initial_files {
            let path = other.join(name);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(path, content).unwrap();
        }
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

    fn remote_edit(&self, edit: impl FnOnce(&Path)) -> String {
        edit(&self.other);
        commit_all(&self.other, "Remote edit");
        git(&self.other, &["push", "--quiet", "origin", "main"]);
        git(&self.other, &["rev-parse", "HEAD"])
    }

    fn remote_tip(&self) -> String {
        git_dir(&self.remote, &["rev-parse", "refs/heads/main"])
    }

    fn clone_remote(&self, name: &str) -> PathBuf {
        let path = self._root.path().join(name);
        git(
            self._root.path(),
            &[
                "clone",
                "--quiet",
                &format!("file://{}", self.remote.display()),
                name,
            ],
        );
        path
    }

    fn assert_recovery_state(&self, file: &str) {
        assert!(
            self.local.join(".git/rebase-merge").exists(),
            "rebase recovery state must remain for {file}"
        );
        let unmerged = git(&self.local, &["ls-files", "--unmerged"]);
        assert!(
            unmerged
                .lines()
                .any(|line| line.ends_with(&format!("\t{file}"))),
            "expected unmerged entry for {file}:\n{unmerged}"
        );
    }

    fn assert_pushed(&self, expected_head: &str) {
        assert_eq!(self.remote_tip(), expected_head);
        git_dir(&self.remote, &["fsck", "--full", "--strict"]);
        git(&self.local, &["fsck", "--full", "--strict"]);
        assert_eq!(git(&self.local, &["status", "--porcelain"]), "");
    }
}

fn manager() -> RepositoryManager {
    RepositoryManager::new(Arc::new(GitClient))
}

#[tokio::test]
async fn rebase_conflict_abort_restores_local_commit_and_retries_cleanly() {
    let repos = Repos::new(&[("manuscript.md", "Original wording\n")]);
    repos.remote_edit(|other| {
        fs::write(other.join("manuscript.md"), "Remote wording\n").unwrap();
    });
    fs::write(repos.local.join("manuscript.md"), "Local wording\n").unwrap();
    commit_all(&repos.local, "Local edit");
    let local_commit = git(&repos.local, &["rev-parse", "HEAD"]);

    let manager = manager();
    let error = manager
        .sync_workspace(&repos.local, "")
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("manuscript.md"), "{error}");
    repos.assert_recovery_state("manuscript.md");
    let conflict = fs::read_to_string(repos.local.join("manuscript.md")).unwrap();
    assert!(conflict.contains("Local wording"), "{conflict}");
    assert!(conflict.contains("Remote wording"), "{conflict}");

    git(&repos.local, &["rebase", "--abort"]);
    assert!(!repos.local.join(".git/rebase-merge").exists());
    assert_eq!(git(&repos.local, &["rev-parse", "HEAD"]), local_commit);
    assert_eq!(git(&repos.local, &["status", "--porcelain"]), "");
    assert_eq!(
        fs::read_to_string(repos.local.join("manuscript.md")).unwrap(),
        "Local wording\n"
    );

    // No stale recovery state blocks a fresh sync attempt; it reaches the same
    // real conflict again instead of refusing with a wedged repository state.
    let retry = manager
        .sync_workspace(&repos.local, "")
        .await
        .unwrap_err()
        .to_string();
    assert!(retry.contains("manuscript.md"), "{retry}");
    repos.assert_recovery_state("manuscript.md");
    git(&repos.local, &["rebase", "--abort"]);
    assert_eq!(git(&repos.local, &["rev-parse", "HEAD"]), local_commit);
}

#[tokio::test]
async fn rebase_conflict_continue_pushes_resolved_content_and_linear_history() {
    let repos = Repos::new(&[("manuscript.md", "Original wording\n")]);
    let remote_tip = repos.remote_edit(|other| {
        fs::write(other.join("manuscript.md"), "Remote wording\n").unwrap();
    });
    fs::write(repos.local.join("manuscript.md"), "Local wording\n").unwrap();
    commit_all(&repos.local, "Local edit");

    let manager = manager();
    let error = manager
        .sync_workspace(&repos.local, "")
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("manuscript.md"), "{error}");
    repos.assert_recovery_state("manuscript.md");

    fs::write(repos.local.join("manuscript.md"), "Resolved wording\n").unwrap();
    git(&repos.local, &["add", "manuscript.md"]);
    git(&repos.local, &["rebase", "--continue"]);

    assert_eq!(git(&repos.local, &["status", "--porcelain"]), "");
    assert_eq!(git(&repos.local, &["rev-parse", "HEAD^"]), remote_tip);
    assert_eq!(
        git(&repos.local, &["log", "-1", "--format=%s", "HEAD"]),
        "Local edit"
    );
    assert_eq!(git(&repos.local, &["rev-list", "--merges", "HEAD"]), "");
    assert_eq!(
        fs::read_to_string(repos.local.join("manuscript.md")).unwrap(),
        "Resolved wording\n"
    );

    assert_eq!(
        manager.sync_workspace(&repos.local, "").await.unwrap(),
        SyncResult::SyncedAndPushed
    );
    let head = git(&repos.local, &["rev-parse", "HEAD"]);
    repos.assert_pushed(&head);

    let clone = repos.clone_remote("clone");
    let content = fs::read_to_string(clone.join("manuscript.md")).unwrap();
    assert_eq!(content, "Resolved wording\n");
    assert!(!content.contains("<<<<<<<"));
    assert_eq!(git(&clone, &["status", "--porcelain"]), "");
    assert_eq!(git(&clone, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&clone, &["rev-parse", "HEAD^"]), remote_tip);
    git(&clone, &["fsck", "--full", "--strict"]);
}

#[tokio::test]
async fn rebase_add_add_conflict_preserves_both_additions_and_resolves() {
    let repos = Repos::new(&[("base.md", "Base file.\n")]);
    let remote_tip = repos.remote_edit(|other| {
        fs::write(other.join("shared.md"), "Remote addition\n").unwrap();
    });
    fs::write(repos.local.join("shared.md"), "Local addition\n").unwrap();
    commit_all(&repos.local, "Local add shared");

    let manager = manager();
    let error = manager
        .sync_workspace(&repos.local, "")
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("shared.md"), "{error}");
    repos.assert_recovery_state("shared.md");
    let conflict = fs::read_to_string(repos.local.join("shared.md")).unwrap();
    assert!(conflict.contains("Remote addition"), "{conflict}");
    assert!(conflict.contains("Local addition"), "{conflict}");
    let unmerged = git(&repos.local, &["ls-files", "--unmerged"]);
    assert!(
        unmerged
            .lines()
            .all(|line| !line.ends_with("\tshared.md") || line.starts_with("100644 ")),
        "{unmerged}"
    );

    fs::write(repos.local.join("shared.md"), "Resolved shared addition\n").unwrap();
    git(&repos.local, &["add", "shared.md"]);
    git(&repos.local, &["rebase", "--continue"]);
    assert_eq!(git(&repos.local, &["rev-parse", "HEAD^"]), remote_tip);
    assert_eq!(
        git(&repos.local, &["log", "-1", "--format=%s", "HEAD"]),
        "Local add shared"
    );

    assert_eq!(
        manager.sync_workspace(&repos.local, "").await.unwrap(),
        SyncResult::SyncedAndPushed
    );
    let head = git(&repos.local, &["rev-parse", "HEAD"]);
    repos.assert_pushed(&head);
    let clone = repos.clone_remote("clone");
    assert_eq!(
        fs::read_to_string(clone.join("shared.md")).unwrap(),
        "Resolved shared addition\n"
    );
    assert!(clone.join("base.md").exists());
    assert_eq!(git(&clone, &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn rebase_modify_delete_conflict_preserves_local_edit_and_resolves() {
    let repos = Repos::new(&[
        ("base.md", "Base file.\n"),
        ("obsolete.md", "Base obsolete text.\n"),
    ]);
    let remote_tip = repos.remote_edit(|other| {
        git(other, &["rm", "--quiet", "obsolete.md"]);
    });
    fs::write(repos.local.join("obsolete.md"), "Local obsolete edit\n").unwrap();
    commit_all(&repos.local, "Local edit obsolete");

    let manager = manager();
    let error = manager
        .sync_workspace(&repos.local, "")
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("obsolete.md"), "{error}");
    repos.assert_recovery_state("obsolete.md");
    assert_eq!(
        fs::read_to_string(repos.local.join("obsolete.md")).unwrap(),
        "Local obsolete edit\n"
    );
    let status = git(&repos.local, &["status", "--porcelain"]);
    assert!(status.contains("obsolete.md"), "{status}");

    // Keeping the local edit resolves the modify/delete conflict without losing
    // the editor's work.
    git(&repos.local, &["add", "obsolete.md"]);
    git(&repos.local, &["rebase", "--continue"]);
    assert_eq!(git(&repos.local, &["rev-parse", "HEAD^"]), remote_tip);
    assert_eq!(
        git(&repos.local, &["log", "-1", "--format=%s", "HEAD"]),
        "Local edit obsolete"
    );

    assert_eq!(
        manager.sync_workspace(&repos.local, "").await.unwrap(),
        SyncResult::SyncedAndPushed
    );
    let head = git(&repos.local, &["rev-parse", "HEAD"]);
    repos.assert_pushed(&head);
    let clone = repos.clone_remote("clone");
    assert_eq!(
        fs::read_to_string(clone.join("obsolete.md")).unwrap(),
        "Local obsolete edit\n"
    );
    assert_eq!(git(&clone, &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn rebase_conflicts_preserve_symlink_and_executable_modes_across_commits() {
    let repos = Repos::new(&[
        ("target.md", "Symlink target.\n"),
        ("entry", "Base entry text.\n"),
    ]);
    let remote_tip = repos.remote_edit(|other| {
        fs::remove_file(other.join("entry")).unwrap();
        symlink("target.md", other.join("entry")).unwrap();
        fs::write(other.join("script.sh"), "Remote script\n").unwrap();
    });

    fs::write(repos.local.join("entry"), "Local entry edit\n").unwrap();
    commit_all(&repos.local, "Local edit entry");
    let script = repos.local.join("script.sh");
    fs::write(&script, "Local script\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    commit_all(&repos.local, "Local executable script");

    let manager = manager();
    let error = manager
        .sync_workspace(&repos.local, "")
        .await
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("entry") || error.contains("distinct types"),
        "{error}"
    );
    assert!(repos.local.join(".git/rebase-merge").exists());

    let entry = repos.local.join("entry");
    let metadata = fs::symlink_metadata(&entry).unwrap();
    assert!(
        metadata.file_type().is_symlink(),
        "remote symlink type must remain visible during the conflict"
    );
    assert_eq!(fs::read_link(&entry).unwrap(), PathBuf::from("target.md"));
    let backup = fs::read_dir(&repos.local)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("entry~"))
        })
        .expect("local modified entry must be preserved beside the remote symlink");
    assert_eq!(fs::read_to_string(&backup).unwrap(), "Local entry edit\n");
    let unmerged = git(&repos.local, &["ls-files", "--unmerged"]);
    assert!(
        unmerged
            .lines()
            .any(|line| line.starts_with("120000 ") && line.ends_with("\tentry")),
        "symlink stage must remain 120000:\n{unmerged}"
    );
    assert!(
        unmerged
            .lines()
            .any(|line| line.starts_with("100644 ") && line.contains("entry~")),
        "local regular edit must be preserved as 100644:\n{unmerged}"
    );

    // Resolve to a regular local file, then continue; the second conflicting
    // commit must stop again for the executable add/add conflict.
    git(&repos.local, &["rm", "--quiet", "-f", "entry"]);
    fs::write(&entry, "Resolved local entry\n").unwrap();
    git(&repos.local, &["add", "entry"]);
    let backup_name = backup.file_name().unwrap().to_str().unwrap().to_string();
    git(&repos.local, &["rm", "--quiet", "-f", "--", &backup_name]);
    let second = run_git(&repos.local, &["rebase", "--continue"]);
    assert!(
        !second.status.success(),
        "second local commit must stop on its add/add conflict"
    );
    assert!(repos.local.join(".git/rebase-merge").exists());
    let unmerged = git(&repos.local, &["ls-files", "--unmerged"]);
    assert!(
        unmerged
            .lines()
            .any(|line| line.starts_with("100644 ") && line.ends_with("\tscript.sh")),
        "remote regular script stage must remain 100644:\n{unmerged}"
    );
    assert!(
        unmerged
            .lines()
            .any(|line| line.starts_with("100755 ") && line.ends_with("\tscript.sh")),
        "local executable script stage must remain 100755:\n{unmerged}"
    );
    let conflict_script = fs::read_to_string(&script).unwrap();
    assert!(
        conflict_script.contains("Remote script"),
        "{conflict_script}"
    );
    assert!(
        conflict_script.contains("Local script"),
        "{conflict_script}"
    );

    fs::write(&script, "Resolved local script\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    git(&repos.local, &["add", "script.sh"]);
    git(&repos.local, &["rebase", "--continue"]);

    assert_eq!(git(&repos.local, &["status", "--porcelain"]), "");
    assert_eq!(git(&repos.local, &["rev-list", "--merges", "HEAD"]), "");
    assert_eq!(git(&repos.local, &["rev-parse", "HEAD^^"]), remote_tip);
    assert_eq!(
        git(&repos.local, &["log", "-1", "--format=%s", "HEAD^"]),
        "Local edit entry"
    );
    assert_eq!(
        git(&repos.local, &["log", "-1", "--format=%s", "HEAD"]),
        "Local executable script"
    );
    let tree = git(&repos.local, &["ls-tree", "-r", "HEAD"]);
    assert!(
        tree.lines()
            .any(|line| line.starts_with("100644 blob ") && line.ends_with("\tentry")),
        "resolved entry must be a regular 100644 file:\n{tree}"
    );
    assert!(
        tree.lines()
            .any(|line| line.starts_with("100755 blob ") && line.ends_with("\tscript.sh")),
        "resolved script must keep executable 100755 mode:\n{tree}"
    );
    assert_eq!(
        git(&repos.local, &["cat-file", "-p", "HEAD:entry"]),
        "Resolved local entry"
    );
    assert_eq!(
        git(&repos.local, &["cat-file", "-p", "HEAD:script.sh"]),
        "Resolved local script"
    );

    assert_eq!(
        manager.sync_workspace(&repos.local, "").await.unwrap(),
        SyncResult::SyncedAndPushed
    );
    let head = git(&repos.local, &["rev-parse", "HEAD"]);
    repos.assert_pushed(&head);

    let clone = repos.clone_remote("clone");
    assert_eq!(
        fs::read_to_string(clone.join("entry")).unwrap(),
        "Resolved local entry\n"
    );
    assert!(
        !fs::symlink_metadata(clone.join("entry"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let clone_script = clone.join("script.sh");
    assert_eq!(
        fs::read_to_string(&clone_script).unwrap(),
        "Resolved local script\n"
    );
    assert_ne!(
        fs::metadata(&clone_script).unwrap().permissions().mode() & 0o111,
        0,
        "cloned resolved executable must keep execute bits"
    );
    assert_eq!(git(&clone, &["status", "--porcelain"]), "");
    git(&clone, &["fsck", "--full", "--strict"]);
}
