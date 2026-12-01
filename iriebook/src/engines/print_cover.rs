//! Pure paperback wrap geometry.
//!
//! This engine owns the printer-independent arithmetic: trim, bleed, fold safety,
//! spine width, panel boundaries, and the safe area a template's spine frames must
//! respect. It never launches DesignCraft and never reads a book. The resource adapter
//! supplies template measurements in points; every value crossing this boundary is in
//! millimetres so callers do not have to remember the unit of a bare number.

use std::fmt;
use thiserror::Error;

/// Points per millimetre at the PDF/PostScript convention of 72 points per inch.
pub const POINTS_PER_MM: f64 = 72.0 / 25.4;
/// Millimetres per point.
pub const MM_PER_POINT: f64 = 25.4 / 72.0;
/// Allowed rounding difference when comparing template measurements.
pub const LENGTH_TOLERANCE_MM: f64 = 0.25;

pub fn points_to_mm(points: f64) -> f64 {
    points * MM_PER_POINT
}

pub fn mm_to_points(millimetres: f64) -> f64 {
    millimetres * POINTS_PER_MM
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaperTrim {
    pub width_mm: f64,
    pub height_mm: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bleed {
    pub top_mm: f64,
    pub right_mm: f64,
    pub bottom_mm: f64,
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

impl Rect {
    pub fn width(&self) -> f64 {
        self.right - self.left
    }

    pub fn height(&self) -> f64 {
        self.bottom - self.top
    }

    /// How far `inner` extends outside `self` on each side. Zero means inside.
    pub fn overflow_from(&self, inner: &Rect) -> RectOverflow {
        RectOverflow {
            left_mm: (self.left - inner.left).max(0.0),
            top_mm: (self.top - inner.top).max(0.0),
            right_mm: (inner.right - self.right).max(0.0),
            bottom_mm: (inner.bottom - self.bottom).max(0.0),
        }
    }

    pub fn contains_with_tolerance(&self, inner: &Rect, tolerance_mm: f64) -> bool {
        let overflow = self.overflow_from(inner);
        overflow.left_mm <= tolerance_mm
            && overflow.top_mm <= tolerance_mm
            && overflow.right_mm <= tolerance_mm
            && overflow.bottom_mm <= tolerance_mm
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaperbackBinding {
    PerfectBound,
    Hinged,
    TurnIn,
    Flap,
}

/// How the printer's spine width is obtained.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpineWidth {
    /// The printer's guide already gives the finished spine width.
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

impl SpineWidth {
    pub fn resolve(&self) -> Result<f64, PrintCoverError> {
        match *self {
            Self::Direct { width_mm } => {
                require_positive(width_mm, PrintCoverError::InvalidSpineWidth)?;
                Ok(width_mm)
            }
            Self::PerPage {
                page_count,
                thickness_per_page_mm,
                allowance_mm,
            } => {
                require_page_count(page_count)?;
                require_positive(thickness_per_page_mm, PrintCoverError::InvalidThickness)?;
                require_non_negative(allowance_mm, PrintCoverError::InvalidAllowance)?;
                Ok(page_count as f64 * thickness_per_page_mm + allowance_mm)
            }
            Self::LeafCaliper {
                page_count,
                leaf_caliper_mm,
                allowance_mm,
            } => {
                require_page_count(page_count)?;
                require_positive(leaf_caliper_mm, PrintCoverError::InvalidCaliper)?;
                require_non_negative(allowance_mm, PrintCoverError::InvalidAllowance)?;
                Ok((leaf_caliper_mm / 2.0) * page_count as f64 + allowance_mm)
            }
        }
    }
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

impl PaperbackWrapGeometry {
    /// Crop the front trim from a bleed-inclusive native render.
    ///
    /// DesignCraft's `--export` includes the page's bleed. The front panel's trim
    /// starts at the front-side fold and the top trim, both offset by the bleed.
    pub fn front_trim_crop(&self, scale: u32) -> Option<PixelRect> {
        if scale == 0 {
            return None;
        }
        let scale = scale as f64;
        let x = ((self.bleed.left_mm + self.front_panel.left) * POINTS_PER_MM * scale).round();
        let y = (self.bleed.top_mm * POINTS_PER_MM * scale).round();
        let width = (self.trim.width_mm * POINTS_PER_MM * scale).round();
        let height = (self.trim.height_mm * POINTS_PER_MM * scale).round();
        Some(PixelRect {
            x: x.max(0.0) as u32,
            y: y.max(0.0) as u32,
            width: width.max(0.0) as u32,
            height: height.max(0.0) as u32,
        })
    }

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

    /// Distances a template built for `baseline` must move when the requested spine differs.
    pub fn template_shift(&self, baseline: &TemplateBaseline) -> TemplateShift {
        let delta = self.spine_width_mm - baseline.spine_width_mm;
        TemplateShift {
            page_width_delta_mm: delta,
            front_by_mm: delta,
            spine_by_mm: delta / 2.0,
        }
    }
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
pub fn read_template_baseline(
    trim: PaperTrim,
    page_width_pt: f64,
    page_height_pt: f64,
    vertical_guides_pt: &[f64],
) -> Result<TemplateBaseline, PrintCoverError> {
    validate_trim(trim)?;
    require_positive(page_width_pt, PrintCoverError::InvalidTemplatePage)?;
    require_positive(page_height_pt, PrintCoverError::InvalidTemplatePage)?;
    if vertical_guides_pt.len() != 2 {
        return Err(PrintCoverError::TemplateFoldGuides {
            found: vertical_guides_pt.len(),
        });
    }

    let page_width_mm = points_to_mm(page_width_pt);
    let page_height_mm = points_to_mm(page_height_pt);
    if !approximately_equal(page_height_mm, trim.height_mm, LENGTH_TOLERANCE_MM) {
        return Err(PrintCoverError::TemplateHeight {
            expected_mm: trim.height_mm,
            found_mm: page_height_mm,
        });
    }

    let [left, right] = [vertical_guides_pt[0], vertical_guides_pt[1]];
    if !left.is_finite() || !right.is_finite() || left >= right {
        return Err(PrintCoverError::TemplateFoldGuideOrder);
    }
    let [left_mm, right_mm] = [points_to_mm(left), points_to_mm(right)];
    if left_mm <= 0.0 || right_mm >= page_width_mm {
        return Err(PrintCoverError::TemplateFoldGuideOutsidePage);
    }

    let back_width_mm = left_mm;
    let front_width_mm = page_width_mm - right_mm;
    if !approximately_equal(back_width_mm, trim.width_mm, LENGTH_TOLERANCE_MM) {
        return Err(PrintCoverError::TemplatePanelWidth {
            panel: "back",
            expected_mm: trim.width_mm,
            found_mm: back_width_mm,
        });
    }
    if !approximately_equal(front_width_mm, trim.width_mm, LENGTH_TOLERANCE_MM) {
        return Err(PrintCoverError::TemplatePanelWidth {
            panel: "front",
            expected_mm: trim.width_mm,
            found_mm: front_width_mm,
        });
    }

    Ok(TemplateBaseline {
        trim,
        page_width_mm,
        page_height_mm,
        fold_guides_x_mm: [left_mm, right_mm],
        spine_width_mm: right_mm - left_mm,
    })
}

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
pub fn check_spine_frames(
    geometry: &PaperbackWrapGeometry,
    frames: &[SpineFrame],
) -> Vec<SpineFrameProblem> {
    let mut problems = Vec::new();
    for frame in frames {
        if !geometry.spine_lettering_allowed {
            problems.push(SpineFrameProblem {
                frame: frame.name.clone(),
                kind: SpineFrameProblemKind::LetteringBelowMinimum {
                    spine_width_mm: geometry.spine_width_mm,
                    minimum_mm: geometry.minimum_spine_lettering_mm,
                },
            });
            continue;
        }
        let overflow = geometry.spine_safe_area.overflow_from(&frame.rect);
        if !geometry
            .spine_safe_area
            .contains_with_tolerance(&frame.rect, LENGTH_TOLERANCE_MM)
        {
            problems.push(SpineFrameProblem {
                frame: frame.name.clone(),
                kind: SpineFrameProblemKind::OutsideSafeArea { overflow },
            });
        }
    }
    problems
}

pub fn calculate_paperback_wrap(
    spec: &PaperbackWrapSpec,
) -> Result<PaperbackWrapGeometry, PrintCoverError> {
    if spec.binding != PaperbackBinding::PerfectBound {
        return Err(PrintCoverError::UnsupportedBinding);
    }
    validate_trim(spec.trim)?;
    validate_bleed(spec.bleed)?;
    require_non_negative(spec.fold_safety_mm, PrintCoverError::InvalidFoldSafety)?;
    require_non_negative(
        spec.minimum_spine_lettering_mm,
        PrintCoverError::InvalidMinimumSpineLettering,
    )?;

    let spine_width_mm = spec.spine.resolve()?;
    if spec.fold_safety_mm * 2.0 >= spine_width_mm {
        return Err(PrintCoverError::FoldSafetyExceedsSpine);
    }

    let page_width_mm = spec.trim.width_mm * 2.0 + spine_width_mm;
    let page_height_mm = spec.trim.height_mm;
    let fold_guides_x_mm = [spec.trim.width_mm, spec.trim.width_mm + spine_width_mm];

    let back_panel = Rect {
        left: 0.0,
        top: 0.0,
        right: fold_guides_x_mm[0],
        bottom: page_height_mm,
    };
    let spine_panel = Rect {
        left: fold_guides_x_mm[0],
        top: 0.0,
        right: fold_guides_x_mm[1],
        bottom: page_height_mm,
    };
    let front_panel = Rect {
        left: fold_guides_x_mm[1],
        top: 0.0,
        right: page_width_mm,
        bottom: page_height_mm,
    };
    let bleed_bounds = Rect {
        left: -spec.bleed.left_mm,
        top: -spec.bleed.top_mm,
        right: page_width_mm + spec.bleed.right_mm,
        bottom: page_height_mm + spec.bleed.bottom_mm,
    };
    let spine_safe_area = Rect {
        left: spine_panel.left + spec.fold_safety_mm,
        top: 0.0,
        right: spine_panel.right - spec.fold_safety_mm,
        bottom: page_height_mm,
    };

    Ok(PaperbackWrapGeometry {
        trim: spec.trim,
        bleed: spec.bleed,
        spine_width_mm,
        page_width_mm,
        page_height_mm,
        media_width_mm: bleed_bounds.width(),
        media_height_mm: bleed_bounds.height(),
        fold_guides_x_mm,
        back_panel,
        spine_panel,
        front_panel,
        bleed_bounds,
        spine_safe_area,
        spine_lettering_allowed: spine_width_mm >= spec.minimum_spine_lettering_mm,
        minimum_spine_lettering_mm: spec.minimum_spine_lettering_mm,
    })
}

fn validate_trim(trim: PaperTrim) -> Result<(), PrintCoverError> {
    require_positive(trim.width_mm, PrintCoverError::InvalidTrim)?;
    require_positive(trim.height_mm, PrintCoverError::InvalidTrim)
}

fn validate_bleed(bleed: Bleed) -> Result<(), PrintCoverError> {
    for value in [bleed.top_mm, bleed.right_mm, bleed.bottom_mm, bleed.left_mm] {
        require_non_negative(value, PrintCoverError::InvalidBleed)?;
    }
    Ok(())
}

fn require_positive(value: f64, error: PrintCoverError) -> Result<(), PrintCoverError> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(error)
    }
}

fn require_non_negative(value: f64, error: PrintCoverError) -> Result<(), PrintCoverError> {
    if value.is_finite() && value >= 0.0 {
        Ok(())
    } else {
        Err(error)
    }
}

fn require_page_count(page_count: u32) -> Result<(), PrintCoverError> {
    if page_count == 0 {
        Err(PrintCoverError::InvalidPageCount)
    } else {
        Ok(())
    }
}

fn approximately_equal(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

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

#[cfg(test)]
#[path = "print_cover_tests.rs"]
mod tests;
