//! Desktop-facing view of the workspace cover designs.
//!
//! It composes design storage, the usage discovery, and (later) thumbnails into
//! one stable view. Policy stays in the design-library manager; rendering stays
//! in the workflow.

use crate::cover_panel::CoverPanelFailure;
use iriebook::managers::cover_design_library::{
    CoverDesignLibraryManager, CoverDesignLifecycleError,
};
use iriebook::managers::cover_design_thumbnails::CoverDesignThumbnailManager;
use iriebook::resource_access::cover_design_usage::WorkspaceCoverDesignUsage;
use iriebook::resource_access::design_library::CoverDesignLibrary;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CoverDesignRow {
    pub name: String,
    pub sha256: String,
    pub thumbnail_path: Option<String>,
    /// Workspace-relative book folders naming this design.
    pub used_by: Vec<String>,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CoverDesignsState {
    pub designs: Vec<CoverDesignRow>,
}

pub fn designs_state(workspace: &Path) -> Result<CoverDesignsState, CoverPanelFailure> {
    let usage = WorkspaceCoverDesignUsage::new(workspace);
    let map = usage.usage();
    let manager = manager(workspace);
    let entries = manager.list().map_err(lifecycle_failure)?;
    let thumbnails = CoverDesignThumbnailManager::new(
        workspace,
        crate::cover_composition::production_thumbnailer(),
    );
    let mut designs = Vec::with_capacity(entries.len());
    for entry in entries {
        let used_by = map
            .get(&entry.name)
            .into_iter()
            .flatten()
            .filter_map(|book| relative(workspace, book))
            .collect();
        let (thumbnail_path, problem) = match thumbnails.ensure(&entry.name, &entry.sha256) {
            Ok(path) => (Some(path.to_string_lossy().into_owned()), None),
            Err(error) => (None, Some(error.to_string())),
        };
        designs.push(CoverDesignRow {
            name: entry.name,
            sha256: entry.sha256,
            thumbnail_path,
            used_by,
            problem,
        });
    }
    Ok(CoverDesignsState { designs })
}

pub fn create_design(workspace: &Path, name: &str) -> Result<CoverDesignsState, CoverPanelFailure> {
    manager(workspace)
        .create_from_starter(name)
        .map_err(lifecycle_failure)?;
    designs_state(workspace)
}

pub fn import_design(
    workspace: &Path,
    workflow: &iriebook::managers::cover_workflow::CoverWorkflow,
    source: &Path,
    name: &str,
) -> Result<CoverDesignsState, CoverPanelFailure> {
    workflow
        .import_design(source, name)
        .map_err(|error| CoverPanelFailure {
            code: error.code().to_string(),
            message: error.to_string(),
        })?;
    designs_state(workspace)
}

pub fn reset_design(workspace: &Path, name: &str) -> Result<CoverDesignsState, CoverPanelFailure> {
    manager(workspace)
        .reset_to_default(name)
        .map_err(lifecycle_failure)?;
    designs_state(workspace)
}

pub fn duplicate_design(
    workspace: &Path,
    from: &str,
    to: &str,
) -> Result<CoverDesignsState, CoverPanelFailure> {
    manager(workspace)
        .duplicate(from, to)
        .map_err(lifecycle_failure)?;
    designs_state(workspace)
}

pub fn rename_design(
    workspace: &Path,
    from: &str,
    to: &str,
) -> Result<CoverDesignsState, CoverPanelFailure> {
    manager(workspace)
        .rename(from, to)
        .map_err(lifecycle_failure)?;
    designs_state(workspace)
}

pub fn delete_design(workspace: &Path, name: &str) -> Result<CoverDesignsState, CoverPanelFailure> {
    manager(workspace).delete(name).map_err(lifecycle_failure)?;
    designs_state(workspace)
}

pub fn open_design_path(workspace: &Path, name: &str) -> Result<PathBuf, CoverPanelFailure> {
    CoverDesignLibrary::new(workspace)
        .path(name)
        .map_err(|error| CoverPanelFailure {
            code: "missing_design".to_string(),
            message: error.to_string(),
        })
}

fn manager(workspace: &Path) -> CoverDesignLibraryManager {
    let usage = WorkspaceCoverDesignUsage::new(workspace);
    CoverDesignLibraryManager::new(CoverDesignLibrary::new(workspace), Arc::new(usage))
}

fn lifecycle_failure(error: CoverDesignLifecycleError) -> CoverPanelFailure {
    CoverPanelFailure {
        code: error.code().to_string(),
        message: error.to_string(),
    }
}

fn relative(workspace: &Path, book: &Path) -> Option<String> {
    book.strip_prefix(workspace)
        .ok()
        .map(|path| path.to_string_lossy().into_owned())
}

#[cfg(test)]
#[path = "cover_designs_panel_tests.rs"]
mod tests;
