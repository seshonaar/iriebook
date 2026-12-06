//! Workspace cover-design lifecycle policy.
//!
//! Creating, resetting, duplicating, renaming, and deleting designs. It depends
//! on design storage, the usage provider, and the bundled starter only;
//! validation and rendering belong to the cover workflow, so this manager never
//! changes when DesignCraft does.

use crate::resource_access::cover_design_usage::CoverDesignUsageProvider;
use crate::resource_access::design_library::{CoverDesignEntry, CoverDesignLibrary};
use crate::utilities::cover_starter;
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CoverDesignLifecycleError {
    #[error("design {0:?} does not exist")]
    Missing(String),
    #[error("design {0:?} already exists")]
    Exists(String),
    #[error("design {0:?} is used by {1} book(s); rename or delete it from those books first")]
    InUse(String, usize),
    #[error("design name is not usable: {0}")]
    Invalid(String),
    #[error("design storage problem: {0}")]
    Storage(String),
}

impl CoverDesignLifecycleError {
    /// Stable code consumed by the desktop surface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Missing(_) => "missing_design",
            Self::Exists(_) => "design_exists",
            Self::InUse(_, _) => "design_in_use",
            Self::Invalid(_) => "invalid_design",
            Self::Storage(_) => "resource_failure",
        }
    }
}

pub struct CoverDesignLibraryManager {
    library: CoverDesignLibrary,
    usage: Arc<dyn CoverDesignUsageProvider>,
}

impl CoverDesignLibraryManager {
    pub fn new(library: CoverDesignLibrary, usage: Arc<dyn CoverDesignUsageProvider>) -> Self {
        Self { library, usage }
    }

    pub fn library(&self) -> &CoverDesignLibrary {
        &self.library
    }

    pub fn list(&self) -> Result<Vec<CoverDesignEntry>, CoverDesignLifecycleError> {
        self.library.list().map_err(storage)
    }

    pub fn create_from_starter(&self, name: &str) -> Result<(), CoverDesignLifecycleError> {
        self.library
            .write_new(name, cover_starter::template_bytes())
            .map_err(|error| match error {
                error if is_missing(&error) => CoverDesignLifecycleError::Missing(name.to_string()),
                error if is_exists(&error) => CoverDesignLifecycleError::Exists(name.to_string()),
                other => storage(other),
            })
    }

    pub fn reset_to_default(&self, name: &str) -> Result<(), CoverDesignLifecycleError> {
        self.library
            .replace(name, cover_starter::template_bytes())
            .map_err(|error| map_with_name(error, name, name))
    }

    pub fn duplicate(&self, from: &str, to: &str) -> Result<(), CoverDesignLifecycleError> {
        self.library
            .duplicate(from, to)
            .map_err(|error| map_with_name(error, from, to))
    }

    pub fn rename(&self, from: &str, to: &str) -> Result<(), CoverDesignLifecycleError> {
        self.ensure_not_in_use(from)?;
        self.library
            .rename(from, to)
            .map_err(|error| map_with_name(error, from, to))
    }

    pub fn delete(&self, name: &str) -> Result<(), CoverDesignLifecycleError> {
        self.ensure_not_in_use(name)?;
        self.library
            .delete(name)
            .map_err(|error| map_with_name(error, name, name))
    }

    pub fn ensure_not_in_use(&self, name: &str) -> Result<(), CoverDesignLifecycleError> {
        let count = self.usage.used_by(name).len();
        if count > 0 {
            return Err(CoverDesignLifecycleError::InUse(name.to_string(), count));
        }
        Ok(())
    }
}

fn is_missing(error: &crate::utilities::error::IrieBookError) -> bool {
    error.to_string().contains("does not exist")
}

fn is_exists(error: &crate::utilities::error::IrieBookError) -> bool {
    error.to_string().contains("already exists")
}

fn map_with_name(
    error: crate::utilities::error::IrieBookError,
    from: &str,
    to: &str,
) -> CoverDesignLifecycleError {
    if is_missing(&error) {
        CoverDesignLifecycleError::Missing(from.to_string())
    } else if is_exists(&error) {
        CoverDesignLifecycleError::Exists(to.to_string())
    } else {
        storage(error)
    }
}

fn storage(error: crate::utilities::error::IrieBookError) -> CoverDesignLifecycleError {
    if error.to_string().contains("not a plain file name") {
        CoverDesignLifecycleError::Invalid(error.to_string())
    } else {
        CoverDesignLifecycleError::Storage(error.to_string())
    }
}

#[cfg(test)]
#[path = "cover_design_library_tests.rs"]
mod tests;
