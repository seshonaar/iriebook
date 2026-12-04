//! Generated cover artifacts: preview/export directories, front crops, and
//! atomic publication. This is resource access; the manager only sequences it.

use crate::resource_access::cover_store::{cover_root, ensure_cover_store, ensure_safe_under_book};
use crate::utilities::error::IrieBookError;
use crate::utilities::hash::sha256_hex_bytes;
use crate::utilities::print_cover::PixelRect;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

pub fn preview_dir(book_path: &Path) -> Result<PathBuf, IrieBookError> {
    prepare_dir(book_path, "previews")
}

pub fn export_dir(book_path: &Path) -> Result<PathBuf, IrieBookError> {
    prepare_dir(book_path, "exports")
}

pub fn profile_wrap_dir(
    book_path: &Path,
    profile: crate::utilities::types::PdfPageProfile,
    preview: bool,
) -> Result<PathBuf, IrieBookError> {
    let category = if preview { "previews" } else { "exports" };
    prepare_dir(book_path, &format!("{category}/{}", profile.path_key()))
}

fn prepare_dir(book_path: &Path, name: &str) -> Result<PathBuf, IrieBookError> {
    ensure_cover_store(book_path)?;
    let directory = cover_root(book_path).join(name);
    ensure_safe_under_book(book_path, &directory)?;
    fs::create_dir_all(&directory).map_err(|source| IrieBookError::FileWrite {
        path: directory.display().to_string(),
        source,
    })?;
    ensure_safe_under_book(book_path, &directory)?;
    Ok(directory)
}

/// Crop the already-rendered bleed PNG to the engine's front trim rectangle.
pub fn crop_front(source: &Path, destination: &Path, crop: PixelRect) -> Result<(), IrieBookError> {
    let image = image::open(source).map_err(|error| {
        IrieBookError::CoverStorage(format!(
            "front preview {} cannot be decoded: {error}",
            source.display()
        ))
    })?;
    let cropped = image.crop_imm(crop.x, crop.y, crop.width, crop.height);
    cropped.save(destination).map_err(|error| {
        IrieBookError::CoverStorage(format!(
            "front preview {} cannot be written: {error}",
            destination.display()
        ))
    })
}

/// A unique sibling path for an external renderer to write before publication.
pub fn temporary_sibling(book_path: &Path, destination: &Path) -> Result<PathBuf, IrieBookError> {
    let parent = destination.parent().ok_or_else(|| {
        IrieBookError::CoverStorage(format!(
            "cover artifact {} has no parent folder",
            destination.display()
        ))
    })?;
    ensure_safe_under_book(book_path, parent)?;
    let stem = destination
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("artifact");
    let extension = destination
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("tmp");
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    Ok(parent.join(format!(
        ".{stem}.tmp-{}-{nonce}.{extension}",
        std::process::id()
    )))
}

/// Publish a validated generated file atomically, preserving the previous one on failure.
pub fn publish_generated(
    book_path: &Path,
    temporary: &Path,
    destination: &Path,
) -> Result<(), IrieBookError> {
    ensure_safe_under_book(book_path, temporary)?;
    ensure_safe_under_book(book_path, destination)?;
    File::open(temporary)
        .and_then(|file| file.sync_all())
        .map_err(|source| IrieBookError::FileRead {
            path: temporary.display().to_string(),
            source,
        })?;
    fs::rename(temporary, destination).map_err(|source| IrieBookError::FileWrite {
        path: destination.display().to_string(),
        source,
    })?;
    #[cfg(unix)]
    if let Some(parent) = destination.parent() {
        File::open(parent)
            .and_then(|folder| folder.sync_all())
            .map_err(|source| IrieBookError::FileWrite {
                path: parent.display().to_string(),
                source,
            })?;
    }
    Ok(())
}

/// Discard a transient generated file; absence is not an error.
pub fn discard(path: &Path) {
    let _ = fs::remove_file(path);
}

