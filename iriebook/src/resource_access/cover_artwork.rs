//! Raw cover artwork: which pictures the book owns and how a render reads them.
//!
//! `cover-art.jpg` is the raw front; `cover.jpg` is the effective ebook cover and
//! the fallback for books that never had a separate raw front. `cover-wrap.jpg`
//! is the raw full picture with no spine trace. Rendering stages copies so the
//! hash recorded for freshness belongs to the bytes the renderer reads.

use crate::resource_access::file;
use crate::utilities::cover_storage::{
    COVER_EDGE_BOTTOM_ARTWORK_PATH, COVER_EDGE_SIDE_ARTWORK_PATH, COVER_EDGE_TOP_ARTWORK_PATH,
    COVER_EFFECTIVE_PATH, COVER_FRONT_ARTWORK_PATH, COVER_WRAP_ARTWORK_PATH,
};
use crate::utilities::error::IrieBookError;
use crate::utilities::hash::sha256_hex_bytes;
use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, Rgb, RgbImage};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

/// The pictures a book owns and the canonical file each one occupies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtworkSlot {
    Front,
    Wrap,
    EdgeTop,
    EdgeSide,
    EdgeBottom,
}

impl ArtworkSlot {
    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Front => COVER_FRONT_ARTWORK_PATH,
            Self::Wrap => COVER_WRAP_ARTWORK_PATH,
            Self::EdgeTop => COVER_EDGE_TOP_ARTWORK_PATH,
            Self::EdgeSide => COVER_EDGE_SIDE_ARTWORK_PATH,
            Self::EdgeBottom => COVER_EDGE_BOTTOM_ARTWORK_PATH,
        }
    }
}

/// Where the front picture came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtworkOrigin {
    /// `cover-art.jpg`, the dedicated raw front.
    Raw,
    /// `cover.jpg`, the effective cover standing in for a missing raw front.
    EffectiveFallback,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtworkRef {
    pub path: PathBuf,
    pub origin: ArtworkOrigin,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CoverArtwork {
    pub front: Option<ArtworkRef>,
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
    let front = pick(COVER_FRONT_ARTWORK_PATH)
        .map(|path| ArtworkRef {
            path,
            origin: ArtworkOrigin::Raw,
        })
        .or_else(|| {
            pick(COVER_EFFECTIVE_PATH).map(|path| ArtworkRef {
                path,
                origin: ArtworkOrigin::EffectiveFallback,
            })
        });
    CoverArtwork {
        front,
        wrap: pick(COVER_WRAP_ARTWORK_PATH),
    }
}

/// Digests of the raw pictures as they are now, without staging.
pub fn digests(book_path: &Path) -> (String, String) {
    let artwork = resolve(book_path);
    (
        hash_optional(artwork.front.as_ref().map(|front| front.path.as_path())),
        hash_optional(artwork.wrap.as_deref()),
    )
}

/// The picture paths a wrap render receives. A full wrap picture is complete on
/// its own; the front picture joins it only when the operator opts in. A book
/// without a wrap picture still uses its front picture for the front panel.
pub fn wrap_pictures<'a>(
    use_front_artwork_on_wrap: bool,
    front: Option<&'a PathBuf>,
    wrap: Option<&'a PathBuf>,
) -> (Option<&'a PathBuf>, Option<&'a PathBuf>) {
    let front = if use_front_artwork_on_wrap || wrap.is_none() {
        front
    } else {
        None
    };
    (front, wrap)
}

/// Digests of the pictures the wrap render will actually read. An unused front
/// picture has an empty digest, so editing it does not mark a full-only wrap
/// out of date.
pub fn wrap_digests(book_path: &Path, use_front_artwork_on_wrap: bool) -> (String, String) {
    let artwork = resolve(book_path);
    let (front, wrap) = wrap_pictures(
        use_front_artwork_on_wrap,
        artwork.front.as_ref().map(|front| &front.path),
        artwork.wrap.as_ref(),
    );
    (
        hash_optional(front.map(PathBuf::as_path)),
        hash_optional(wrap.map(PathBuf::as_path)),
    )
}

fn hash_optional(path: Option<&Path>) -> String {
    path.and_then(|path| fs::read(path).ok())
        .map(|bytes| sha256_hex_bytes(&bytes))
        .unwrap_or_default()
}

/// Header facts about a picture, without decoding its pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtworkFile {
    pub width_px: u32,
    pub height_px: u32,
    pub byte_size: u64,
}

pub fn describe(path: &Path) -> Option<ArtworkFile> {
    let byte_size = fs::metadata(path).ok()?.len();
    // A file whose header cannot be read is still present; report zero
    // dimensions so the panel can offer to replace it.
    let (width_px, height_px) = image::image_dimensions(path).unwrap_or((0, 0));
    Some(ArtworkFile {
        width_px,
        height_px,
        byte_size,
    })
}

/// Install a chosen picture as the book's raw front or wrap.
///
/// The picture is decoded and re-encoded as JPEG so the canonical `.jpg` name
/// always matches the bytes. The caller's file is left untouched.
pub fn install(book_path: &Path, slot: ArtworkSlot, source: &Path) -> Result<(), IrieBookError> {
    let bytes = jpeg_bytes(source)?;
    let root = file::get_book_folder(book_path);
    super::atomic_write::write(&root.join(slot.file_name()), &bytes, None)
}

/// Remove the book's raw picture for `slot`. The effective `cover.jpg` is never
/// touched, even when it is serving as the front fallback.
pub fn clear(book_path: &Path, slot: ArtworkSlot) -> Result<bool, IrieBookError> {
    let path = file::get_book_folder(book_path).join(slot.file_name());
    match fs::remove_file(&path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(IrieBookError::FileWrite {
            path: path.display().to_string(),
            source,
        }),
    }
}

fn jpeg_bytes(source: &Path) -> Result<Vec<u8>, IrieBookError> {
    let artwork_error = |message: String| IrieBookError::CoverArtwork(message);
    let reader = ImageReader::open(source)
        .map_err(|error| artwork_error(format!("cannot read {}: {error}", source.display())))?;
    let reader = reader
        .with_guessed_format()
        .map_err(|error| artwork_error(format!("cannot read {}: {error}", source.display())))?;
    let mut decoder = reader.into_decoder().map_err(|error| {
        artwork_error(format!(
            "{} is not a supported picture: {error}",
            source.display()
        ))
    })?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(|error| {
        artwork_error(format!(
            "{} is not a supported picture: {error}",
            source.display()
        ))
    })?;
    image.apply_orientation(orientation);

    let rgb = flatten_on_white(&image);
    let mut cursor = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut cursor, 92)
        .encode_image(&rgb)
        .map_err(|error| {
            artwork_error(format!(
                "cannot convert {} to JPEG: {error}",
                source.display()
            ))
        })?;
    Ok(cursor.into_inner())
}

fn flatten_on_white(image: &DynamicImage) -> RgbImage {
    let rgba = image.to_rgba8();
    let mut rgb = RgbImage::new(rgba.width(), rgba.height());
    for (x, y, pixel) in rgba.enumerate_pixels() {
        let alpha = pixel[3] as u32;
        let blend = |channel: u8| ((channel as u32 * alpha + 255 * (255 - alpha)) / 255) as u8;
        rgb.put_pixel(
            x,
            y,
            Rgb([blend(pixel[0]), blend(pixel[1]), blend(pixel[2])]),
        );
    }
    rgb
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
    let front = stage_one(
        artwork.front.as_ref().map(|front| front.path.as_path()),
        directory,
        "front.jpg",
    )?;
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
