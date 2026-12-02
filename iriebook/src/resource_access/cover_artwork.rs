//! Raw cover artwork: which pictures the book owns and how a render reads them.
//!
//! `cover-art.jpg` is the raw front; `cover.jpg` is the effective ebook cover and
//! the fallback for books that never had a separate raw front. `cover-wrap.jpg`
//! is the raw full picture with no spine trace. Rendering stages copies so the
//! hash recorded for freshness belongs to the bytes the renderer reads.

use crate::resource_access::file;
use crate::utilities::cover_storage::{
    COVER_EFFECTIVE_PATH, COVER_FRONT_ARTWORK_PATH, COVER_WRAP_ARTWORK_PATH,
};
use crate::utilities::error::IrieBookError;
use crate::utilities::hash::sha256_hex_bytes;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CoverArtwork {
    pub front: Option<PathBuf>,
    pub wrap: Option<PathBuf>,
}

impl CoverArtwork {
    pub fn is_empty(&self) -> bool {
        self.front.is_none() && self.wrap.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedArtwork {
    pub front: Option<PathBuf>,
    pub wrap: Option<PathBuf>,
    pub front_sha256: String,
    pub wrap_sha256: String,
}

/// Resolve the book's raw pictures. No ancestor lookup, no guesswork.
pub fn resolve(book_path: &Path) -> CoverArtwork {
    let root = file::get_book_folder(book_path);
    let pick = |name: &str| {
        let path = root.join(name);
        path.is_file().then_some(path)
    };
    CoverArtwork {
        front: pick(COVER_FRONT_ARTWORK_PATH).or_else(|| pick(COVER_EFFECTIVE_PATH)),
        wrap: pick(COVER_WRAP_ARTWORK_PATH),
    }
}

/// Digests of the raw pictures as they are now, without staging.
pub fn digests(book_path: &Path) -> (String, String) {
    let hash = |path: &Option<PathBuf>| {
        path.as_ref()
            .and_then(|path| fs::read(path).ok())
            .map(|bytes| sha256_hex_bytes(&bytes))
            .unwrap_or_default()
    };
    let artwork = resolve(book_path);
    (hash(&artwork.front), hash(&artwork.wrap))
}

/// Copy the raw pictures into `directory` and hash those same bytes.
pub fn stage(book_path: &Path, directory: &Path) -> Result<StagedArtwork, IrieBookError> {
    let artwork = resolve(book_path);
    if artwork.is_empty() {
        return Err(IrieBookError::CoverArtwork(format!(
            "the book has no cover artwork; add {COVER_FRONT_ARTWORK_PATH} or {COVER_WRAP_ARTWORK_PATH}"
        )));
    }
    fs::create_dir_all(directory).map_err(|source| IrieBookError::FileWrite {
        path: directory.display().to_string(),
        source,
    })?;
    let front = stage_one(artwork.front.as_deref(), directory, "front.jpg")?;
    let wrap = stage_one(artwork.wrap.as_deref(), directory, "wrap.jpg")?;
    Ok(StagedArtwork {
        front: front.as_ref().map(|(path, _)| path.clone()),
        wrap: wrap.as_ref().map(|(path, _)| path.clone()),
        front_sha256: front.map(|(_, sha256)| sha256).unwrap_or_default(),
        wrap_sha256: wrap.map(|(_, sha256)| sha256).unwrap_or_default(),
    })
}

fn stage_one(
    source: Option<&Path>,
    directory: &Path,
    name: &str,
) -> Result<Option<(PathBuf, String)>, IrieBookError> {
    let Some(source) = source else {
        return Ok(None);
    };
    let bytes = fs::read(source).map_err(|error| IrieBookError::FileRead {
        path: source.display().to_string(),
        source: error,
    })?;
    let destination = directory.join(name);
    fs::write(&destination, &bytes).map_err(|source| IrieBookError::FileWrite {
        path: destination.display().to_string(),
        source,
    })?;
    Ok(Some((destination, sha256_hex_bytes(&bytes))))
}

#[cfg(test)]
#[path = "cover_artwork_tests.rs"]
mod tests;