/// SHA-256 of the preview bytes, used as the adoption identity.
pub fn preview_content_sha256(path: &Path) -> Result<String, IrieBookError> {
    let bytes = fs::read(path).map_err(|source| IrieBookError::FileRead {
        path: path.display().to_string(),
        source,
    })?;
    Ok(sha256_hex_bytes(&bytes))
}

/// Read the canonical preview once, verify its bytes against the approved SHA-256,
/// and return those bytes for the adoption write.
pub fn verified_front_preview_bytes(
    book_path: &Path,
    path: &Path,
    expected_sha256: &str,
) -> Result<Vec<u8>, IrieBookError> {
    let preview = verified_front_preview(book_path, path)?;
    let bytes = fs::read(&preview).map_err(|source| IrieBookError::FileRead {
        path: preview.display().to_string(),
        source,
    })?;
    if sha256_hex_bytes(&bytes) != expected_sha256 {
        return Err(IrieBookError::CoverStorage(
            "the approved preview changed; preview the front again".to_string(),
        ));
    }
    Ok(bytes)
}

/// Record which design, artwork, and metadata produced the stored front preview.
pub fn write_preview_record(
    book_path: &Path,
    design_sha256: &str,
    front_artwork_sha256: &str,
    metadata_sha256: &str,
) -> Result<(), IrieBookError> {
    let directory = preview_dir(book_path)?;
    let path = directory.join("front.json");
    let body = serde_json::json!({
        "design_sha256": design_sha256,
        "front_artwork_sha256": front_artwork_sha256,
        "metadata_sha256": metadata_sha256,
    })
    .to_string();
    fs::write(&path, body).map_err(|source| IrieBookError::FileWrite {
        path: path.display().to_string(),
        source,
    })
}

/// The design, artwork, and metadata digests recorded for the stored front
/// preview. `metadata_sha256` is absent in records written before the Cover tab
/// could edit custom variables; those previews are treated as stale.
pub fn preview_record(book_path: &Path) -> Option<(String, String, Option<String>)> {
    let path = cover_root(book_path).join("previews/front.json");
    let body = fs::read_to_string(path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&body).ok()?;
    let design = value.get("design_sha256")?.as_str()?.to_string();
    let artwork = value
        .get("front_artwork_sha256")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string();
    let metadata = value
        .get("metadata_sha256")
        .and_then(|value| value.as_str())
        .map(str::to_string);
    Some((design, artwork, metadata))
}

/// Millisecond revision of a preview artifact.
pub fn preview_revision(path: &Path) -> Result<String, IrieBookError> {
    let modified = fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .map_err(|source| IrieBookError::FileRead {
            path: path.display().to_string(),
            source,
        })?;
    let millis = modified
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| IrieBookError::CoverStorage(error.to_string()))?
        .as_millis();
    Ok(millis.to_string())
}

/// The most recent rendered front preview, verified like an explicit path.
pub fn latest_front_preview(book_path: &Path) -> Result<PathBuf, IrieBookError> {
    verified_front_preview(book_path, &cover_root(book_path).join("previews/front.png"))
}

/// Verify that an adoption request names a real PNG inside the book previews folder.
pub fn verified_front_preview(book_path: &Path, path: &Path) -> Result<PathBuf, IrieBookError> {
    ensure_safe_under_book(book_path, path)?;
    let previews = cover_root(book_path).join("previews");
    let canonical_previews = previews
        .canonicalize()
        .map_err(|source| IrieBookError::FileRead {
            path: previews.display().to_string(),
            source,
        })?;
    let canonical = path
        .canonicalize()
        .map_err(|source| IrieBookError::FileRead {
            path: path.display().to_string(),
            source,
        })?;
    if !canonical.starts_with(&canonical_previews) {
        return Err(IrieBookError::CoverStorage(format!(
            "front preview {} is outside the book previews folder",
            path.display()
        )));
    }
    let is_png = canonical
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
    if !canonical.is_file() || !is_png {
        return Err(IrieBookError::CoverStorage(format!(
            "front preview {} is not a PNG file",
            path.display()
        )));
    }
    Ok(canonical)
}
