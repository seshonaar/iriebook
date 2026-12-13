//! The three edge pictures: which files the book owns and how a render reads them.
//!
//! Edge artwork is book-level like the front and wrap pictures. All three are
//! required together; a partial set is not a smaller edge job, it is no edge job.

use crate::resource_access::cover_artwork::ArtworkSlot;
use crate::resource_access::file;
use crate::utilities::cover_storage::{
    COVER_EDGE_BOTTOM_ARTWORK_PATH, COVER_EDGE_SIDE_ARTWORK_PATH, COVER_EDGE_TOP_ARTWORK_PATH,
};
use crate::utilities::error::IrieBookError;
use crate::utilities::hash::sha256_hex_bytes;
use crate::utilities::printed_edges::{PrintedEdge, PrintedEdgeDigests};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EdgeArtwork {
    pub top: Option<PathBuf>,
    pub side: Option<PathBuf>,
    pub bottom: Option<PathBuf>,
}

impl EdgeArtwork {
    pub fn all_present(&self) -> bool {
        self.top.is_some() && self.side.is_some() && self.bottom.is_some()
    }

    pub fn path(&self, edge: PrintedEdge) -> Option<&Path> {
        match edge {
            PrintedEdge::Top => self.top.as_deref(),
            PrintedEdge::Side => self.side.as_deref(),
            PrintedEdge::Bottom => self.bottom.as_deref(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedEdgeArtwork {
    pub top: PathBuf,
    pub side: PathBuf,
    pub bottom: PathBuf,
    pub digests: PrintedEdgeDigests,
}

impl StagedEdgeArtwork {
    pub fn path(&self, edge: PrintedEdge) -> &Path {
        match edge {
            PrintedEdge::Top => &self.top,
            PrintedEdge::Side => &self.side,
            PrintedEdge::Bottom => &self.bottom,
        }
    }
}

pub const fn slot(edge: PrintedEdge) -> ArtworkSlot {
    match edge {
        PrintedEdge::Top => ArtworkSlot::EdgeTop,
        PrintedEdge::Side => ArtworkSlot::EdgeSide,
        PrintedEdge::Bottom => ArtworkSlot::EdgeBottom,
    }
}

pub const fn file_name(edge: PrintedEdge) -> &'static str {
    match edge {
        PrintedEdge::Top => COVER_EDGE_TOP_ARTWORK_PATH,
        PrintedEdge::Side => COVER_EDGE_SIDE_ARTWORK_PATH,
        PrintedEdge::Bottom => COVER_EDGE_BOTTOM_ARTWORK_PATH,
    }
}

/// Resolve the book's three edge pictures without ancestor lookup or guesswork.
pub fn resolve(book_path: &Path) -> EdgeArtwork {
    let root = file::get_book_folder(book_path);
    let pick = |edge| {
        let path = root.join(file_name(edge));
        path.is_file().then_some(path)
    };
    EdgeArtwork {
        top: pick(PrintedEdge::Top),
        side: pick(PrintedEdge::Side),
        bottom: pick(PrintedEdge::Bottom),
    }
}

/// Digests of the edge pictures as they are now. Missing pictures are empty.
pub fn digests(book_path: &Path) -> PrintedEdgeDigests {
    let artwork = resolve(book_path);
    let hash = |path: Option<&Path>| {
        path.and_then(|path| fs::read(path).ok())
            .map(|bytes| sha256_hex_bytes(&bytes))
            .unwrap_or_default()
    };
    PrintedEdgeDigests {
        top_sha256: hash(artwork.top.as_deref()),
        side_sha256: hash(artwork.side.as_deref()),
        bottom_sha256: hash(artwork.bottom.as_deref()),
    }
}

/// Stage all three pictures into `directory`, or return `None` when the set is
/// incomplete. The digests belong to the staged bytes.
pub fn stage(
    book_path: &Path,
    directory: &Path,
) -> Result<Option<StagedEdgeArtwork>, IrieBookError> {
    let artwork = resolve(book_path);
    if !artwork.all_present() {
        return Ok(None);
    }
    fs::create_dir_all(directory).map_err(|source| IrieBookError::FileWrite {
        path: directory.display().to_string(),
        source,
    })?;
    let (top, top_sha256) = stage_one(artwork.top.as_deref(), directory, "edge-top.jpg")?;
    let (side, side_sha256) = stage_one(artwork.side.as_deref(), directory, "edge-side.jpg")?;
    let (bottom, bottom_sha256) =
        stage_one(artwork.bottom.as_deref(), directory, "edge-bottom.jpg")?;
    Ok(Some(StagedEdgeArtwork {
        top,
        side,
        bottom,
        digests: PrintedEdgeDigests {
            top_sha256,
            side_sha256,
            bottom_sha256,
        },
    }))
}

fn stage_one(
    source: Option<&Path>,
    directory: &Path,
    name: &str,
) -> Result<(PathBuf, String), IrieBookError> {
    let source = source.expect("all three edge pictures are present");
    let bytes = fs::read(source).map_err(|error| IrieBookError::FileRead {
        path: source.display().to_string(),
        source: error,
    })?;
    let destination = directory.join(name);
    fs::write(&destination, &bytes).map_err(|source| IrieBookError::FileWrite {
        path: destination.display().to_string(),
        source,
    })?;
    Ok((destination, sha256_hex_bytes(&bytes)))
}

#[cfg(test)]
#[path = "edge_artwork_tests.rs"]
mod tests;
