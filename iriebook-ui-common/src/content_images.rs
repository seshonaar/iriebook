//! Read-only content image catalog for one book's `images/` folder.
//!
//! The catalog reports files, header facts, manuscript/satellite usage, and the core-owned
//! Google Docs directive for each image. Mutations are separate operations; this module
//! never writes to the book folder.

use crate::book_satellites::known_book_satellite_files;
use iriebook::engines::{default_content_image_reference_engine, format_content_image_directive};
use iriebook::resource_access::content_images as content_image_store;
use iriebook::resource_access::file;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ContentImageRow {
    /// Book-relative path with `/` separators, e.g. `images/map.png`.
    pub relative_path: String,
    /// Filesystem path used by presentation for thumbnails and zoom previews.
    pub path: String,
    pub width_px: u32,
    pub height_px: u32,
    pub byte_size: u32,
    pub revision: String,
    /// Whether the active manuscript or a book satellite references this image.
    pub used: bool,
    /// Core-owned Google Docs directive for placing this image in the manuscript.
    pub syntax: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ContentImagesState {
    pub images: Vec<ContentImageRow>,
}

/// Read the content image catalog for the book at `book_path`.
pub fn content_images_state(book_path: &Path) -> Result<ContentImagesState, String> {
    let files = content_image_store::list(book_path).map_err(|error| error.to_string())?;
    let used = referenced_targets(book_path)?;
    let images = files
        .into_iter()
        .map(|image| ContentImageRow {
            relative_path: image.relative_path.clone(),
            path: image.path.to_string_lossy().into_owned(),
            width_px: image.width_px,
            height_px: image.height_px,
            byte_size: image.byte_size.min(u32::MAX as u64) as u32,
            revision: image.revision,
            used: used.contains(&image.relative_path),
            syntax: format_content_image_directive(&image.relative_path),
        })
        .collect();
    Ok(ContentImagesState { images })
}

fn referenced_targets(book_path: &Path) -> Result<HashSet<String>, String> {
    let engine = default_content_image_reference_engine();
    let mut targets = HashSet::new();
    let manuscript = file::read_file(book_path).map_err(|error| error.to_string())?;
    targets.extend(
        engine
            .referenced_targets(&manuscript)
            .map_err(|error| error.to_string())?,
    );
    let book_folder = file::get_book_folder(book_path);
    for satellite in known_book_satellite_files() {
        let path = book_folder.join(&satellite.file_name);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(format!("Failed to inspect {}: {error}", path.display()));
            }
        };
        if !metadata.file_type().is_file() {
            continue;
        }
        let content = file::read_file(&path).map_err(|error| error.to_string())?;
        targets.extend(
            engine
                .referenced_targets(&content)
                .map_err(|error| error.to_string())?,
        );
    }
    Ok(targets)
}

#[cfg(test)]
#[path = "content_images_tests.rs"]
mod tests;
