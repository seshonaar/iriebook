use super::*;
use std::fs;
use tempfile::TempDir;

fn names(root: &Path, visited: &[PathBuf]) -> Vec<String> {
    let mut names: Vec<_> = visited
        .iter()
        .map(|path| {
            path.strip_prefix(root)
                .unwrap_or(path)
                .display()
                .to_string()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn walks_directories_once_and_skips_generated_folders() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("book/nested")).unwrap();
    fs::create_dir_all(root.join("target/ignored")).unwrap();
    fs::create_dir_all(root.join(".iriebook/translation")).unwrap();

    let mut visited = Vec::new();
    let mut issues = Vec::new();
    walk_workspace_directories(
        root,
        &mut |path| visited.push(path.to_path_buf()),
        &mut issues,
    );

    assert!(issues.is_empty());
    assert_eq!(names(root, &visited), vec!["", "book", "book/nested"]);
}

#[cfg(unix)]
#[test]
fn symlink_cycle_terminates_without_duplicate_visits() {
    use std::os::unix::fs::symlink;

    let temp = TempDir::new().unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("book")).unwrap();
    symlink(root, root.join("book/loop")).unwrap();

    let mut visited = Vec::new();
    let mut issues = Vec::new();
    walk_workspace_directories(
        root,
        &mut |path| visited.push(path.to_path_buf()),
        &mut issues,
    );

    assert!(issues.is_empty());
    assert_eq!(names(root, &visited), vec!["", "book"]);
}

#[test]
fn unreadable_root_is_a_traversal_failure() {
    let temp = TempDir::new().unwrap();
    let missing = temp.path().join("missing");
    let mut visited = Vec::new();
    let mut issues = Vec::new();
    walk_workspace_directories(
        &missing,
        &mut |path| visited.push(path.to_path_buf()),
        &mut issues,
    );
    assert!(visited.is_empty());
    assert_eq!(
        issues,
        vec![WorkspaceWalkIssue::TraversalFailure { path: missing }]
    );
}
