//! Neutral print-cover value types.

use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;

/// Points per millimetre at the PDF/PostScript convention of 72 points per inch.
pub const POINTS_PER_MM: f64 = 72.0 / 25.4;
/// Millimetres per point.
pub const MM_PER_POINT: f64 = 25.4 / 72.0;
/// Allowed rounding difference when comparing template measurements.
pub const LENGTH_TOLERANCE_MM: f64 = 0.25;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelRole {
    Back,
    Front,
    Spine,
    Background,
}

impl PanelRole {
    pub const ALL: [Self; 4] = [Self::Back, Self::Front, Self::Spine, Self::Background];

    pub fn name(self) -> &'static str {
        match self {
            Self::Back => "back",
            Self::Front => "front",
            Self::Spine => "spine",
            Self::Background => "background",
        }
    }
}

pub fn points_to_mm(points: f64) -> f64 {
    points * MM_PER_POINT
}

pub fn mm_to_points(millimetres: f64) -> f64 {
    millimetres * POINTS_PER_MM
}

/// The support panel bounds around already-fitted text, with the design's gap.
///
/// Rectangle arithmetic shared by the plan and the DesignCraft adapter. Keeping
/// it here avoids a resource-access dependency on the engine layer.
pub fn support_bounds_for(text_pt: [f64; 4], padding_pt: [f64; 4]) -> [f64; 4] {
    [
        text_pt[0] - padding_pt[0],
        text_pt[1] - padding_pt[1],
        text_pt[2] + padding_pt[2],
        text_pt[3] + padding_pt[3],
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PaperTrim {
    #[serde(rename = "width")]
    pub width_mm: f64,
    #[serde(rename = "height")]
    pub height_mm: f64,
}

/// Facts about the finished interior that constrain the wrap.
///
/// The first implementation takes the operator's final page count and the saved
/// trim; a PDF reader can supply the same typed facts later.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InteriorFacts {
    pub trim: PaperTrim,
    pub page_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Bleed {
    #[serde(rename = "top")]
    pub top_mm: f64,
    #[serde(rename = "right")]
    pub right_mm: f64,
    #[serde(rename = "bottom")]
    pub bottom_mm: f64,
    #[serde(rename = "left")]
    pub left_mm: f64,
}

impl Bleed {
    pub fn all(millimetres: f64) -> Self {
        Self {
            top_mm: millimetres,
            right_mm: millimetres,
            bottom_mm: millimetres,
            left_mm: millimetres,
        }
    }
}

/// A rectangle in page coordinates: x grows right, y grows down from the top-left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl PaperbackWrapGeometry {
    pub fn page_size_points(&self) -> (f64, f64) {
        (
            mm_to_points(self.page_width_mm),
            mm_to_points(self.page_height_mm),
        )
    }

    pub fn fold_guides_points(&self) -> [f64; 2] {
        [
            mm_to_points(self.fold_guides_x_mm[0]),
            mm_to_points(self.fold_guides_x_mm[1]),
        ]
    }

    /// `[left, top, right, bottom]` in points, ready for a PDF box or DesignCraft bounds.
    pub fn bleed_bounds_points(&self) -> [f64; 4] {
        [
            mm_to_points(self.bleed_bounds.left),
            mm_to_points(self.bleed_bounds.top),
            mm_to_points(self.bleed_bounds.right),
            mm_to_points(self.bleed_bounds.bottom),
        ]
    }
}

impl Rect {
    pub fn width(&self) -> f64 {
        self.right - self.left
    }

    pub fn height(&self) -> f64 {
        self.bottom - self.top
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectOverflow {
    pub left_mm: f64,
    pub top_mm: f64,
    pub right_mm: f64,
    pub bottom_mm: f64,
}

/// Binding geometry is not interchangeable. Hinges, turn-ins, and flaps need their own
/// calculations; this milestone only lays out a plain perfect-bound wrap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperbackBinding {
    PerfectBound,
    Hinged,
    TurnIn,
    Flap,
}

/// How the printer's spine width is obtained.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SpineWidth {
    /// The printer's guide already gives the finished spine width.
    #[serde(rename = "given")]
    Direct { width_mm: f64 },
    /// Printer-supplied thickness for one page, multiplied by the final page count.
    PerPage {
        page_count: u32,
        thickness_per_page_mm: f64,
        allowance_mm: f64,
    },
    /// A measured leaf caliper. It is halved before multiplying by the page count.
    LeafCaliper {
        page_count: u32,
        leaf_caliper_mm: f64,
        allowance_mm: f64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PaperbackWrapSpec {
    pub trim: PaperTrim,
    pub bleed: Bleed,
    /// Minimum clearance between a spine frame and either fold.
    pub fold_safety_mm: f64,
    /// Below this finished spine width the printer does not allow spine lettering.
    pub minimum_spine_lettering_mm: f64,
    pub binding: PaperbackBinding,
    pub spine: SpineWidth,
}

impl PaperbackWrapSpec {
    pub fn perfect_bound(trim: PaperTrim, spine: SpineWidth) -> Self {
        Self {
            trim,
            bleed: Bleed::default(),
            fold_safety_mm: 0.0,
            minimum_spine_lettering_mm: 0.0,
            binding: PaperbackBinding::PerfectBound,
            spine,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PaperbackWrapGeometry {
    pub trim: PaperTrim,
    pub bleed: Bleed,
    pub spine_width_mm: f64,
    /// DesignCraft page width: back trim + spine + front trim, without bleed.
    pub page_width_mm: f64,
    /// DesignCraft page height: the trim height, without bleed.
    pub page_height_mm: f64,
    pub media_width_mm: f64,
    pub media_height_mm: f64,
    /// The two vertical fold guides in page coordinates, left to right.
    pub fold_guides_x_mm: [f64; 2],
    pub back_panel: Rect,
    pub spine_panel: Rect,
    pub front_panel: Rect,
    /// The full-bleed background rectangle, including bleed outside the page.
    pub bleed_bounds: Rect,
    /// The spine panel with fold safety removed from both vertical folds.
    pub spine_safe_area: Rect,
    pub spine_lettering_allowed: bool,
    pub minimum_spine_lettering_mm: f64,
}

/// A crop rectangle in exported PNG pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// The template's authored baseline declaration: page size and the ordered
/// design/fold guides. This is validated against the fixed trim contract; it is
/// not the printer target geometry.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelShift {
    pub role: PanelRole,
    pub dx_pt: f64,
    pub dy_pt: f64,
    /// Neutral object ids the adapter must move for this role.
    pub target_ids: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GuideShift {
    pub index: usize,
    pub position_pt: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PanelFit {
    pub role: PanelRole,
    pub target_ids: Vec<u64>,
    pub from_pt: [f64; 4],
    pub to_pt: [f64; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct BlurbSupportFit {
    pub text_id: u64,
    pub support_id: u64,
    /// Authored gaps `[left, top, right, bottom]` in points.
    pub padding_pt: [f64; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct FrontArtworkFit {
    pub id: u64,
    pub from_pt: [f64; 4],
    pub to_pt: [f64; 4],
}

/// Absolute barcode placement against the final target trim. This runs after
/// the back-panel fit so the printed tile keeps its approved millimetres.
#[derive(Debug, Clone, PartialEq)]
pub struct BarcodeFit {
    pub id: u64,
    pub from_pt: [f64; 4],
    pub to_pt: [f64; 4],
}

/// Neutral target plan for the adapter to apply through named roles.
///
/// Application order is part of the contract: `shifts` first, then the
/// front-artwork resize carried by `front_artwork`, then `fits`, then the
/// absolute `barcode`, then the background resize and `guide_shifts`. The
/// renderer follows this order; the
/// safety check re-encodes it for the rectangles it inspects. The trim-change
/// branch clears shifts, so a shift and a fit never coexist today.
///
/// After those stages, `blurb_support` adds the support-panel stage: the
/// renderer fits the merged blurb text to its content, reads the fitted text
/// bounds, and places the support panel at `padding_pt` around them. Fitting the
/// merged text is the renderer's mechanism at this boundary because those
/// bounds only exist after the merge; the neutral requirement is "fit the merged
/// text, then keep the support gap". A future renderer should carry any
/// different fit requirement in `BlurbSupportFit` rather than inventing one.
#[derive(Debug, Clone, PartialEq)]
pub struct WrapTransformPlan {
    pub page_width_pt: f64,
    pub page_height_pt: f64,
    /// Printer-target bleed. DesignCraft takes one value for all four sides.
    pub bleed_pt: f64,
    pub shifts: Vec<PanelShift>,
    pub fits: Vec<PanelFit>,
    pub front_artwork: Option<FrontArtworkFit>,
    /// Absolute placement after all panel fits.
    pub barcode: Option<BarcodeFit>,
    /// The merged blurb keeps the design's authored support gap.
    pub blurb_support: Option<BlurbSupportFit>,
    pub guide_shifts: Vec<GuideShift>,
    pub background_id: u64,
    pub background_from_pt: [f64; 4],
    pub background_to_pt: [f64; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct TemplateBaseline {
    pub trim: PaperTrim,
    pub page_width_mm: f64,
    pub page_height_mm: f64,
    pub fold_guides_x_mm: [f64; 2],
    pub spine_width_mm: f64,
}

/// Read a template's baseline from its page size and ordered vertical fold guides.
///
/// The template page is trim-sized; bleed lives outside it. The two guides are the
/// back/spine and spine/front folds.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TemplateShift {
    pub page_width_delta_mm: f64,
    pub front_by_mm: f64,
    pub spine_by_mm: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpineFrame {
    pub name: String,
    pub rect: Rect,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpineFrameProblem {
    pub frame: String,
    pub kind: SpineFrameProblemKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SpineFrameProblemKind {
    OutsideSafeArea {
        overflow: RectOverflow,
    },
    LetteringBelowMinimum {
        spine_width_mm: f64,
        minimum_mm: f64,
    },
}

/// Check the template's spine frames against the calculated safe area.
///
/// Fold safety applies horizontally, at the two folds. Vertical bounds are the trim
/// edges. A printer that forbids lettering below a spine width gets one problem per
/// spine frame instead of a geometry-only warning.

#[derive(Debug, Clone, PartialEq, Error)]
pub enum PrintCoverError {
    #[error("Trim width and height must be finite and greater than zero")]
    InvalidTrim,
    #[error("Bleed must be four finite, non-negative measurements")]
    InvalidBleed,
    #[error("Fold safety must be finite and non-negative")]
    InvalidFoldSafety,
    #[error("Minimum spine lettering width must be finite and non-negative")]
    InvalidMinimumSpineLettering,
    #[error("Fold safety leaves no usable spine safe area")]
    FoldSafetyExceedsSpine,
    #[error(
        "Only perfect-bound paperback wraps are supported; hinges, turn-ins, and flaps need separate geometry"
    )]
    UnsupportedBinding,
    #[error("Spine width must be finite and greater than zero")]
    InvalidSpineWidth,
    #[error("Page count must be greater than zero")]
    InvalidPageCount,
    #[error("Thickness per page must be finite and greater than zero")]
    InvalidThickness,
    #[error("Leaf caliper must be finite and greater than zero")]
    InvalidCaliper,
    #[error("Spine allowance must be finite and non-negative")]
    InvalidAllowance,
    #[error("Template page width and height must be finite and greater than zero")]
    InvalidTemplatePage,
    #[error("A paperback wrap template needs one non-facing page; found {found} pages")]
    TemplatePageCount { found: u32 },
    #[error("A paperback wrap template cannot be a facing-page document")]
    TemplateFacingPages,
    #[error("Template is missing the named region or group {}", role.name())]
    TemplateMissingPanel { role: PanelRole },
    #[error("Template has no {} objects to move", role.name())]
    TransformTargetMissing { role: PanelRole },
    #[error("Selected {} object(s) have no stable object id", role.name())]
    TransformTargetMissingId { role: PanelRole },
    #[error("Selected {} object has no page-space bounds", role.name())]
    TransformTargetMissingBounds { role: PanelRole },
    #[error("Template image slot: {0}")]
    TemplateImageSlot(String),
    #[error("Template is missing required data field '{field}'")]
    TemplateMissingField { field: &'static str },
    #[error(
        "Template field {field} is used {uses} time(s); bind it on both the front and the spine"
    )]
    TemplateFieldPlacement { field: &'static str, uses: u32 },
    #[error("Template page height {found_mm:.2} mm does not match trim height {expected_mm:.2} mm")]
    TemplateHeight { expected_mm: f64, found_mm: f64 },
    #[error("Template {panel} panel is {found_mm:.2} mm; expected {expected_mm:.2} mm")]
    TemplatePanelWidth {
        panel: &'static str,
        expected_mm: f64,
        found_mm: f64,
    },
    #[error("Template needs exactly two vertical fold guides; found {found}")]
    TemplateFoldGuides { found: usize },
    #[error("Template fold guides must be ordered left to right")]
    TemplateFoldGuideOrder,
    #[error("Template fold guides must fall inside the page")]
    TemplateFoldGuideOutsidePage,
}

impl fmt::Display for PaperTrim {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:.2} × {:.2} mm", self.width_mm, self.height_mm)
    }
}
