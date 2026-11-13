//! One workspace directory walker for manifest and series discovery.
//!
//! The walker owns the skip list and the symlink/cycle policy. Callers decide what a directory
//! means; a failed traversal is reported with its path instead of being silently skipped.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

/// Directories that never contain a book or a relevant manifest.
pub const WORKSPACE_SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "yard",
    "irie",
    "node_modules",
    ".iriebook",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceWalkIssue {
    TraversalFailure { path: PathBuf },
}

/// Visit every directory under `root`, including `root`, exactly once.
///
/// Directory symlinks are followed so a symlinked library remains discoverable, but a canonical
/// path is visited at most once. This keeps a symlink cycle from recursing forever without
/// changing the files that a single canonical location contributes.
pub fn walk_workspace_directories(
    root: &Path,
    visit: &mut impl FnMut(&Path),
    issues: &mut Vec<WorkspaceWalkIssue>,
) {
    let root = match fs::canonicalize(root) {
        Ok(root) => root,
        Err(_) => {
            issues.push(WorkspaceWalkIssue::TraversalFailure {
                path: root.to_path_buf(),
            });
            return;
        }
    };
    let mut visited = HashSet::new();
    walk_directory(&root, visit, issues, &mut visited);
}

fn walk_directory(
    directory: &Path,
    visit: &mut impl FnMut(&Path),
    issues: &mut Vec<WorkspaceWalkIssue>,
    visited: &mut HashSet<PathBuf>,
) {
    let canonical = match fs::canonicalize(directory) {
        Ok(canonical) => canonical,
        Err(_) => {
            issues.push(WorkspaceWalkIssue::TraversalFailure {
                path: directory.to_path_buf(),
            });
            return;
        }
    };
    if !visited.insert(canonical.clone()) {
        return;
    }
    visit(&canonical);

    let entries = match fs::read_dir(&canonical) {
        Ok(entries) => entries,
        Err(_) => {
            issues.push(WorkspaceWalkIssue::TraversalFailure { path: canonical });
            return;
        }
    };

    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                issues.push(WorkspaceWalkIssue::TraversalFailure {
                    path: canonical.clone(),
                });
                continue;
            }
        };
        let path = entry.path();
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| WORKSPACE_SKIP_DIRS.contains(&name))
        {
            continue;
        }
        let is_directory = match entry.file_type() {
            Ok(file_type) if file_type.is_dir() => true,
            Ok(file_type) if file_type.is_symlink() => match fs::metadata(&path) {
                Ok(metadata) => metadata.is_dir(),
                Err(_) => {
                    issues.push(WorkspaceWalkIssue::TraversalFailure { path: path.clone() });
                    false
                }
            },
            Ok(_) => false,
            Err(_) => {
                issues.push(WorkspaceWalkIssue::TraversalFailure { path: path.clone() });
                false
            }
        };
        if is_directory {
            walk_directory(&path, visit, issues, visited);
        }
    }
}

#[cfg(test)]
#[path = "workspace_walk_tests.rs"]
mod tests;
