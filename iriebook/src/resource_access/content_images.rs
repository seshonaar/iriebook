//! Book-local content image inventory under `<book folder>/images/`.
//!
//! This adapter owns filesystem discovery and header facts only. Reference policy and the
//! Google Docs directive belong to the engine and catalog layers.

use crate::resource_access::file;
use crate::utilities::error::IrieBookError;
use std::fs;
use std::path::{Path, PathBuf};

pub const CONTENT_IMAGES_FOLDER: &str = "images";

/// One regular file discovered under the book's `images/` folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentImageFile {
    /// Path relative to the book folder with `/` separators, e.g. `images/map.png`.
    pub relative_path: String,
    pub path: PathBuf,
    pub width_px: u32,
    pub height_px: u32,
    pub byte_size: u64,
    pub revision: String,
}

/// The book's content image folder.
pub fn folder(book_path: &Path) -> PathBuf {
    file::get_book_folder(book_path).join(CONTENT_IMAGES_FOLDER)
}

/// List regular files under the book's `images/` folder, recursively and sorted by path.
///
/// Hidden entries and symlinks are ignored. A missing folder is an empty catalog; a
/// non-directory `images` path is a storage error.
pub fn list(book_path: &Path) -> Result<Vec<ContentImageFile>, IrieBookError> {
    let root = folder(book_path);
    let metadata = match fs::symlink_metadata(&root) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(IrieBookError::FileRead {
                path: root.display().to_string(),
                source,
            });
        }
    };
    if !metadata.file_type().is_dir() {
        return Err(IrieBookError::ContentImage(format!(
            "images path is not a directory: {}",
            root.display()
        )));
    }

    let mut files = Vec::new();
    collect(&root, &root, &mut files)?;
    files.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
    Ok(files)
}

fn collect(
    root: &Path,
    directory: &Path,
    files: &mut Vec<ContentImageFile>,
) -> Result<(), IrieBookError> {
    let entries = fs::read_dir(directory).map_err(|source| IrieBookError::FileRead {
        path: directory.display().to_string(),
        source,
    })?;
    for entry in entries {
        let entry = entry.map_err(|source| IrieBookError::FileRead {
            path: directory.display().to_string(),
            source,
        })?;
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            continue;
        };
        if file_name.starts_with('.') {
            continue;
        }
        let file_type = entry
            .file_type()
            .map_err(|source| IrieBookError::FileRead {
                path: entry.path().display().to_string(),
                source,
            })?;
        let path = entry.path();
        if file_type.is_dir() {
            collect(root, &path, files)?;
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let relative = match path.strip_prefix(root) {
            Ok(relative) => relative,
            Err(_) => continue,
        };
        let relative_path = format!(
            "{CONTENT_IMAGES_FOLDER}/{}",
            relative.to_string_lossy().replace('\\', "/")
        );
        let Ok(metadata) = fs::metadata(&path) else {
            continue;
        };
        let (width_px, height_px) = image::image_dimensions(&path).unwrap_or((0, 0));
        let revision = metadata
            .modified()
            .ok()
            .and_then(|modified| {
                modified
                    .duration_since(std::time::UNIX_EPOCH)
                    .ok()
                    .map(|duration| duration.as_millis().to_string())
            })
            .unwrap_or_else(|| "0".to_string());
        files.push(ContentImageFile {
            relative_path,
            path,
            width_px,
            height_px,
            byte_size: metadata.len(),
            revision,
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "content_images_tests.rs"]
mod tests;
