//! Workspace cover designs: names, files, digests, and atomic writes.
//!
//! This module is storage only. It knows nothing about books, print settings,
//! or DesignCraft; lifecycle policy lives in the design-library manager.
//!
//! A design is `<workspace>/designs/<name>.designcraft`. Names are file stems,
//! never paths. Reads refuse symlinks and escapes from the designs folder.

use crate::utilities::error::IrieBookError;
use crate::utilities::hash::sha256_hex_bytes;
use std::fs;
use std::path::{Path, PathBuf};

pub const DESIGNS_DIR: &str = "designs";
pub const DESIGN_EXTENSION: &str = "designcraft";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverDesignEntry {
    pub name: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedDesign {
    pub path: PathBuf,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverDesignLibrary {
    workspace: PathBuf,
}

impl CoverDesignLibrary {
    pub fn new(workspace: impl Into<PathBuf>) -> Self {
        Self {
            workspace: workspace.into(),
        }
    }

    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    pub fn root(&self) -> PathBuf {
        self.workspace.join(DESIGNS_DIR)
    }

    pub fn list(&self) -> Result<Vec<CoverDesignEntry>, IrieBookError> {
        let root = self.root();
        if !root.exists() {
            return Ok(Vec::new());
        }
        let mut entries = Vec::new();
        let read = fs::read_dir(&root).map_err(|source| IrieBookError::FileRead {
            path: root.display().to_string(),
            source,
        })?;
        for entry in read {
            let entry = entry.map_err(|error| {
                IrieBookError::CoverDesign(format!("designs folder cannot be read: {error}"))
            })?;
            let path = entry.path();
            let Some(name) = design_name(&path) else {
                continue;
            };
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(_) => continue,
            };
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                continue;
            }
            let bytes = match fs::read(&path) {
                Ok(bytes) => bytes,
                Err(_) => continue,
            };
            entries.push(CoverDesignEntry {
                name,
                sha256: sha256_hex_bytes(&bytes),
            });
        }
        entries.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(entries)
    }

    pub fn exists(&self, name: &str) -> bool {
        self.path(name).is_ok()
    }

    /// Resolve a design name to its regular file inside the designs folder.
    pub fn path(&self, name: &str) -> Result<PathBuf, IrieBookError> {
        validate_name(name)?;
        let root = self.root();
        let candidate = root.join(format!("{name}.{DESIGN_EXTENSION}"));
        let metadata = fs::symlink_metadata(&candidate).map_err(|_| missing(name))?;
        if metadata.file_type().is_symlink() {
            return Err(IrieBookError::CoverDesign(format!(
                "design {name:?} is a symlink; designs must be regular files"
            )));
        }
        if !metadata.is_file() {
            return Err(missing(name));
        }
        let canonical_root = root.canonicalize().map_err(|error| {
            IrieBookError::CoverDesign(format!(
                "designs folder {} cannot be resolved: {error}",
                root.display()
            ))
        })?;
        let canonical = candidate.canonicalize().map_err(|_| missing(name))?;
        if !canonical.starts_with(&canonical_root) {
            return Err(IrieBookError::CoverDesign(format!(
                "design {name:?} resolves outside the designs folder"
            )));
        }
        Ok(canonical)
    }

    pub fn digest(&self, name: &str) -> Result<String, IrieBookError> {
        let path = self.path(name)?;
        let bytes = fs::read(&path).map_err(|source| IrieBookError::FileRead {
            path: path.display().to_string(),
            source,
        })?;
        Ok(sha256_hex_bytes(&bytes))
    }

    /// Write a new design. Refuses an existing name and never overwrites.
    pub fn write_new(&self, name: &str, bytes: &[u8]) -> Result<(), IrieBookError> {
        validate_name(name)?;
        let destination = self.destination(name)?;
        if destination.exists() {
            return Err(exists(name));
        }
        write_atomic(&destination, bytes)
    }

    /// Copy an existing design to a new name. Refuses an existing target.
    pub fn duplicate(&self, from: &str, to: &str) -> Result<(), IrieBookError> {
        validate_name(to)?;
        let source = self.path(from)?;
        let destination = self.destination(to)?;
        if destination.exists() {
            return Err(exists(to));
        }
        let bytes = fs::read(&source).map_err(|source_error| IrieBookError::FileRead {
            path: source.display().to_string(),
            source: source_error,
        })?;
        write_atomic(&destination, &bytes)
    }

    /// Rename a design file. Refuses an existing target.
    pub fn rename(&self, from: &str, to: &str) -> Result<(), IrieBookError> {
        validate_name(to)?;
        let source = self.path(from)?;
        let destination = self.destination(to)?;
        if destination.exists() {
            return Err(exists(to));
        }
        fs::rename(&source, &destination).map_err(|error| {
            IrieBookError::CoverDesign(format!(
                "design {from:?} cannot be renamed to {to:?}: {error}"
            ))
        })
    }

    pub fn delete(&self, name: &str) -> Result<(), IrieBookError> {
        let path = self.path(name)?;
        fs::remove_file(&path).map_err(|error| {
            IrieBookError::CoverDesign(format!("design {name:?} cannot be removed: {error}"))
        })
    }

    /// Copy a design into `directory` and hash those same bytes.
    ///
    /// The digest belongs to the staged copy a renderer reads, not to an
    /// earlier read of the source path.
    pub fn stage(&self, name: &str, directory: &Path) -> Result<StagedDesign, IrieBookError> {
        let source = self.path(name)?;
        let bytes = fs::read(&source).map_err(|source_error| IrieBookError::FileRead {
            path: source.display().to_string(),
            source: source_error,
        })?;
        fs::create_dir_all(directory).map_err(|error| {
            IrieBookError::CoverDesign(format!(
                "staging folder {} cannot be created: {error}",
                directory.display()
            ))
        })?;
        let path = directory.join(format!("{name}.{DESIGN_EXTENSION}"));
        fs::write(&path, &bytes).map_err(|source| IrieBookError::FileWrite {
            path: path.display().to_string(),
            source,
        })?;
        Ok(StagedDesign {
            path,
            sha256: sha256_hex_bytes(&bytes),
        })
    }

    fn destination(&self, name: &str) -> Result<PathBuf, IrieBookError> {
        let root = self.root();
        fs::create_dir_all(&root).map_err(|error| {
            IrieBookError::CoverDesign(format!(
                "designs folder {} cannot be created: {error}",
                root.display()
            ))
        })?;
        let root = root.canonicalize().map_err(|error| {
            IrieBookError::CoverDesign(format!(
                "designs folder {} cannot be resolved: {error}",
                root.display()
            ))
        })?;
        Ok(root.join(format!("{name}.{DESIGN_EXTENSION}")))
    }
}

