//! Read-only recovery of missing immutable snapshots from the local Git object history.
//!
//! Snapshots are exact bytes captured before any Git commit exists, so the live store
//! remains filesystem-backed. When a tracked snapshot deletion arrives from another
//! machine, the blob still exists in the repository history; restoring it here keeps
//! local-only draft evidence usable without requiring the user to inspect Git.

use crate::utilities::editorial::SnapshotId;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub(super) fn recover_snapshot(edition: &Path, id: &SnapshotId) -> Option<String> {
    let root = repository_root(edition)?;
    let relative = snapshot_repository_path(edition, &root, id)?;
    let log = git_output(&root, &["log", "--all", "--format=%H", "--", &relative])?;
    for commit in String::from_utf8(log)
        .ok()?
        .lines()
        .filter(|line| !line.is_empty())
    {
        let object = format!("{commit}:{relative}");
        let Some(output) = git_output(&root, &["show", &object]) else {
            continue;
        };
        let Ok(text) = String::from_utf8(output) else {
            continue;
        };
        if SnapshotId::for_text(&text) == *id {
            tracing::info!(
                snapshot = id.as_str(),
                path = %relative,
                "Restored missing editorial snapshot from local Git history"
            );
            return Some(text);
        }
    }
    None
}

fn repository_root(edition: &Path) -> Option<PathBuf> {
    let output = Command::new("git")
        .arg("-C")
        .arg(edition)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let root = text.trim();
    (!root.is_empty()).then(|| PathBuf::from(root))
}

fn snapshot_repository_path(
    edition: &Path,
    repository_root: &Path,
    id: &SnapshotId,
) -> Option<String> {
    let edition = fs::canonicalize(edition).ok()?;
    let repository_root = fs::canonicalize(repository_root).ok()?;
    let relative = edition.strip_prefix(&repository_root).ok()?;
    let mut parts = Vec::new();
    for component in relative.components() {
        parts.push(component.as_os_str().to_str()?.to_owned());
    }
    parts.extend([
        ".iriebook".to_owned(),
        "translation".to_owned(),
        "snapshots".to_owned(),
        format!("{}.md", id.as_str()),
    ]);
    Some(parts.join("/"))
}

fn git_output(repository_root: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repository_root)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(args)
        .output()
        .ok()?;
    output.status.success().then_some(output.stdout)
}
