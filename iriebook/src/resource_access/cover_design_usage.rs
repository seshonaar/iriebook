//! Which workspace books name a cover design.
//!
//! Discovery only: it walks the workspace with the shared walker, reads each
//! book's cover config through `cover_store`, and reports the design a book
//! names. It owns no design storage and no lifecycle policy.

use super::cover_store;
use super::workspace_walk::walk_workspace_directories;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The lifecycle manager's view of usage; a fake replaces it in tests.
pub trait CoverDesignUsageProvider: Send + Sync {
    fn used_by(&self, design: &str) -> Vec<PathBuf>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceCoverDesignUsage {
    workspace: PathBuf,
}

impl WorkspaceCoverDesignUsage {
    pub fn new(workspace: impl Into<PathBuf>) -> Self {
        Self {
            workspace: workspace.into(),
        }
    }

    /// Design name to the book folders naming it, sorted deterministically.
    pub fn usage(&self) -> BTreeMap<String, Vec<PathBuf>> {
        let mut directories = Vec::new();
        let mut issues = Vec::new();
        walk_workspace_directories(
            &self.workspace,
            &mut |directory| directories.push(directory.to_path_buf()),
            &mut issues,
        );
        let mut usage: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
        for directory in directories {
            if !directory.join("metadata.yaml").is_file() {
                continue;
            }
            let book = directory.join("book.md");
            let Ok(Some(config)) = cover_store::load_cover_config(&book) else {
                continue;
            };
            usage.entry(config.design.name).or_default().push(directory);
        }
        for books in usage.values_mut() {
            books.sort();
        }
        usage
    }

    pub fn book_count(&self, design: &str) -> usize {
        self.usage().get(design).map(Vec::len).unwrap_or(0)
    }

    pub fn workspace(&self) -> &Path {
        &self.workspace
    }
}

impl CoverDesignUsageProvider for WorkspaceCoverDesignUsage {
    fn used_by(&self, design: &str) -> Vec<PathBuf> {
        self.usage().remove(design).unwrap_or_default()
    }
}

#[cfg(test)]
#[path = "cover_design_usage_tests.rs"]
mod tests;