fn design_name(path: &Path) -> Option<String> {
    if path.extension()?.to_str()? != DESIGN_EXTENSION {
        return None;
    }
    path.file_stem()?.to_str().map(str::to_string)
}

fn validate_name(name: &str) -> Result<(), IrieBookError> {
    let invalid = name.is_empty()
        || name == "."
        || name == ".."
        || name.starts_with('.')
        || name.ends_with('.')
        || name.ends_with(' ')
        || name.chars().any(|character| {
            character.is_control() || matches!(character, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        });
    if invalid {
        return Err(IrieBookError::CoverDesign(format!(
            "design name {name:?} is not a plain file name"
        )));
    }
    Ok(())
}

fn missing(name: &str) -> IrieBookError {
    IrieBookError::CoverDesign(format!("design {name:?} does not exist"))
}

fn exists(name: &str) -> IrieBookError {
    IrieBookError::CoverDesign(format!("design {name:?} already exists"))
}

fn write_atomic(destination: &Path, bytes: &[u8]) -> Result<(), IrieBookError> {
    let parent = destination.parent().ok_or_else(|| {
        IrieBookError::CoverDesign(format!(
            "design path {} has no parent folder",
            destination.display()
        ))
    })?;
    let temporary = parent.join(format!(
        ".{}.{}.tmp",
        destination
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("design"),
        std::process::id()
    ));
    fs::write(&temporary, bytes).map_err(|source| IrieBookError::FileWrite {
        path: temporary.display().to_string(),
        source,
    })?;
    if let Err(error) = fs::rename(&temporary, destination) {
        let _ = fs::remove_file(&temporary);
        return Err(IrieBookError::CoverDesign(format!(
            "design cannot be written to {}: {error}",
            destination.display()
        )));
    }
    Ok(())
}

#[cfg(test)]
#[path = "design_library_tests.rs"]
mod tests;
