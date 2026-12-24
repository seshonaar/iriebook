//! Real native-Git Save to GitHub acceptance for staging, modes, and commits.

#![cfg(unix)]

use iriebook::managers::repository_manager::{RepositoryManager, SaveResult};
use iriebook::resource_access::{git::GitClient, traits::GitAccess};
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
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
        "git {args:?} in {} failed: {}",
        path.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

fn git_dir(git_dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command
        .arg(format!("--git-dir={}", git_dir.display()))
        .args(args)
        .current_dir(git_dir.parent().unwrap())
        .env("GIT_TERMINAL_PROMPT", "0");
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "git --git-dir={} {args:?} failed: {}",
        git_dir.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

#[tokio::test]
async fn save_to_github_uses_native_git_modes_symlinks_and_valid_commits() {
    let temp = TempDir::new().unwrap();
    let remote = temp.path().join("origin.git");
    let library = temp.path().join("library");
    fs::create_dir_all(&library).unwrap();

    git(
        temp.path(),
        &[
            "init",
            "--bare",
            "--quiet",
            "--initial-branch=main",
            remote.to_str().unwrap(),
        ],
    );
    git(&library, &["init", "--quiet", "--initial-branch=main"]);
    git(&library, &["config", "user.name", "Native Save Acceptance"]);
    git(
        &library,
        &[
            "config",
            "user.email",
            "native-save-acceptance@example.test",
        ],
    );
    git(&library, &["config", "commit.gpgsign", "false"]);
    git(
        &library,
        &[
            "remote",
            "add",
            "origin",
            &format!("file://{}", remote.display()),
        ],
    );

    let manager = RepositoryManager::new(Arc::new(GitClient));
    let book_dir = library.join("Synthetic Book");
    fs::create_dir_all(&book_dir).unwrap();
    fs::write(library.join(".gitignore"), "yard/\n").unwrap();
    fs::write(book_dir.join("manuscript.md"), "First draft line.\n").unwrap();
    fs::write(book_dir.join("notes.md"), "Temporary notes.\n").unwrap();

    assert_eq!(
        manager
            .save_workspace(&library, "Initial synthetic library", "")
            .await
            .unwrap(),
        SaveResult::SavedAndPushed
    );
    let initial_head = git(&library, &["rev-parse", "HEAD"]);
    assert_eq!(initial_head.len(), 40);
    assert_eq!(
        git(&library, &["log", "-1", "--format=%s"]),
        "Initial synthetic library"
    );
    assert_eq!(git(&library, &["status", "--porcelain"]), "");
    assert_eq!(
        git_dir(&remote, &["rev-parse", "refs/heads/main"]),
        initial_head
    );

    fs::write(book_dir.join("manuscript.md"), "Second draft line.\n").unwrap();
    fs::remove_file(book_dir.join("notes.md")).unwrap();
    fs::write(book_dir.join("scene.md"), "A new synthetic scene.\n").unwrap();

    let tools = library.join("tools");
    fs::create_dir_all(&tools).unwrap();
    let publish_script = tools.join("publish.sh");
    fs::write(&publish_script, "#!/bin/sh\necho synthetic publish\n").unwrap();
    fs::set_permissions(&publish_script, fs::Permissions::from_mode(0o755)).unwrap();

    let links = library.join("links");
    fs::create_dir_all(&links).unwrap();
    let link_target = "../Synthetic Book/manuscript.md";
    symlink(link_target, links.join("latest.md")).unwrap();

    let ignored_dir = library.join("yard");
    fs::create_dir_all(&ignored_dir).unwrap();
    fs::write(ignored_dir.join("book.epub"), "ignored export\n").unwrap();

    assert_eq!(
        manager
            .save_workspace(&library, "Preserve modes and symlinks", "")
            .await
            .unwrap(),
        SaveResult::SavedAndPushed
    );

    let head = git(&library, &["rev-parse", "HEAD"]);
    assert_ne!(head, initial_head);
    assert_eq!(head.len(), 40);
    assert_eq!(git(&library, &["rev-parse", "HEAD^"]), initial_head);
    assert_eq!(
        git(&library, &["log", "-1", "--format=%s"]),
        "Preserve modes and symlinks"
    );
    assert_eq!(git(&library, &["cat-file", "-t", "HEAD"]), "commit");
    assert_eq!(
        git(&library, &["log", "-1", "--format=%an <%ae>"],),
        "Native Save Acceptance <native-save-acceptance@example.test>"
    );
    assert_eq!(
        fs::read_to_string(ignored_dir.join("book.epub")).unwrap(),
        "ignored export\n"
    );

    let staged = git(&library, &["ls-files", "--stage"]);
    assert!(
        staged
            .lines()
            .any(|line| line.starts_with("100755 ") && line.ends_with("\ttools/publish.sh")),
        "executable must be staged as 100755:\n{staged}"
    );
    assert!(
        staged
            .lines()
            .any(|line| line.starts_with("120000 ") && line.ends_with("\tlinks/latest.md")),
        "symlink must be staged as 120000:\n{staged}"
    );
    assert!(
        staged
            .lines()
            .any(|line| line.starts_with("100644 ")
                && line.ends_with("\tSynthetic Book/manuscript.md")),
        "regular file must remain 100644:\n{staged}"
    );
    assert!(
        !staged.contains("yard/book.epub"),
        "ignored export must stay unstaged:\n{staged}"
    );
    assert_eq!(git(&library, &["status", "--porcelain"]), "");
    let tree = git(&library, &["ls-tree", "-r", "HEAD"]);
    assert!(
        tree.contains("100755 blob ") && tree.contains("\ttools/publish.sh"),
        "{tree}"
    );
    assert!(
        tree.contains("120000 blob ") && tree.contains("\tlinks/latest.md"),
        "{tree}"
    );
    assert_eq!(
        git(&library, &["cat-file", "-p", "HEAD:links/latest.md"]),
        link_target
    );
    assert_eq!(
        git(&library, &["cat-file", "-p", "HEAD:tools/publish.sh"]),
        "#!/bin/sh\necho synthetic publish"
    );
    git(&library, &["fsck", "--full", "--strict"]);

    assert_eq!(git_dir(&remote, &["rev-parse", "refs/heads/main"]), head);
    assert_eq!(
        git_dir(&remote, &["log", "-1", "--format=%s", "refs/heads/main"]),
        "Preserve modes and symlinks"
    );
    git_dir(&remote, &["fsck", "--full", "--strict"]);

    let clone = temp.path().join("clone");
    git(
        temp.path(),
        &[
            "clone",
            "--quiet",
            &format!("file://{}", remote.display()),
            clone.to_str().unwrap(),
        ],
    );
    assert_eq!(git(&clone, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&clone, &["status", "--porcelain"]), "");
    assert_eq!(
        fs::read_to_string(clone.join("Synthetic Book/manuscript.md")).unwrap(),
        "Second draft line.\n"
    );
    assert_eq!(
        fs::read_to_string(clone.join("Synthetic Book/scene.md")).unwrap(),
        "A new synthetic scene.\n"
    );
    assert!(!clone.join("Synthetic Book/notes.md").exists());
    assert!(!clone.join("yard/book.epub").exists());
    let publish_metadata = fs::metadata(clone.join("tools/publish.sh")).unwrap();
    assert_ne!(
        publish_metadata.permissions().mode() & 0o111,
        0,
        "cloned executable must keep its execute bits"
    );
    let link_metadata = fs::symlink_metadata(clone.join("links/latest.md")).unwrap();
    assert!(link_metadata.file_type().is_symlink());
    assert_eq!(
        fs::read_link(clone.join("links/latest.md")).unwrap(),
        PathBuf::from(link_target)
    );
    git(&clone, &["fsck", "--full", "--strict"]);

    // A clean save must not create an empty commit or move the branch.
    assert_eq!(
        manager
            .save_workspace(&library, "Nothing changed", "")
            .await
            .unwrap(),
        SaveResult::SavedAndPushed
    );
    assert_eq!(git(&library, &["rev-parse", "HEAD"]), head);
    assert_eq!(git_dir(&remote, &["rev-parse", "refs/heads/main"]), head);
    assert!(!GitClient.has_uncommitted_changes(&library).unwrap());

    println!(
        "native save push valid: head={head} remote={} executable=100755 symlink=120000",
        remote.display()
    );
}
