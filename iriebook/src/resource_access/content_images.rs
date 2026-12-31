//! Book-local content image inventory under `<book folder>/images/` and the sparse
//! `content-images.yaml` layout manifest.
//!
//! This adapter owns filesystem discovery, safe path resolution, manifest file I/O, and
//! header facts only. Reference policy, layout validation, and the Google Docs directive
//! belong to the utilities and engine layers.

use crate::resource_access::atomic_write;
use crate::resource_access::file;
use crate::utilities::content_image_layout::{
    CONTENT_IMAGES_MANIFEST_FILE, ContentImageLayoutSettings, format_content_image_layout_manifest,
    parse_content_image_layout_manifest,
};
use crate::utilities::error::IrieBookError;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const CONTENT_IMAGES_FOLDER: &str = "images";
pub const IMPORT_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg"];

static COPY_COUNTER: AtomicU64 = AtomicU64::new(0);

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

/// Whether a selected source file carries one of the accepted content image extensions.
pub fn is_supported_import_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| {
            let extension = extension.to_ascii_lowercase();
            IMPORT_EXTENSIONS.contains(&extension.as_str())
        })
        .unwrap_or(false)
}

/// Extract the final file name of a selected source path.
pub fn source_file_name(path: &Path) -> Result<String, IrieBookError> {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_string)
        .ok_or_else(|| {
            IrieBookError::ContentImage(format!("Invalid image file name: {}", path.display()))
        })
}

/// Validate a single file-name component used in a book's `images/` folder.
pub fn validate_file_name(name: &str) -> Result<(), IrieBookError> {
    if name.trim().is_empty()
        || name == "."
        || name == ".."
        || name.starts_with('.')
        || name.contains('/')
        || name.contains('\\')
        || name.contains('\0')
        || name.chars().any(char::is_control)
    {
        return Err(IrieBookError::ContentImage(format!(
            "Invalid image file name: {name}"
        )));
    }
    Ok(())
}

/// Resolve a book-relative catalog path (`images/...`) to a safe path under `images/`.
pub fn resolve_relative(book_path: &Path, relative_path: &str) -> Result<PathBuf, IrieBookError> {
    let prefix = format!("{CONTENT_IMAGES_FOLDER}/");
    let Some(rest) = relative_path.strip_prefix(&prefix) else {
        return Err(IrieBookError::ContentImage(format!(
            "Content image path must be under {CONTENT_IMAGES_FOLDER}/: {relative_path}"
        )));
    };
    if rest.is_empty() {
        return Err(IrieBookError::ContentImage(format!(
            "Content image path is empty: {relative_path}"
        )));
    }
    let mut path = folder(book_path);
    for segment in rest.split('/') {
        validate_file_name(segment)?;
        let mut components = Path::new(segment).components();
        if !matches!(
            (components.next(), components.next()),
            (Some(Component::Normal(_)), None)
        ) {
            return Err(IrieBookError::ContentImage(format!(
                "Invalid content image path: {relative_path}"
            )));
        }
        path.push(segment);
    }
    Ok(path)
}

/// Create the book's `images/` folder when absent and verify it is a directory.
pub fn ensure_images_folder(book_path: &Path) -> Result<PathBuf, IrieBookError> {
    let root = folder(book_path);
    match fs::symlink_metadata(&root) {
        Ok(metadata) => {
            if !metadata.file_type().is_dir() {
                return Err(IrieBookError::ContentImage(format!(
                    "images path is not a directory: {}",
                    root.display()
                )));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(&root).map_err(|source| IrieBookError::FileWrite {
                path: root.display().to_string(),
                source,
            })?;
        }
        Err(source) => {
            return Err(IrieBookError::FileRead {
                path: root.display().to_string(),
                source,
            });
        }
    }
    Ok(root)
}

/// Whether any filesystem entry (file, directory, or symlink) exists at `path`.
pub fn path_exists(path: &Path) -> Result<bool, IrieBookError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(IrieBookError::FileRead {
            path: path.display().to_string(),
            source,
        }),
    }
}

/// Verify `path` exists as a regular non-symlink file.
pub fn require_regular_file(path: &Path, label: &str) -> Result<(), IrieBookError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_file() => Ok(()),
        Ok(_) => Err(IrieBookError::ContentImage(format!(
            "{label} is not a regular file: {}",
            path.display()
        ))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(
            IrieBookError::ContentImage(format!("{label} not found: {}", path.display())),
        ),
        Err(source) => Err(IrieBookError::FileRead {
            path: path.display().to_string(),
            source,
        }),
    }
}

/// Whether two existing paths resolve to the same file.
pub fn same_file(first: &Path, second: &Path) -> Result<bool, IrieBookError> {
    let first = fs::canonicalize(first).map_err(|source| IrieBookError::FileRead {
        path: first.display().to_string(),
        source,
    })?;
    let second = fs::canonicalize(second).map_err(|source| IrieBookError::FileRead {
        path: second.display().to_string(),
        source,
    })?;
    Ok(first == second)
}

/// Read the bytes of one content image or source image file.
pub fn read_contents(path: &Path) -> Result<Vec<u8>, IrieBookError> {
    fs::read(path).map_err(|source| IrieBookError::FileRead {
        path: path.display().to_string(),
        source,
    })
}

