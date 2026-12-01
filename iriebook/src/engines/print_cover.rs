//! Pure paperback wrap geometry calculations.
//!
//! Neutral value types live in `utilities::print_cover`; this engine owns the
//! printer-independent arithmetic and safe-area checks.

use crate::utilities::cover_template::{
    CoverPanelRole, TemplateFacts, TemplateProblem, TemplateProblemKind,
};
use crate::utilities::print_cover::{
    Bleed, LENGTH_TOLERANCE_MM, POINTS_PER_MM, PaperTrim, PaperbackBinding, PaperbackWrapGeometry,
    PaperbackWrapSpec, PixelRect, PrintCoverError, Rect, SpineFrame, SpineFrameProblem,
    SpineFrameProblemKind, SpineWidth, TemplateBaseline, TemplateShift, mm_to_points, points_to_mm,
};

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

/// Validate a template's authored baseline declaration against the fixed trim
/// contract.
///
/// The template page is trim-sized; bleed lives outside it. The two guides are
/// the back/spine and spine/front folds. The engine uses this only to verify that
/// the template was authored for the same trim; printer target geometry is
/// calculated separately by [`calculate_paperback_wrap`].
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

/// Check the authored template facts against the fixed trim contract.
///
/// This is the conformance owner. The DesignCraft adapter only reports the
/// page, guides, panel roles, and merge fields; it does not decide validity.
pub fn check_template_conformance(facts: &TemplateFacts, trim: PaperTrim) -> Vec<TemplateProblem> {
    let mut problems = Vec::new();
    if facts.page_count != 1 {
        problems.push(TemplateProblem::new(
            TemplateProblemKind::PageCount,
            format!(
                "Template must contain exactly one wrap page; found {}",
                facts.page_count
            ),
        ));
    }
    if facts.facing_pages {
        problems.push(TemplateProblem::new(
            TemplateProblemKind::FacingPages,
            "Template is a facing-page document; a paperback wrap needs one non-facing page",
        ));
    }

    if let Err(error) = read_template_baseline(
        trim,
        facts.page_width_pt,
        facts.page_height_pt,
        &facts.fold_guides_x_pt,
    ) {
        let kind = match error {
            PrintCoverError::TemplateFoldGuides { .. }
            | PrintCoverError::TemplateFoldGuideOrder
            | PrintCoverError::TemplateFoldGuideOutsidePage => TemplateProblemKind::FoldGuides,
            _ => TemplateProblemKind::Baseline,
        };
        problems.push(TemplateProblem::new(kind, error.to_string()));
    }

    for role in CoverPanelRole::ALL {
        if !facts.panels.iter().any(|panel| panel.role == Some(role)) {
            problems.push(TemplateProblem::new(
                TemplateProblemKind::MissingPanel,
                format!(
                    "Template is missing the named region or group \"{}\"",
                    role.name()
                ),
            ));
        }
    }

    for required in ["Title", "Author"] {
        match facts
            .fields
            .iter()
            .find(|field| field.name.eq_ignore_ascii_case(required))
        {
            None => problems.push(TemplateProblem::new(
                TemplateProblemKind::MissingField,
                format!("Template is missing the data-merge field \"{required}\""),
            )),
            Some(field) if field.uses < 2 => problems.push(TemplateProblem::new(
                TemplateProblemKind::FieldPlacement,
                format!(
                    "Template field \"{required}\" is used {} time(s); bind it on both the front and the spine",
                    field.uses
                ),
            )),
            Some(_) => {}
        }
    }

    problems
}

#[cfg(test)]
#[path = "print_cover_tests.rs"]
mod tests;
