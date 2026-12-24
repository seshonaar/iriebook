//! Native Git compatibility contract for Save to GitHub staging and commits.

use iriebook::resource_access::{git::GitClient, traits::GitAccess};
use std::{fs, path::Path, process::Command};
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

fn init_repo(path: &Path) {
    git(path, &["init"]);
    git(path, &["config", "user.name", "Native Save Test"]);
    git(path, &["config", "user.email", "native-save@example.test"]);
}

#[cfg(unix)]
#[test]
fn add_all_keeps_file_modes_and_symlinks_for_native_git() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let dir = TempDir::new().unwrap();
    init_repo(dir.path());
    let script = dir.path().join("publish.sh");
    fs::write(&script, "#!/bin/sh\necho publish\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let target = dir.path().join("notes.md");
    fs::write(&target, "target text\n").unwrap();
    symlink("notes.md", dir.path().join("linked.md")).unwrap();

    let client = GitClient;
    client.add_all(dir.path()).unwrap();

    let staged = git(dir.path(), &["ls-files", "--stage"]);
    assert!(
        staged
            .lines()
            .any(|line| line.starts_with("100755 ") && line.ends_with("\tpublish.sh")),
        "executable mode must reach the index: {staged}"
    );
    assert!(
        staged
            .lines()
            .any(|line| line.starts_with("120000 ") && line.ends_with("\tlinked.md")),
        "symlink mode must reach the index: {staged}"
    );

    let hash = client.commit(dir.path(), "Preserve modes").unwrap();
    assert_eq!(hash, git(dir.path(), &["rev-parse", "HEAD"]));
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");
    git(dir.path(), &["fsck", "--full", "--strict"]);
}

#[test]
fn add_all_stages_tracked_changes_and_respects_gitignore_in_native_git() {
    let dir = TempDir::new().unwrap();
    init_repo(dir.path());
    fs::write(dir.path().join(".gitignore"), "yard/\n").unwrap();
    fs::write(dir.path().join("keep.md"), "first\n").unwrap();
    fs::write(dir.path().join("delete.md"), "remove me\n").unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-m", "Initial"]);

    fs::write(dir.path().join("keep.md"), "second\n").unwrap();
    fs::remove_file(dir.path().join("delete.md")).unwrap();
    fs::create_dir_all(dir.path().join("nested")).unwrap();
    fs::write(dir.path().join("nested/new.md"), "new\n").unwrap();
    fs::create_dir_all(dir.path().join("yard")).unwrap();
    fs::write(dir.path().join("yard/book.epub"), "ignored\n").unwrap();

    let client = GitClient;
    client.add_all(dir.path()).unwrap();

    let staged = git(dir.path(), &["diff", "--cached", "--name-status"]);
    let lines: Vec<&str> = staged.lines().collect();
    assert!(lines.contains(&"M\tkeep.md"), "{staged}");
    assert!(lines.contains(&"D\tdelete.md"), "{staged}");
    assert!(lines.contains(&"A\tnested/new.md"), "{staged}");
    assert!(!staged.contains("yard/book.epub"), "{staged}");

    client.commit(dir.path(), "Native staging").unwrap();
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");
    assert_eq!(
        fs::read_to_string(dir.path().join("yard/book.epub")).unwrap(),
        "ignored\n"
    );
}
