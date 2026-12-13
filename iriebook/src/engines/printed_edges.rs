//! Pure printed-edge geometry.
//!
//! The wrap engine already resolved the trim, bleed and block thickness. This
//! engine only turns those facts into the three edge pages, so the wrap and the
//! edge artwork can never disagree about the book.

use crate::utilities::print_cover::{LENGTH_TOLERANCE_MM, PaperbackWrapGeometry};
use crate::utilities::printed_edges::{
    PrintedEdge, PrintedEdgePage, PrintedEdgesError, PrintedEdgesPlan,
};

/// Build the top/side/bottom pages from a resolved wrap geometry.
///
/// The block thickness is the wrap spine width. Top and bottom are the trim
/// width by the thickness; the fore-edge is the thickness by the trim height,
/// so a portrait fore-edge picture keeps its natural orientation.
pub fn printed_edges_plan(
    geometry: &PaperbackWrapGeometry,
) -> Result<PrintedEdgesPlan, PrintedEdgesError> {
    validate_bleed(geometry)?;
    let thickness = geometry.spine_width_mm;
    let pages = [
        page(
            PrintedEdge::Top,
            geometry.trim.width_mm,
            thickness,
            geometry,
        )?,
        page(
            PrintedEdge::Side,
            thickness,
            geometry.trim.height_mm,
            geometry,
        )?,
        page(
            PrintedEdge::Bottom,
            geometry.trim.width_mm,
            thickness,
            geometry,
        )?,
    ];
    Ok(PrintedEdgesPlan { pages })
}

fn page(
    edge: PrintedEdge,
    width_mm: f64,
    height_mm: f64,
    geometry: &PaperbackWrapGeometry,
) -> Result<PrintedEdgePage, PrintedEdgesError> {
    if !width_mm.is_finite() || width_mm <= 0.0 || !height_mm.is_finite() || height_mm <= 0.0 {
        return Err(PrintedEdgesError::InvalidEdgeSize);
    }
    Ok(PrintedEdgePage {
        edge,
        width_mm,
        height_mm,
        bleed: geometry.bleed,
    })
}

fn validate_bleed(geometry: &PaperbackWrapGeometry) -> Result<(), PrintedEdgesError> {
    let bleed = geometry.bleed;
    for value in [bleed.top_mm, bleed.right_mm, bleed.bottom_mm, bleed.left_mm] {
        if !value.is_finite() || value < 0.0 {
            return Err(PrintedEdgesError::InvalidBleed);
        }
    }
    let reference = bleed.left_mm;
    let uniform = [bleed.top_mm, bleed.right_mm, bleed.bottom_mm]
        .into_iter()
        .all(|value| (value - reference).abs() <= LENGTH_TOLERANCE_MM);
    if !uniform {
        return Err(PrintedEdgesError::NonUniformBleed);
    }
    Ok(())
}

#[cfg(test)]
#[path = "printed_edges_tests.rs"]
mod tests;
