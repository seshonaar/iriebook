//! Neutral ISBN barcode data shared by the encoder and the raster boundary.
//!
//! The engine decides the modules and text; resource access decides pixels and
//! fonts. These types keep that dependency pointing at stable utilities rather
//! than making resource access depend on an engine.

/// Approved lab geometry: 920 x 480 px at 576 dpi is 40.57 x 21.17 mm, the
/// starter's 115 x 60 pt slot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarcodeGeometry {
    pub width_px: u32,
    pub height_px: u32,
    pub module_px: u32,
    pub left_pad_px: u32,
    pub bar_top_px: u32,
    pub bar_height_px: u32,
    pub guard_height_px: u32,
    pub caption_baseline_px: f32,
    pub caption_size_px: f32,
    pub digits_baseline_px: f32,
    pub digits_size_px: f32,
    pub first_digit_right_x_px: f32,
    pub left_group_center_x_px: f32,
    pub right_group_center_x_px: f32,
}

pub const ISBN_BARCODE_GEOMETRY: BarcodeGeometry = BarcodeGeometry {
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

/// What the renderer must draw: 113 modules including quiet zones, guard flags,
/// the caption, and the three human-readable digit groups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarcodeTilePlan {
    pub modules: Vec<bool>,
    pub guard_modules: Vec<bool>,
    pub first_digit: char,
    pub left_digits: String,
    pub right_digits: String,
    pub caption: String,
}
