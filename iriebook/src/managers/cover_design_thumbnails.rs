//! Workspace design thumbnails.
//!
//! A small management layer between the library tab and the renderer: it keys a
//! workspace cache by design digest and regenerates only when the design changes.
//! The lifecycle manager stays renderer-free; this is where the adapter is used.

use crate::resource_access::design_library::CoverDesignLibrary;
use crate::resource_access::designcraft::DesignCraftThumbnailer;
use crate::utilities::error::IrieBookError;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

pub const THUMBNAIL_SIZE: u32 = 240;

pub struct CoverDesignThumbnailManager {
    workspace: PathBuf,
    thumbnailer: Arc<dyn DesignCraftThumbnailer>,
}

impl CoverDesignThumbnailManager {
    pub fn new(
        workspace: impl Into<PathBuf>,
        thumbnailer: Arc<dyn DesignCraftThumbnailer>,
    ) -> Self {
        Self {
            workspace: workspace.into(),
            thumbnailer,
        }
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.workspace.join(".iriebook/design-thumbnails")
    }

    /// Return the cached thumbnail, rendering it when absent.
    pub fn ensure(&self, name: &str, digest: &str) -> Result<PathBuf, IrieBookError> {
        let directory = self.cache_dir();
        fs::create_dir_all(&directory).map_err(|source| IrieBookError::FileWrite {
            path: directory.display().to_string(),
            source,
        })?;
        let cached = directory.join(format!("{name}-{digest}.png"));
        if cached.is_file() {
            return Ok(cached);
        }
        let design = CoverDesignLibrary::new(&self.workspace).path(name)?;
        self.thumbnailer
            .render_thumbnail(&design, &cached, THUMBNAIL_SIZE)?;
        if !cached.is_file() {
            return Err(IrieBookError::CoverDesign(format!(
                "thumbnail renderer did not write {}",
                cached.display()
            )));
        }
        Ok(cached)
    }
}

#[cfg(test)]
#[path = "cover_design_thumbnails_tests.rs"]
mod tests;
