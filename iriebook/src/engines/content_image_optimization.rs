//! Core content-image compression policy.
//!
//! The policy is pure and in-memory: it decides whether an existing content image should be
//! stored as JPEG, keeps its pixel dimensions untouched, preserves transparency as PNG, and
//! returns the file name whose extension matches the chosen encoding. Filesystem and
//! reference updates stay with the callers.

use crate::utilities::error::IrieBookError;
use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader};
use std::io::Cursor;

/// JPEG quality used for every re-encoded content image.
pub const CONTENT_IMAGE_JPEG_QUALITY: u8 = 85;

/// Stored encoding chosen by the content-image policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentImageFormat {
    Png,
    Jpeg,
}

/// Bytes and stored file name selected by the content-image policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptimizedContentImage {
    pub bytes: Vec<u8>,
    pub format: ContentImageFormat,
    pub file_name: String,
    /// Whether the returned bytes were re-encoded by the policy.
    pub reencoded: bool,
}

/// Decide and produce the stored encoding for one content image.
///
/// Opaque images are encoded as JPEG at quality 85 when that is smaller; transparent images
/// stay PNG. An image that is already JPEG is only re-encoded when the result is at least a
/// quarter smaller, so repeating optimization does not slowly degrade it. Pixel dimensions
/// are preserved and EXIF orientation is applied before encoding.
pub fn optimize_content_image(
    bytes: &[u8],
    file_name: &str,
) -> Result<OptimizedContentImage, IrieBookError> {
    input_format(file_name)?;
    let invalid = |detail: String| {
        IrieBookError::ContentImage(format!(
            "Cannot optimize content image '{file_name}': {detail}"
        ))
    };
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| invalid(format!("not a valid image: {error}")))?;
    let decoded_format = match reader.format() {
        Some(image::ImageFormat::Png) => ContentImageFormat::Png,
        Some(image::ImageFormat::Jpeg) => ContentImageFormat::Jpeg,
        other => {
            return Err(invalid(format!("unsupported decoded format: {other:?}")));
        }
    };
    let input_format = decoded_format;
    let mut decoder = reader
        .into_decoder()
        .map_err(|error| invalid(format!("not a valid image: {error}")))?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder)
        .map_err(|error| invalid(format!("not a valid image: {error}")))?;
    image.apply_orientation(orientation);

    let has_transparency =
        image.color().has_alpha() && image.to_rgba8().pixels().any(|pixel| pixel[3] != 255);
    if has_transparency {
        return Ok(kept_original(bytes, file_name, ContentImageFormat::Png));
    }

    let rgb = image.to_rgb8();
    let mut encoded = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut encoded, CONTENT_IMAGE_JPEG_QUALITY)
        .encode_image(&rgb)
        .map_err(|error| invalid(format!("cannot encode JPEG: {error}")))?;
    let jpeg_bytes = encoded.into_inner();
    let accept_jpeg = match input_format {
        ContentImageFormat::Png => jpeg_bytes.len() < bytes.len(),
        ContentImageFormat::Jpeg => {
            jpeg_bytes.len().saturating_mul(4) <= bytes.len().saturating_mul(3)
        }
    };
    if accept_jpeg {
        Ok(OptimizedContentImage {
            bytes: jpeg_bytes,
            format: ContentImageFormat::Jpeg,
            file_name: stored_file_name(file_name, ContentImageFormat::Jpeg),
            reencoded: true,
        })
    } else {
        Ok(kept_original(bytes, file_name, input_format))
    }
}

fn kept_original(
    bytes: &[u8],
    file_name: &str,
    format: ContentImageFormat,
) -> OptimizedContentImage {
    OptimizedContentImage {
        bytes: bytes.to_vec(),
        format,
        file_name: stored_file_name(file_name, format),
        reencoded: false,
    }
}

fn input_format(file_name: &str) -> Result<ContentImageFormat, IrieBookError> {
    let extension = file_name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "png" => Ok(ContentImageFormat::Png),
        "jpg" | "jpeg" => Ok(ContentImageFormat::Jpeg),
        _ => Err(IrieBookError::ContentImage(format!(
            "Unsupported content image format: {file_name}"
        ))),
    }
}

fn stored_file_name(file_name: &str, format: ContentImageFormat) -> String {
    let Some((stem, extension)) = file_name.rsplit_once('.') else {
        return file_name.to_string();
    };
    let lowercase = extension.to_ascii_lowercase();
    let matches = match format {
        ContentImageFormat::Png => lowercase == "png",
        ContentImageFormat::Jpeg => lowercase == "jpg" || lowercase == "jpeg",
    };
    if matches {
        return file_name.to_string();
    }
    match format {
        ContentImageFormat::Png => format!("{stem}.png"),
        ContentImageFormat::Jpeg => format!("{stem}.jpg"),
    }
}

#[cfg(test)]
#[path = "content_image_optimization_tests.rs"]
mod tests;