/// Atomically write content image bytes to `destination`, replacing any existing regular file.
pub fn write_contents(destination: &Path, bytes: &[u8]) -> Result<(), IrieBookError> {
    super::atomic_write::write(destination, bytes, None)
}

/// Copy `source` bytes to `destination`, replacing any existing regular file atomically.
pub fn copy_contents(source: &Path, destination: &Path) -> Result<(), IrieBookError> {
    let parent = destination.parent().ok_or_else(|| {
        IrieBookError::ContentImage(format!(
            "Cannot determine parent folder for content image: {}",
            destination.display()
        ))
    })?;
    fs::create_dir_all(parent).map_err(|error| IrieBookError::FileWrite {
        path: parent.display().to_string(),
        source: error,
    })?;
    let counter = COPY_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temporary = parent.join(format!(
        ".iriebook-content-image-{}-{counter}.tmp",
        std::process::id()
    ));
    if let Err(source_error) = fs::copy(source, &temporary) {
        let _ = fs::remove_file(&temporary);
        return Err(IrieBookError::FileWrite {
            path: destination.display().to_string(),
            source: source_error,
        });
    }
    if let Err(source_error) = fs::rename(&temporary, destination) {
        let _ = fs::remove_file(&temporary);
        return Err(IrieBookError::FileWrite {
            path: destination.display().to_string(),
            source: source_error,
        });
    }
    Ok(())
}

/// Rename one content image path to another path inside the same book folder.
pub fn rename_path(source: &Path, destination: &Path) -> Result<(), IrieBookError> {
    fs::rename(source, destination).map_err(|error| IrieBookError::FileWrite {
        path: destination.display().to_string(),
        source: error,
    })
}

/// Delete one content image file.
pub fn remove_path(path: &Path) -> Result<(), IrieBookError> {
    fs::remove_file(path).map_err(|error| IrieBookError::FileWrite {
        path: path.display().to_string(),
        source: error,
    })
}

/// Path of the book-local layout settings manifest.
pub fn manifest_path(book_path: &Path) -> PathBuf {
    file::get_book_folder(book_path).join(CONTENT_IMAGES_MANIFEST_FILE)
}

/// Read the book's sparse content-image layout manifest.
///
/// A missing file is an empty manifest. `book_path` is used only to validate
/// that entry keys stay under `images/`.
pub fn load_layout_manifest(
    book_path: &Path,
) -> Result<BTreeMap<String, ContentImageLayoutSettings>, IrieBookError> {
    let path = manifest_path(book_path);
    let text = match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_file() => {
            fs::read_to_string(&path).map_err(|source| IrieBookError::FileRead {
                path: path.display().to_string(),
                source,
            })?
        }
        Ok(_) => {
            return Err(IrieBookError::ContentImage(format!(
                "Content images manifest is not a regular file: {}",
                path.display()
            )));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(BTreeMap::new());
        }
        Err(source) => {
            return Err(IrieBookError::FileRead {
                path: path.display().to_string(),
                source,
            });
        }
    };
    let entries =
        parse_content_image_layout_manifest(&text).map_err(IrieBookError::ContentImage)?;
    for relative_path in entries.keys() {
        resolve_relative(book_path, relative_path).map_err(|error| {
            IrieBookError::ContentImage(format!(
                "Invalid content-images manifest image path '{relative_path}': {error}"
            ))
        })?;
    }
    Ok(entries)
}

/// Atomically replace the book's sparse content-image layout manifest.
///
/// An empty manifest removes `content-images.yaml`; a missing file is already
/// empty. Entries are validated before writing.
pub fn save_layout_manifest(
    book_path: &Path,
    entries: &BTreeMap<String, ContentImageLayoutSettings>,
) -> Result<(), IrieBookError> {
    let path = manifest_path(book_path);
    if entries.is_empty() {
        return remove_manifest_file(&path);
    }
    for relative_path in entries.keys() {
        resolve_relative(book_path, relative_path).map_err(|error| {
            IrieBookError::ContentImage(format!(
                "Invalid content-images manifest image path '{relative_path}': {error}"
            ))
        })?;
    }
    let text =
        format_content_image_layout_manifest(entries).map_err(IrieBookError::ContentImage)?;
    let guard = |candidate: &Path| ensure_manifest_target(candidate);
    atomic_write::write(&path, text.as_bytes(), Some(&guard))
}

fn ensure_manifest_target(path: &Path) -> Result<(), IrieBookError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_file() => Ok(()),
        Ok(_) => Err(IrieBookError::ContentImage(format!(
            "Content images manifest is not a regular file: {}",
            path.display()
        ))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(IrieBookError::FileRead {
            path: path.display().to_string(),
            source,
        }),
    }
}

fn remove_manifest_file(path: &Path) -> Result<(), IrieBookError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_file() => {
            fs::remove_file(path).map_err(|source| IrieBookError::FileWrite {
                path: path.display().to_string(),
                source,
            })
        }
        Ok(_) => Err(IrieBookError::ContentImage(format!(
            "Content images manifest is not a regular file: {}",
            path.display()
        ))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(IrieBookError::FileRead {
            path: path.display().to_string(),
            source,
        }),
    }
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
