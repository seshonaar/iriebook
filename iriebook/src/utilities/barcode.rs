//! Neutral ISBN barcode data shared by the encoder and the raster boundary.
//!
//! The engine decides the modules and text; resource access decides pixels and
//! fonts. `BarcodeTilePlan` is the one shared producer/consumer type, so the
//! volatile raster never depends on an engine.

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
