//! Neutral printed-edge plan values.
//!
//! The engine computes the three page sizes from the wrap geometry; the
//! DesignCraft adapter turns this plan into page-size, frame and export
//! commands. Nothing here performs I/O.

use crate::utilities::print_cover::{Bleed, mm_to_points};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// The three cut edges of the text block, in document order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrintedEdge {
    Top,
    Side,
    Bottom,
}

impl PrintedEdge {
    pub const ALL: [Self; 3] = [Self::Top, Self::Side, Self::Bottom];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Side => "side",
            Self::Bottom => "bottom",
        }
    }
}

/// One edge page: the exposed face plus the bleed around it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrintedEdgePage {
    pub edge: PrintedEdge,
    /// Exposed face width before bleed.
    pub width_mm: f64,
    /// Exposed face height before bleed.
    pub height_mm: f64,
    /// The printer bleed; it must be uniform across the four sides.
    pub bleed: Bleed,
}

impl PrintedEdgePage {
    pub fn media_width_mm(&self) -> f64 {
        self.width_mm + self.bleed.left_mm + self.bleed.right_mm
    }

    pub fn media_height_mm(&self) -> f64 {
        self.height_mm + self.bleed.top_mm + self.bleed.bottom_mm
    }

    /// The DesignCraft page size, excluding bleed.
    pub fn page_size_points(&self) -> (f64, f64) {
        (mm_to_points(self.width_mm), mm_to_points(self.height_mm))
    }

    /// The frame rectangle in DesignCraft page coordinates. The bleed sits
    /// outside the page, so the frame bounds are negative on the left/top.
    pub fn frame_bounds_points(&self) -> [f64; 4] {
        [
            mm_to_points(-self.bleed.left_mm),
            mm_to_points(-self.bleed.top_mm),
            mm_to_points(self.width_mm + self.bleed.right_mm),
            mm_to_points(self.height_mm + self.bleed.bottom_mm),
        ]
    }

    /// The exported MediaBox/BleedBox, with the page origin at the media corner.
    pub fn media_box_points(&self) -> [f64; 4] {
        [
            0.0,
            0.0,
            mm_to_points(self.media_width_mm()),
            mm_to_points(self.media_height_mm()),
        ]
    }

    /// The exported TrimBox, inset by the bleed.
    pub fn trim_box_points(&self) -> [f64; 4] {
        [
            mm_to_points(self.bleed.left_mm),
            mm_to_points(self.bleed.top_mm),
            mm_to_points(self.bleed.left_mm + self.width_mm),
            mm_to_points(self.bleed.top_mm + self.height_mm),
        ]
    }
}

/// The fixed top, side, bottom page plan.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintedEdgesPlan {
    pub pages: [PrintedEdgePage; 3],
}

impl PrintedEdgesPlan {
    pub fn page(&self, edge: PrintedEdge) -> &PrintedEdgePage {
        self.pages
            .iter()
            .find(|page| page.edge == edge)
            .expect("printed edges plan contains every edge")
    }

    /// The uniform bleed the document takes.
    pub fn bleed_mm(&self) -> f64 {
        self.pages[0].bleed.left_mm
    }
}

#[derive(Debug, Error, PartialEq)]
pub enum PrintedEdgesError {
    #[error("Printed edge width and height must be finite and greater than zero")]
    InvalidEdgeSize,
    #[error("Printed edge bleed must be finite and non-negative")]
    InvalidBleed,
    #[error("Printed edges need a uniform bleed; the renderer takes one bleed value")]
    NonUniformBleed,
}

/// Digests of the three staged edge pictures, in the plan's order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PrintedEdgeDigests {
    pub top_sha256: String,
    pub side_sha256: String,
    pub bottom_sha256: String,
}

impl PrintedEdgeDigests {
    pub fn all_present(&self) -> bool {
        !self.top_sha256.is_empty()
            && !self.side_sha256.is_empty()
            && !self.bottom_sha256.is_empty()
    }

    pub fn sha256(&self, edge: PrintedEdge) -> &str {
        match edge {
            PrintedEdge::Top => &self.top_sha256,
            PrintedEdge::Side => &self.side_sha256,
            PrintedEdge::Bottom => &self.bottom_sha256,
        }
    }
}
