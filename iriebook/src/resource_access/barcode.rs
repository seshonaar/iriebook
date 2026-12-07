//! Raster implementation for the ISBN barcode tile.
//!
//! This is the volatile boundary: the encoding and layout come from the engine,
//! while this module owns the font file, glyph rasteriser, and PNG output. The
//! embedded Liberation Sans face keeps the tile identical on every platform and
//! avoids a runtime font lookup.

use crate::engines::barcode::{Ean13Tile, GEOMETRY};
use crate::utilities::isbn::Isbn;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use image::{GrayImage, Luma};
use std::path::Path;
use thiserror::Error;

const FONT_BYTES: &[u8] = include_bytes!("../../resources/fonts/LiberationSans-Regular.ttf");

#[derive(Debug, Error)]
pub enum BarcodeRenderError {
    #[error("the embedded barcode font is invalid: {0}")]
    Font(String),
    #[error("could not write the ISBN barcode to {path}: {source}")]
    Write {
        path: String,
        #[source]
        source: image::ImageError,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Align {
    Center,
    Right,
}

/// Render the approved 60%-height EAN-13 tile for `isbn` to `output`.
pub fn render_isbn_barcode(isbn: &Isbn, output: &Path) -> Result<(), BarcodeRenderError> {
    let font = FontRef::try_from_slice(FONT_BYTES)
        .map_err(|error| BarcodeRenderError::Font(format!("{error:?}")))?;
    let tile = Ean13Tile::from_isbn(isbn);
    let mut image = GrayImage::from_pixel(GEOMETRY.width_px, GEOMETRY.height_px, Luma([255]));

    draw_bars(&mut image, &tile);
    draw_text(
        &mut image,
        &font,
        &tile.caption,
        GEOMETRY.width_px as f32 / 2.0,
        GEOMETRY.caption_baseline_px,
        GEOMETRY.caption_size_px,
        Align::Center,
    );
    draw_text(
        &mut image,
        &font,
        &tile.first_digit.to_string(),
        GEOMETRY.first_digit_right_x_px,
        GEOMETRY.digits_baseline_px,
        GEOMETRY.digits_size_px,
        Align::Right,
    );
    draw_text(
        &mut image,
        &font,
        &tile.left_digits,
        GEOMETRY.left_group_center_x_px,
        GEOMETRY.digits_baseline_px,
        GEOMETRY.digits_size_px,
        Align::Center,
    );
    draw_text(
        &mut image,
        &font,
        &tile.right_digits,
        GEOMETRY.right_group_center_x_px,
        GEOMETRY.digits_baseline_px,
        GEOMETRY.digits_size_px,
        Align::Center,
    );

    image
        .save(output)
        .map_err(|source| BarcodeRenderError::Write {
            path: output.display().to_string(),
            source,
        })
}

fn draw_bars(image: &mut GrayImage, tile: &Ean13Tile) {
    let module = GEOMETRY.module_px;
    for (index, black) in tile.modules.iter().enumerate() {
        if !*black {
            continue;
        }
        let height = if tile.guard_modules[index] {
            GEOMETRY.guard_height_px
        } else {
            GEOMETRY.bar_height_px
        };
        let x = GEOMETRY.left_pad_px + index as u32 * module;
        for px in x..x + module {
            for py in GEOMETRY.bar_top_px..GEOMETRY.bar_top_px + height {
                image.put_pixel(px, py, Luma([0]));
            }
        }
    }
}

fn draw_text(
    image: &mut GrayImage,
    font: &FontRef<'_>,
    text: &str,
    anchor_x: f32,
    baseline_y: f32,
    size_px: f32,
    align: Align,
) {
    let scaled = font.as_scaled(PxScale::from(size_px));
    let width: f32 = text
        .chars()
        .map(|ch| scaled.h_advance(font.glyph_id(ch)))
        .sum();
    let mut x = match align {
        Align::Center => anchor_x - width / 2.0,
        Align::Right => anchor_x - width,
    };

    for ch in text.chars() {
        let id = font.glyph_id(ch);
        let glyph = id.with_scale_and_position(PxScale::from(size_px), point(x, baseline_y));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|glyph_x, glyph_y, coverage| {
                let px = bounds.min.x as i32 + glyph_x as i32;
                let py = bounds.min.y as i32 + glyph_y as i32;
                if px < 0 || py < 0 || px >= image.width() as i32 || py >= image.height() as i32 {
                    return;
                }
                let pixel = image.get_pixel_mut(px as u32, py as u32);
                let value = pixel[0] as f32 * (1.0 - coverage.clamp(0.0, 1.0));
                pixel[0] = value.round() as u8;
            });
        }
        x += scaled.h_advance(id);
    }
}

#[cfg(test)]
#[path = "barcode_tests.rs"]
mod tests;
