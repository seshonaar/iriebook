//! Real offline Git acceptance for canceled rebase conflicts, recovery
//! instructions, external resolution, and Save/Get latest rebase-before-push.

#![cfg(unix)]

use iriebook::managers::repository_manager::{RepositoryManager, SaveResult, SyncResult};
use iriebook::resource_access::git::GitClient;
use iriebook::utilities::types::GitRebaseConflict;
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

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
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

    fn quoted_local(&self) -> String {
        shell_quote(&self.local.display().to_string())
    }

    fn fetch_line(&self) -> String {
        format!("git -C {} fetch origin", self.quoted_local())
    }

    fn rebase_line(&self) -> String {
        format!("git -C {} rebase 'origin/main'", self.quoted_local())
    }

    fn add_line(&self, file: &str) -> String {
        format!("git -C {} add {file}", self.quoted_local())
    }

    fn continue_line(&self) -> String {
        format!("git -C {} rebase --continue", self.quoted_local())
    }

    fn run_recovery_command(&self, command: &str) -> Output {
        Command::new("sh")
            .arg("-c")
            .arg(command)
            .current_dir(&self.local)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_EDITOR", "true")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap()
    }

    fn assert_rebase_canceled(&self) {
        assert!(
            !self.local.join(".git/rebase-merge").exists(),
            "rebase-merge must be canceled"
        );
        assert!(
            !self.local.join(".git/rebase-apply").exists(),
            "rebase-apply must be canceled"
        );
        assert_eq!(
            git(&self.local, &["ls-files", "--unmerged"]),
            "",
            "no unmerged index entries may remain"
        );
        assert_eq!(
            git(&self.local, &["status", "--porcelain"]),
            "",
            "canceled rebase must leave a clean working tree"
        );
    }

    fn assert_no_conflict_markers(&self, file: &str) {
        let content = fs::read_to_string(self.local.join(file)).unwrap();
        for marker in ["<<<<<<<", "=======", ">>>>>>>"] {
            assert!(
                !content.contains(marker),
                "canceled rebase must not leave {marker} markers in {file}:\n{content}"
            );
        }
    }

    fn assert_instruction_line(&self, conflict: &GitRebaseConflict, expected: &str) {
        assert!(
            conflict.instructions.lines().any(|line| line == expected),
            "recovery instructions must contain {expected:?}:\n{}",
            conflict.instructions
        );
    }

    fn assert_conflict_facts(
        &self,
        conflict: &GitRebaseConflict,
        files: &[&str],
        local_head: &str,
    ) {
        self.assert_conflict_facts_allowing_backup(conflict, files, None, local_head);
    }

    fn assert_conflict_facts_allowing_backup(
        &self,
        conflict: &GitRebaseConflict,
        files: &[&str],
        backup_prefix: Option<&str>,
        local_head: &str,
    ) {
        assert_eq!(conflict.repository_path, self.local.display().to_string());
        assert_eq!(conflict.branch, "main");
        assert_eq!(conflict.remote_ref, "origin/main");
        let expected_files = files
            .iter()
            .map(|file| file.to_string())
            .collect::<Vec<_>>();
        for file in &expected_files {
            assert!(
                conflict.files.contains(file),
                "missing conflicted file {file} in {:?}",
                conflict.files
            );
        }
        let generated_backups = conflict
            .files
            .iter()
            .filter(|file| !expected_files.contains(file))
            .collect::<Vec<_>>();
        match backup_prefix {
            Some(prefix) => {
                assert!(!generated_backups.is_empty());
                for file in generated_backups {
                    assert!(
                        file.starts_with(prefix),
                        "unexpected conflicted path {file:?} in {:?}",
                        conflict.files
                    );
                }
            }
            None => assert_eq!(conflict.files, expected_files),
        }
        assert!(
            conflict
                .instructions
                .contains(&format!("Repository: {}", self.local.display()))
        );
        assert!(conflict.instructions.contains("Branch: main"));
        assert!(conflict.instructions.contains("Remote branch: origin/main"));
        assert!(
            conflict
                .instructions
                .contains("retry Save to GitHub or Get latest")
        );
        self.assert_instruction_line(conflict, &self.fetch_line());
        self.assert_instruction_line(conflict, &self.rebase_line());
        self.assert_instruction_line(conflict, &self.continue_line());
        for file in &conflict.files {
            self.assert_instruction_line(conflict, &format!("- {file}"));
        }
        self.assert_rebase_canceled();
        assert_eq!(git(&self.local, &["rev-parse", "HEAD"]), local_head);
    }

    fn start_external_rebase_from_instructions(&self, conflict: &GitRebaseConflict) {
        self.assert_instruction_line(conflict, &self.fetch_line());
        self.assert_instruction_line(conflict, &self.rebase_line());
        let fetch = self.run_recovery_command(&self.fetch_line());
        assert!(
            fetch.status.success(),
            "copied fetch command failed: {}",
            String::from_utf8_lossy(&fetch.stderr)
        );
        let rebase = self.run_recovery_command(&self.rebase_line());
        assert!(
            !rebase.status.success(),
            "copied rebase command should stop on the real conflict"
        );
        assert!(self.local.join(".git/rebase-merge").exists());
        assert!(
            !git(&self.local, &["ls-files", "--unmerged"]).is_empty(),
            "external rebase conflict must expose unmerged files"
        );
    }

    fn stage_and_continue_from_instructions(&self, conflict: &GitRebaseConflict, file: &str) {
        let add_template = format!("git -C {} add <resolved-file>", self.quoted_local());
        self.assert_instruction_line(conflict, &add_template);
        let add = self.run_recovery_command(&self.add_line(file));
        assert!(
            add.status.success(),
            "copied add command failed: {}",
            String::from_utf8_lossy(&add.stderr)
        );
        let cont = self.run_recovery_command(&self.continue_line());
        assert!(
            cont.status.success(),
            "copied continue command failed: {}",
            String::from_utf8_lossy(&cont.stderr)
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
    let remote_tip = repos.remote_edit(|other| {
        fs::write(other.join("manuscript.md"), "Remote wording\n").unwrap();
    });
    fs::write(repos.local.join("manuscript.md"), "Local wording\n").unwrap();
    commit_all(&repos.local, "Local edit");
    let local_commit = git(&repos.local, &["rev-parse", "HEAD"]);

    let manager = manager();
    let SyncResult::RebaseConflict(conflict) =
        manager.sync_workspace(&repos.local, "").await.unwrap()
    else {
        panic!("Get latest conflict must return SyncResult::RebaseConflict");
    };
    repos.assert_conflict_facts(&conflict, &["manuscript.md"], &local_commit);
    repos.assert_no_conflict_markers("manuscript.md");
    assert_eq!(
        fs::read_to_string(repos.local.join("manuscript.md")).unwrap(),
        "Local wording\n"
    );
    assert_eq!(repos.remote_tip(), remote_tip);

    // No stale recovery state blocks a fresh sync attempt; it reaches the same
    // real conflict again and still keeps the local commit and remote untouched.
    let SyncResult::RebaseConflict(retry) = manager.sync_workspace(&repos.local, "").await.unwrap()
    else {
        panic!("retry must report the same canceled rebase conflict");
    };
    assert_eq!(retry, conflict);
    repos.assert_conflict_facts(&retry, &["manuscript.md"], &local_commit);
    assert_eq!(
        fs::read_to_string(repos.local.join("manuscript.md")).unwrap(),
        "Local wording\n"
    );
    assert_eq!(repos.remote_tip(), remote_tip);
}

#[tokio::test]
async fn rebase_conflict_recovery_commands_resolve_and_push_linear_history() {
    let repos = Repos::new(&[("manuscript.md", "Original wording\n")]);
    let remote_tip = repos.remote_edit(|other| {
        fs::write(other.join("manuscript.md"), "Remote wording\n").unwrap();
    });
    fs::write(repos.local.join("manuscript.md"), "Local wording\n").unwrap();
    commit_all(&repos.local, "Local edit");
    let local_commit = git(&repos.local, &["rev-parse", "HEAD"]);

    let manager = manager();
    let SyncResult::RebaseConflict(conflict) =
        manager.sync_workspace(&repos.local, "").await.unwrap()
    else {
        panic!("Get latest conflict must return SyncResult::RebaseConflict");
    };
    repos.assert_conflict_facts(&conflict, &["manuscript.md"], &local_commit);

    repos.start_external_rebase_from_instructions(&conflict);
    let during_conflict = fs::read_to_string(repos.local.join("manuscript.md")).unwrap();
    assert!(
        during_conflict.contains("Local wording"),
        "{during_conflict}"
    );
    assert!(
        during_conflict.contains("Remote wording"),
        "{during_conflict}"
    );

    fs::write(repos.local.join("manuscript.md"), "Resolved wording\n").unwrap();
    repos.stage_and_continue_from_instructions(&conflict, "manuscript.md");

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
    let local_commit = git(&repos.local, &["rev-parse", "HEAD"]);

    let manager = manager();
    let SyncResult::RebaseConflict(conflict) =
        manager.sync_workspace(&repos.local, "").await.unwrap()
    else {
        panic!("Expected canceled add/add rebase conflict");
    };
    repos.assert_conflict_facts(&conflict, &["shared.md"], &local_commit);
    repos.assert_no_conflict_markers("shared.md");
    assert_eq!(
        fs::read_to_string(repos.local.join("shared.md")).unwrap(),
        "Local addition\n"
    );

    repos.start_external_rebase_from_instructions(&conflict);
    let during_conflict = fs::read_to_string(repos.local.join("shared.md")).unwrap();
    assert!(
        during_conflict.contains("Remote addition"),
        "{during_conflict}"
    );
    assert!(
        during_conflict.contains("Local addition"),
        "{during_conflict}"
    );
    let unmerged = git(&repos.local, &["ls-files", "--unmerged"]);
    assert!(
        unmerged
            .lines()
            .all(|line| !line.ends_with("\tshared.md") || line.starts_with("100644 ")),
        "{unmerged}"
    );

    fs::write(repos.local.join("shared.md"), "Resolved shared addition\n").unwrap();
    repos.stage_and_continue_from_instructions(&conflict, "shared.md");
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
    let local_commit = git(&repos.local, &["rev-parse", "HEAD"]);

    let manager = manager();
    let SyncResult::RebaseConflict(conflict) =
        manager.sync_workspace(&repos.local, "").await.unwrap()
    else {
        panic!("Expected canceled modify/delete rebase conflict");
    };
    repos.assert_conflict_facts(&conflict, &["obsolete.md"], &local_commit);
    assert_eq!(
        fs::read_to_string(repos.local.join("obsolete.md")).unwrap(),
        "Local obsolete edit\n"
    );

    repos.start_external_rebase_from_instructions(&conflict);
    assert_eq!(
        fs::read_to_string(repos.local.join("obsolete.md")).unwrap(),
        "Local obsolete edit\n"
    );
    let status = git(&repos.local, &["status", "--porcelain"]);
    assert!(status.contains("obsolete.md"), "{status}");

    // Keeping the local edit resolves the modify/delete conflict without losing
    // the editor's work.
    repos.stage_and_continue_from_instructions(&conflict, "obsolete.md");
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
    let local_commit = git(&repos.local, &["rev-parse", "HEAD"]);

    let manager = manager();
    let SyncResult::RebaseConflict(conflict) =
        manager.sync_workspace(&repos.local, "").await.unwrap()
    else {
        panic!("Expected canceled symlink/executable rebase conflict");
    };
    repos.assert_conflict_facts_allowing_backup(
        &conflict,
        &["entry"],
        Some("entry~"),
        &local_commit,
    );
    let entry = repos.local.join("entry");
    let metadata = fs::symlink_metadata(&entry).unwrap();
    assert!(
        !metadata.file_type().is_symlink(),
        "canceled rebase must restore the local regular file, not the remote symlink"
    );
    assert_eq!(fs::read_to_string(&entry).unwrap(), "Local entry edit\n");
    assert_eq!(fs::read_to_string(&script).unwrap(), "Local script\n");
    assert_ne!(
        fs::metadata(&script).unwrap().permissions().mode() & 0o111,
        0,
        "canceled rebase must restore the local executable mode"
    );
    let leftover_backup = fs::read_dir(&repos.local)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("entry~"))
        });
    assert!(
        leftover_backup.is_none(),
        "canceled rebase must not leave conflict backup files"
    );

    repos.start_external_rebase_from_instructions(&conflict);
    let metadata = fs::symlink_metadata(&entry).unwrap();
    assert!(
        metadata.file_type().is_symlink(),
        "remote symlink type must be visible during the external conflict"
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
    let add_template = format!("git -C {} add <resolved-file>", repos.quoted_local());
    repos.assert_instruction_line(&conflict, &add_template);
    let add = repos.run_recovery_command(&repos.add_line("entry"));
    assert!(
        add.status.success(),
        "copied add command failed: {}",
        String::from_utf8_lossy(&add.stderr)
    );
    let backup_name = backup.file_name().unwrap().to_str().unwrap().to_string();
    git(&repos.local, &["rm", "--quiet", "-f", "--", &backup_name]);
    let second = repos.run_recovery_command(&repos.continue_line());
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
    repos.stage_and_continue_from_instructions(&conflict, "script.sh");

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

#[tokio::test]
async fn save_rebases_local_commit_over_remote_changes_and_pushes_linear_history() {
    let repos = Repos::new(&[("manuscript.md", "Original wording\n")]);
    let remote_tip = repos.remote_edit(|other| {
        fs::write(other.join("manuscript.md"), "Remote wording\n").unwrap();
    });
    fs::write(repos.local.join("local.md"), "Local addition\n").unwrap();

    let manager = manager();
    assert_eq!(
        manager
            .save_workspace(&repos.local, "Add local file", "")
            .await
            .unwrap(),
        SaveResult::SavedAndPushed
    );
    let head = git(&repos.local, &["rev-parse", "HEAD"]);
    assert_eq!(git(&repos.local, &["rev-parse", "HEAD^"]), remote_tip);
    assert_eq!(
        git(&repos.local, &["log", "-1", "--format=%s", "HEAD"]),
        "Add local file"
    );
    assert_eq!(git(&repos.local, &["rev-list", "--merges", "HEAD"]), "");
    assert_eq!(
        fs::read_to_string(repos.local.join("local.md")).unwrap(),
        "Local addition\n"
    );
    assert_eq!(
        fs::read_to_string(repos.local.join("manuscript.md")).unwrap(),
        "Remote wording\n"
    );
    repos.assert_pushed(&head);

    let clone = repos.clone_remote("clone");
    assert_eq!(git(&clone, &["rev-parse", "HEAD"]), head);
    assert_eq!(
        fs::read_to_string(clone.join("local.md")).unwrap(),
        "Local addition\n"
    );
    assert_eq!(
        fs::read_to_string(clone.join("manuscript.md")).unwrap(),
        "Remote wording\n"
    );
    assert_eq!(git(&clone, &["status", "--porcelain"]), "");
    git(&clone, &["fsck", "--full", "--strict"]);
}

#[tokio::test]
async fn save_conflict_cancels_rebase_keeps_local_commit_and_never_pushes() {
    let repos = Repos::new(&[("manuscript.md", "Original wording\n")]);
    let remote_tip = repos.remote_edit(|other| {
        fs::write(other.join("manuscript.md"), "Remote wording\n").unwrap();
    });
    fs::write(repos.local.join("manuscript.md"), "Local save wording\n").unwrap();

    let manager = manager();
    let SaveResult::RebaseConflict(conflict) = manager
        .save_workspace(&repos.local, "Save local edit", "")
        .await
        .unwrap()
    else {
        panic!("Save conflict must return SaveResult::RebaseConflict");
    };
    let local_head = git(&repos.local, &["rev-parse", "HEAD"]);
    assert_ne!(local_head, remote_tip);
    assert_eq!(
        git(&repos.local, &["log", "-1", "--format=%s", "HEAD"]),
        "Save local edit"
    );
    repos.assert_conflict_facts(&conflict, &["manuscript.md"], &local_head);
    repos.assert_no_conflict_markers("manuscript.md");
    assert_eq!(
        fs::read_to_string(repos.local.join("manuscript.md")).unwrap(),
        "Local save wording\n"
    );
    assert_eq!(repos.remote_tip(), remote_tip);
    assert_eq!(git(&repos.other, &["rev-parse", "HEAD"]), remote_tip);

    // Retrying Save with the pending local commit (no new uncommitted work)
    // still reports the same conflict, keeps the commit, and performs no push.
    let SaveResult::RebaseConflict(retry) = manager
        .save_workspace(&repos.local, "Retry local edit", "")
        .await
        .unwrap()
    else {
        panic!("Retry Save must still return SaveResult::RebaseConflict");
    };
    assert_eq!(retry, conflict);
    repos.assert_conflict_facts(&retry, &["manuscript.md"], &local_head);
    assert_eq!(
        git(&repos.local, &["log", "-1", "--format=%s", "HEAD"]),
        "Save local edit"
    );
    assert_eq!(
        fs::read_to_string(repos.local.join("manuscript.md")).unwrap(),
        "Local save wording\n"
    );
    assert_eq!(repos.remote_tip(), remote_tip);
}

#[tokio::test]
async fn sync_and_save_do_not_rewrite_up_to_date_or_local_ahead_branches() {
    let repos = Repos::new(&[("manuscript.md", "Original wording\n")]);
    let initial = repos.remote_tip();
    let manager = manager();

    assert_eq!(
        manager.sync_workspace(&repos.local, "").await.unwrap(),
        SyncResult::Synced
    );
    assert_eq!(git(&repos.local, &["rev-parse", "HEAD"]), initial);
    assert_eq!(repos.remote_tip(), initial);

    fs::write(repos.local.join("local.md"), "Pending local work\n").unwrap();
    assert_eq!(
        manager
            .save_local_workspace(&repos.local, "Local pending revision")
            .await
            .unwrap(),
        SaveResult::SavedLocally
    );
    let local_commit = git(&repos.local, &["rev-parse", "HEAD"]);
    assert_eq!(repos.remote_tip(), initial);

    assert_eq!(
        manager.sync_workspace(&repos.local, "").await.unwrap(),
        SyncResult::SyncedAndPushed
    );
    assert_eq!(
        git(&repos.local, &["rev-parse", "HEAD"]),
        local_commit,
        "a local-ahead branch must be pushed without rewriting its commit"
    );
    assert_eq!(repos.remote_tip(), local_commit);
    assert_eq!(
        git(&repos.local, &["log", "-1", "--format=%s", "HEAD"]),
        "Local pending revision"
    );
    assert_eq!(git(&repos.local, &["rev-list", "--merges", "HEAD"]), "");
    assert_eq!(git(&repos.local, &["status", "--porcelain"]), "");
    let clone = repos.clone_remote("clone");
    assert_eq!(
        fs::read_to_string(clone.join("local.md")).unwrap(),
        "Pending local work\n"
    );
    assert_eq!(git(&clone, &["rev-parse", "HEAD"]), local_commit);
}
