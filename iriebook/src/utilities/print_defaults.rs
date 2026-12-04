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
/// Publisher cover PDFs for 343 and 447 pages resolve to 23.9 mm and 30.8 mm
/// spines: 0.1334 mm leaf caliper plus a 1 mm allowance. Draft2Digital keeps
/// the lighter generic 0.1/0.5 pair until its own sample is available.
const BOOKBITE_LEAF_CALIPER_MM: f64 = 0.1334;
const BOOKBITE_SPINE_ALLOWANCE_MM: f64 = 1.0;
const DRAFT2DIGITAL_LEAF_CALIPER_MM: f64 = 0.1;
const DRAFT2DIGITAL_SPINE_ALLOWANCE_MM: f64 = 0.5;

fn spine_defaults(profile: PdfPageProfile) -> (f64, f64) {
    match profile {
        PdfPageProfile::Draft2Digital => (
            DRAFT2DIGITAL_LEAF_CALIPER_MM,
            DRAFT2DIGITAL_SPINE_ALLOWANCE_MM,
        ),
        PdfPageProfile::Bookbite => (BOOKBITE_LEAF_CALIPER_MM, BOOKBITE_SPINE_ALLOWANCE_MM),
    }
}

/// Build the starting setup for a print profile.
///
/// `page_count` comes from the profile's generated interior PDF when it
/// exists; without it the spine uses a placeholder count that the operator
/// must replace before saving.
pub fn for_profile(profile: PdfPageProfile, page_count: Option<u32>) -> CoverPrintSetup {
    let (leaf_caliper_mm, allowance_mm) = spine_defaults(profile);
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
            leaf_caliper_mm,
            allowance_mm,
        },
        use_front_artwork_on_wrap: false,
    }
}

#[cfg(test)]
#[path = "print_defaults_tests.rs"]
mod tests;
