//! Bundled DesignCraft cover starter and the settings that match its layout.
//!
//! The bytes and the declared 6 × 9 in geometry change together. Keep them in
//! one place so a replacement asset cannot register a setup for the old trim.

use super::cover_storage::{COVER_TEMPLATE_PATH, CoverConfig, CoverPrintSetup, CoverTemplateRef};
use super::hash::sha256_hex_bytes;
use super::print_cover::{Bleed, PaperTrim, PaperbackBinding, SpineWidth};

const TEMPLATE_BYTES: &[u8] = include_bytes!("../../resources/cover-starter.designcraft");

pub fn template_bytes() -> &'static [u8] {
    TEMPLATE_BYTES
}

pub fn config() -> CoverConfig {
    CoverConfig::new(
        CoverTemplateRef {
            path: COVER_TEMPLATE_PATH.to_string(),
            sha256: sha256_hex_bytes(TEMPLATE_BYTES),
        },
        CoverPrintSetup {
            binding: PaperbackBinding::PerfectBound,
            printer: String::new(),
            interior_paper: String::new(),
            cover_stock: String::new(),
            cover_finish: String::new(),
            trim_mm: PaperTrim {
                width_mm: 152.4,
                height_mm: 228.6,
            },
            bleed_mm: Bleed::all(3.175),
            fold_safety_mm: 0.0,
            minimum_spine_lettering_mm: 0.0,
            spine: SpineWidth::Direct { width_mm: 19.05 },
        },
    )
}

#[cfg(test)]
#[path = "cover_starter_tests.rs"]
mod tests;
