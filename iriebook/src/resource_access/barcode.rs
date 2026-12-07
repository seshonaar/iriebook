//! Raster implementation for the ISBN barcode tile.
//!
//! This is the volatile boundary: the engine supplies the neutral module and
//! caption plan, while this module owns the font file, pixel geometry, glyph
//! rasteriser, and PNG output. The embedded Liberation Sans face keeps the tile
//! identical on every platform and avoids a runtime font lookup.

use crate::utilities::barcode::BarcodeTilePlan;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use image::{GrayImage, Luma};
use std::path::Path;
use thiserror::Error;

const FONT_BYTES: &[u8] = include_bytes!("../../resources/fonts/LiberationSans-Regular.ttf");

/// Pixel and font metrics tuned to the embedded Liberation Sans face. These
/// belong beside the font, not in the stable barcode plan.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BarcodeGeometry {
    width_px: u32,
    height_px: u32,
    module_px: u32,
    left_pad_px: u32,
    bar_top_px: u32,
    bar_height_px: u32,
    guard_height_px: u32,
    caption_baseline_px: f32,
    caption_size_px: f32,
    digits_baseline_px: f32,
    digits_size_px: f32,
    first_digit_right_x_px: f32,
    left_group_center_x_px: f32,
    right_group_center_x_px: f32,
}

/// 920 x 480 px at 576 dpi is 40.57 x 21.17 mm, the starter's 115 x 60 pt slot.
const GEOMETRY: BarcodeGeometry = BarcodeGeometry {
    width_px: 920,
    height_px: 480,
    module_px: 8,
    left_pad_px: 8,
    bar_top_px: 72,
    bar_height_px: 42 * 8,
    guard_height_px: 47 * 8,
    caption_baseline_px: 51.0,
    caption_size_px: 56.0,
    digits_baseline_px: 474.0,
    digits_size_px: 80.0,
    first_digit_right_x_px: 57.0,
    left_group_center_x_px: 288.0,
    right_group_center_x_px: 664.0,
};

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

/// Port for the volatile PNG boundary. The manager builds the neutral plan;
/// this port decides how it becomes pixels.
pub trait BarcodeRenderer: Send + Sync {
    fn render_tile(&self, tile: &BarcodeTilePlan, output: &Path) -> Result<(), BarcodeRenderError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct PngBarcodeRenderer;

impl BarcodeRenderer for PngBarcodeRenderer {
    fn render_tile(&self, tile: &BarcodeTilePlan, output: &Path) -> Result<(), BarcodeRenderError> {
        render_barcode_tile(tile, output)
    }
}

/// Render a neutral EAN-13 tile plan to `output`.
pub(crate) fn render_barcode_tile(
    tile: &BarcodeTilePlan,
    output: &Path,
) -> Result<(), BarcodeRenderError> {
    let font = FontRef::try_from_slice(FONT_BYTES)
        .map_err(|error| BarcodeRenderError::Font(format!("{error:?}")))?;
    let geometry = GEOMETRY;
    let mut image = GrayImage::from_pixel(geometry.width_px, geometry.height_px, Luma([255]));

    draw_bars(&mut image, tile);
    draw_text(
        &mut image,
        &font,
        &tile.caption,
        geometry.width_px as f32 / 2.0,
        geometry.caption_baseline_px,
        geometry.caption_size_px,
        Align::Center,
    );
    draw_text(
        &mut image,
        &font,
        &tile.first_digit.to_string(),
        geometry.first_digit_right_x_px,
        geometry.digits_baseline_px,
        geometry.digits_size_px,
        Align::Right,
    );
    draw_text(
        &mut image,
        &font,
        &tile.left_digits,
        geometry.left_group_center_x_px,
        geometry.digits_baseline_px,
        geometry.digits_size_px,
        Align::Center,
    );
    draw_text(
        &mut image,
        &font,
        &tile.right_digits,
        geometry.right_group_center_x_px,
        geometry.digits_baseline_px,
        geometry.digits_size_px,
        Align::Center,
    );

    image
        .save(output)
        .map_err(|source| BarcodeRenderError::Write {
            path: output.display().to_string(),
            source,
        })
}

fn draw_bars(image: &mut GrayImage, tile: &BarcodeTilePlan) {
    let geometry = GEOMETRY;
    let module = geometry.module_px;
    for (index, black) in tile.modules.iter().enumerate() {
        if !*black {
            continue;
        }
        let height = if tile.guard_modules[index] {
            geometry.guard_height_px
        } else {
            geometry.bar_height_px
        };
        let x = geometry.left_pad_px + index as u32 * module;
        for px in x..x + module {
            for py in geometry.bar_top_px..geometry.bar_top_px + height {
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
