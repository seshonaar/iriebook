//! Industry-standard starting values for a paperback wrap.
//!
//! These are starting points, not printer guarantees: every field stays
//! editable. Bleed follows the profile's own standard where it has one, so a
//! Draft2Digital wrap keeps its 0.125 in bleed while Bookbite uses the common
//! European 3 mm.

use crate::utilities::cover_storage::CoverPrintSetup;
use crate::utilities::print_cover::{Bleed, PaperbackBinding, SpineWidth};
use crate::utilities::types::PdfPageProfile;

// Paper, cover stock, and finish are provenance-only strings. They do not
// drive geometry, so the form no longer asks for them and defaults stay empty.
pub const FOLD_SAFETY_MM: f64 = 2.5;
pub const MINIMUM_SPINE_LETTERING_MM: f64 = 6.0;
/// A 70 gsm leaf is about 0.1 mm before compression.
pub const LEAF_CALIPER_MM: f64 = 0.1;
pub const SPINE_ALLOWANCE_MM: f64 = 0.5;

/// Build the starting setup for a print profile.
///
/// `page_count` comes from the profile's generated interior PDF when it
/// exists; without it the spine uses a placeholder count that the operator
/// must replace before saving.
pub fn for_profile(profile: PdfPageProfile, page_count: Option<u32>) -> CoverPrintSetup {
    CoverPrintSetup {
        binding: PaperbackBinding::PerfectBound,
        printer: profile.label().to_string(),
        interior_paper: String::new(),
        cover_stock: String::new(),
        cover_finish: String::new(),
        trim_mm: profile.trim_mm(),
        bleed_mm: Bleed::all(profile.default_bleed_mm()),
        fold_safety_mm: FOLD_SAFETY_MM,
        minimum_spine_lettering_mm: MINIMUM_SPINE_LETTERING_MM,
        spine: SpineWidth::LeafCaliper {
            page_count: page_count.filter(|count| *count > 0).unwrap_or(1),
            leaf_caliper_mm: LEAF_CALIPER_MM,
            allowance_mm: SPINE_ALLOWANCE_MM,
        },
    }
}

#[cfg(test)]
#[path = "print_defaults_tests.rs"]
mod tests;
