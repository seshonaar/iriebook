//! Pure paperback wrap geometry calculations.
//!
//! Neutral value types live in `utilities::print_cover`; this engine owns the
//! printer-independent arithmetic and safe-area checks.

use crate::utilities::cover_template::{
    FRONT_ARTWORK_FIELD, FrontArtworkFact, TemplateFacts, TemplatePanelFact,
    TemplatePlaceholderAnchor, TemplatePlaceholderRole, WRAP_ARTWORK_FIELD, barcode_slot,
    blurb_support,
};
use crate::utilities::print_cover::{
    BarcodeFit, Bleed, GuideShift, LENGTH_TOLERANCE_MM, POINTS_PER_MM, PanelRole, PanelShift,
    PaperTrim, PaperbackBinding, PaperbackWrapGeometry, PaperbackWrapSpec, PixelRect,
    PrintCoverError, Rect, RectOverflow, SpineFrame, SpineFrameProblem, SpineFrameProblemKind,
    SpineWidth, TemplateBaseline, TemplateShift, WrapTransformPlan, mm_to_points, points_to_mm,
};

/// The approved printed barcode margins. These are absolute target-trim facts,
/// not design-panel facts.
pub const BARCODE_LEFT_MARGIN_MM: f64 = 15.0;
pub const BARCODE_BOTTOM_MARGIN_MM: f64 = 5.0;

/// Crop the front trim from a bleed-inclusive native render.
///
/// DesignCraft's `--export` includes the page's bleed. The front panel's trim
/// starts at the front-side fold and the top trim, both offset by the bleed.
pub fn front_trim_crop(geometry: &PaperbackWrapGeometry, scale: u32) -> Option<PixelRect> {
    if scale == 0 {
        return None;
    }
    let scale = scale as f64;
    let x = ((geometry.bleed.left_mm + geometry.front_panel.left) * POINTS_PER_MM * scale).round();
    let y = (geometry.bleed.top_mm * POINTS_PER_MM * scale).round();
    let width = (geometry.trim.width_mm * POINTS_PER_MM * scale).round();
    let height = (geometry.trim.height_mm * POINTS_PER_MM * scale).round();
    Some(PixelRect {
        x: x.max(0.0) as u32,
        y: y.max(0.0) as u32,
        width: width.max(0.0) as u32,
        height: height.max(0.0) as u32,
    })
}

/// The uniform bleed a front render actually contains, derived from its width.
///
/// The ebook crop must follow the template's authored bleed, not the printer
/// setup: changing the setup must not shift or clip the cropped front.
pub fn rendered_bleed_mm(png_width_px: u32, page_width_pt: f64, scale: u32) -> f64 {
    if scale == 0 || !page_width_pt.is_finite() {
        return 0.0;
    }
    let width_pt = png_width_px as f64 / scale as f64;
    points_to_mm(((width_pt - page_width_pt) / 2.0).max(0.0))
}

/// Distances a template built for `baseline` must move when the requested spine differs.
pub fn template_shift(
    geometry: &PaperbackWrapGeometry,
    baseline: &TemplateBaseline,
) -> TemplateShift {
    let delta = geometry.spine_width_mm - baseline.spine_width_mm;
    TemplateShift {
        page_width_delta_mm: delta,
        front_by_mm: delta,
        spine_by_mm: delta / 2.0,
    }
}

/// Choose one-level transform targets for a role: the groups when any exist,
/// otherwise the frames. This is IrieBook's transform contract, not a tool fact.
pub fn role_move_targets(panels: &[TemplatePanelFact], role: PanelRole) -> Vec<&TemplatePanelFact> {
    let matching: Vec<_> = panels
        .iter()
        .filter(|panel| panel.role == Some(role) && panel.is_authored)
        .collect();
    if matching.iter().any(|panel| panel.is_group) {
        matching
            .into_iter()
            .filter(|panel| panel.is_group)
            .collect()
    } else {
        matching
    }
}

/// Resolve the object ids for a moved role. A selected object without an id is
/// a refused transform, never a silent id-zero target or a skipped object.
pub fn transform_move_ids(
    panels: &[TemplatePanelFact],
    role: PanelRole,
) -> Result<Vec<u64>, PrintCoverError> {
    let targets = role_move_targets(panels, role);
    if targets.is_empty() {
        return Err(PrintCoverError::TransformTargetMissing { role });
    }
    if targets.iter().any(|panel| panel.id.is_none()) {
        return Err(PrintCoverError::TransformTargetMissingId { role });
    }
    Ok(targets.into_iter().filter_map(|panel| panel.id).collect())
}

pub fn wrap_transform_plan(
    baseline: &TemplateBaseline,
    target: &PaperbackWrapGeometry,
    panels: &[TemplatePanelFact],
    front_artwork: Option<FrontArtworkFact>,
) -> Result<WrapTransformPlan, PrintCoverError> {
    let delta_pt = mm_to_points(target.spine_width_mm - baseline.spine_width_mm);
    let (page_width_pt, page_height_pt) = target.page_size_points();
    let fold_guides = target.fold_guides_points();
    let background = role_move_targets(panels, PanelRole::Background)
        .into_iter()
        .next()
        .ok_or(PrintCoverError::TransformTargetMissing {
            role: PanelRole::Background,
        })?;
    let background_id = background
        .id
        .ok_or(PrintCoverError::TransformTargetMissingId {
            role: PanelRole::Background,
        })?;
    let background_from_pt =
        background
            .bounds_pt
            .ok_or(PrintCoverError::TransformTargetMissingBounds {
                role: PanelRole::Background,
            })?;
    let mut plan = WrapTransformPlan {
        page_width_pt,
        page_height_pt,
        bleed_pt: mm_to_points(target.bleed.left_mm),
        shifts: {
            let mut shifts = vec![PanelShift {
                role: PanelRole::Front,
                dx_pt: delta_pt,
                dy_pt: 0.0,
                target_ids: transform_move_ids(panels, PanelRole::Front)?,
            }];
            if !role_move_targets(panels, PanelRole::Spine).is_empty() {
                shifts.push(PanelShift {
                    role: PanelRole::Spine,
                    dx_pt: delta_pt / 2.0,
                    dy_pt: 0.0,
                    target_ids: transform_move_ids(panels, PanelRole::Spine)?,
                });
            }
            shifts
        },
        fits: Vec::new(),
        front_artwork: None,
        barcode: None,
        blurb_support: blurb_support(panels).map(|support| {
            crate::utilities::print_cover::BlurbSupportFit {
                text_id: support.text_id,
                support_id: support.support_id,
                padding_pt: support.padding_pt,
            }
        }),
        guide_shifts: vec![GuideShift {
            index: 1,
            position_pt: fold_guides[1],
        }],
        background_id,
        background_from_pt,
        background_to_pt: target.bleed_bounds_points(),
    };
    if !approximately_equal(
        baseline.trim.width_mm,
        target.trim.width_mm,
        LENGTH_TOLERANCE_MM,
    ) || !approximately_equal(
        baseline.trim.height_mm,
        target.trim.height_mm,
        LENGTH_TOLERANCE_MM,
    ) {
        let authored_width = mm_to_points(baseline.trim.width_mm);
        let authored_height = mm_to_points(baseline.trim.height_mm);
        let authored_folds = baseline.fold_guides_x_mm.map(mm_to_points);
        let scale = (target.trim.width_mm / baseline.trim.width_mm)
            .min(target.trim.height_mm / baseline.trim.height_mm);
        let vertical_inset = (page_height_pt - authored_height * scale) / 2.0;
        plan.shifts.clear();
        let mut fit_targets = vec![
            (
                PanelRole::Front,
                [authored_folds[1], authored_folds[1] + authored_width],
                [fold_guides[1], page_width_pt],
            ),
            (
                PanelRole::Back,
                [0.0, authored_folds[0]],
                [0.0, fold_guides[0]],
            ),
        ];
        if !role_move_targets(panels, PanelRole::Spine).is_empty() {
            fit_targets.push((PanelRole::Spine, authored_folds, fold_guides));
        }
        for (role, from, to) in fit_targets {
            let target_ids = transform_move_ids(panels, role)?;
            // Front and back follow the trim scale. A spine's width follows
            // the page count, not the trim; scaling it with the trim leaves a
            // narrow book's spine group wider than its safe area.
            let half_width = if role == PanelRole::Spine {
                (to[1] - to[0]) / 2.0
            } else {
                (from[1] - from[0]) * scale / 2.0
            };
            let center = (to[0] + to[1]) / 2.0;
            plan.fits.push(crate::utilities::print_cover::PanelFit {
                role,
                target_ids,
                from_pt: [from[0], 0.0, from[1], authored_height],
                to_pt: [
                    center - half_width,
                    vertical_inset,
                    center + half_width,
                    page_height_pt - vertical_inset,
                ],
            });
        }
        plan.guide_shifts.insert(
            0,
            GuideShift {
                index: 0,
                position_pt: fold_guides[0],
            },
        );
        // Resize crop-to-fill artwork in authored coordinates before the
        // parent panel is transformed.
        if let Some(artwork) = front_artwork {
            let front = &plan.fits[0];
            let bleed = target.bleed_bounds_points();
            let to_pt = [
                front.from_pt[0] + (fold_guides[1] - front.to_pt[0]) / scale,
                (bleed[1] - vertical_inset) / scale,
                front.from_pt[0] + (bleed[2] - front.to_pt[0]) / scale,
                (bleed[3] - vertical_inset) / scale,
            ];
            plan.front_artwork = Some(crate::utilities::print_cover::FrontArtworkFit {
                id: artwork.id,
                from_pt: artwork.bounds_pt,
                to_pt,
            });
        }
    }

    // The barcode is absolute against the final trim. It lives outside the
    // back group, so this stage is the only authority for its printed place.
    plan.barcode = barcode_slot(panels).map(|slot| {
        let width_pt = slot.bounds_pt[2] - slot.bounds_pt[0];
        let height_pt = slot.bounds_pt[3] - slot.bounds_pt[1];
        let left_pt = mm_to_points(BARCODE_LEFT_MARGIN_MM);
        let bottom_pt = page_height_pt - mm_to_points(BARCODE_BOTTOM_MARGIN_MM);
        BarcodeFit {
            id: slot.id,
            from_pt: slot.bounds_pt,
            to_pt: [
                left_pt,
                bottom_pt - height_pt,
                left_pt + width_pt,
                bottom_pt,
            ],
        }
    });

    Ok(plan)
}

pub fn resolve_spine_width(spine: &SpineWidth) -> Result<f64, PrintCoverError> {
    match *spine {
        SpineWidth::Direct { width_mm } => {
            require_positive(width_mm, PrintCoverError::InvalidSpineWidth)?;
            Ok(width_mm)
        }
        SpineWidth::PerPage {
            page_count,
            thickness_per_page_mm,
            allowance_mm,
        } => {
            require_page_count(page_count)?;
            require_positive(thickness_per_page_mm, PrintCoverError::InvalidThickness)?;
            require_non_negative(allowance_mm, PrintCoverError::InvalidAllowance)?;
            Ok(page_count as f64 * thickness_per_page_mm + allowance_mm)
        }
        SpineWidth::LeafCaliper {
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

pub fn rect_overflow_from(outer: &Rect, inner: &Rect) -> RectOverflow {
    RectOverflow {
        left_mm: (outer.left - inner.left).max(0.0),
        top_mm: (outer.top - inner.top).max(0.0),
        right_mm: (inner.right - outer.right).max(0.0),
        bottom_mm: (inner.bottom - outer.bottom).max(0.0),
    }
}

pub fn rect_contains_with_tolerance(outer: &Rect, inner: &Rect, tolerance_mm: f64) -> bool {
    let overflow = rect_overflow_from(outer, inner);
    overflow.left_mm <= tolerance_mm
        && overflow.top_mm <= tolerance_mm
        && overflow.right_mm <= tolerance_mm
        && overflow.bottom_mm <= tolerance_mm
}

/// Read the authored trim from the page height and back fold. The baseline
/// validator checks that the front panel has the same width as the back.
pub fn authored_template_baseline(
    facts: &TemplateFacts,
) -> Result<TemplateBaseline, PrintCoverError> {
    let [back_fold, _] = facts.fold_guides_x_pt.as_slice() else {
        return Err(PrintCoverError::TemplateFoldGuides {
            found: facts.fold_guides_x_pt.len(),
        });
    };
    read_template_baseline(
        PaperTrim {
            width_mm: points_to_mm(*back_fold),
            height_mm: points_to_mm(facts.page_height_pt),
        },
        facts.page_width_pt,
        facts.page_height_pt,
        &facts.fold_guides_x_pt,
    )
}

/// Validate the authored page and fold guides against the expected trim.
/// The template page excludes bleed; printer target geometry is separate.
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

pub fn spine_frames_from_facts(facts: &TemplateFacts) -> Vec<SpineFrame> {
    facts
        .panels
        .iter()
        .filter(|panel| panel.role == Some(PanelRole::Spine))
        .filter_map(|panel| {
            panel.bounds_pt.map(|bounds| SpineFrame {
                name: panel.name.clone(),
                rect: Rect {
                    left: points_to_mm(bounds[0]),
                    top: points_to_mm(bounds[1]),
                    right: points_to_mm(bounds[2]),
                    bottom: points_to_mm(bounds[3]),
                },
            })
        })
        .collect()
}

pub fn fit_spine_frames(frames: &mut [SpineFrame], plan: &WrapTransformPlan) {
    // A spine-width change with an unchanged trim is a pure shift; a trim
    // change clears the shifts and supplies a fit instead. Apply both in the
    // order documented on WrapTransformPlan so the safety check sees the same
    // rectangles the renderer produces.
    if let Some(shift) = plan
        .shifts
        .iter()
        .find(|shift| shift.role == PanelRole::Spine)
    {
        let dx_mm = points_to_mm(shift.dx_pt);
        for frame in frames.iter_mut() {
            frame.rect.left += dx_mm;
            frame.rect.right += dx_mm;
        }
    }
    let Some(fit) = plan.fits.iter().find(|fit| fit.role == PanelRole::Spine) else {
        return;
    };
    let [left, top, right, bottom] = fit.from_pt.map(points_to_mm);
    let [target_left, target_top, target_right, target_bottom] = fit.to_pt.map(points_to_mm);
    let scale_x = (target_right - target_left) / (right - left);
    let scale_y = (target_bottom - target_top) / (bottom - top);
    for frame in frames {
        frame.rect.left = target_left + (frame.rect.left - left) * scale_x;
        frame.rect.right = target_left + (frame.rect.right - left) * scale_x;
        frame.rect.top = target_top + (frame.rect.top - top) * scale_y;
        frame.rect.bottom = target_top + (frame.rect.bottom - top) * scale_y;
    }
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
        let overflow = rect_overflow_from(&geometry.spine_safe_area, &frame.rect);
        if !rect_contains_with_tolerance(
            &geometry.spine_safe_area,
            &frame.rect,
            LENGTH_TOLERANCE_MM,
        ) {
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

    let spine_width_mm = resolve_spine_width(&spec.spine)?;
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
pub fn check_template_conformance(facts: &TemplateFacts, trim: PaperTrim) -> Vec<PrintCoverError> {
    let mut problems = Vec::new();
    if facts.page_count != 1 {
        problems.push(PrintCoverError::TemplatePageCount {
            found: facts.page_count,
        });
    }
    if facts.facing_pages {
        problems.push(PrintCoverError::TemplateFacingPages);
    }
    if let Err(error) = read_template_baseline(
        trim,
        facts.page_width_pt,
        facts.page_height_pt,
        &facts.fold_guides_x_pt,
    ) {
        problems.push(error);
    }
    // The spine is a geometric panel between the folds; a design may carry no
    // spine group (no spine text, no spine lines). Background, back, and front
    // are required.
    for role in [PanelRole::Background, PanelRole::Back, PanelRole::Front] {
        if !facts.panels.iter().any(|panel| panel.role == Some(role)) {
            problems.push(PrintCoverError::TemplateMissingPanel { role });
        }
    }
    for required in ["Title", "Author"] {
        match facts
            .fields
            .iter()
            .find(|field| field.name.eq_ignore_ascii_case(required))
        {
            None => problems.push(PrintCoverError::TemplateMissingField { field: required }),
            Some(field) if field.uses < 2 => {
                problems.push(PrintCoverError::TemplateFieldPlacement {
                    field: required,
                    uses: field.uses,
                });
            }
            Some(_) => {}
        }
    }
    problems
}

/// Both image slots must be bound exactly once. The front slot must sit inside
/// the front panel; the wrap slot must cover the page box. This is the only
/// slot rule; association and every inspection call it.
pub fn check_image_slots(facts: &TemplateFacts) -> Vec<PrintCoverError> {
    let mut problems = Vec::new();
    check_image_slot(
        facts,
        FRONT_ARTWORK_FIELD,
        SlotPlacement::FrontPanel,
        &mut problems,
    );
    check_image_slot(
        facts,
        WRAP_ARTWORK_FIELD,
        SlotPlacement::PageBox,
        &mut problems,
    );
    problems
}

enum SlotPlacement {
    FrontPanel,
    PageBox,
}

const SLOT_TOLERANCE_PT: f64 = 0.5;

fn check_image_slot(
    facts: &TemplateFacts,
    field: &'static str,
    placement: SlotPlacement,
    problems: &mut Vec<PrintCoverError>,
) {
    let slots: Vec<_> = facts
        .placeholders
        .iter()
        .filter(|placeholder| placeholder.field == field)
        .collect();
    if slots.is_empty() {
        problems.push(PrintCoverError::TemplateImageSlot(format!(
            "the design does not bind {field}"
        )));
        return;
    }
    if slots.len() > 1 {
        problems.push(PrintCoverError::TemplateImageSlot(format!(
            "the design binds {field} {} times; bind it once",
            slots.len()
        )));
        return;
    }
    let slot = slots[0];
    if slot.role != TemplatePlaceholderRole::Image {
        problems.push(PrintCoverError::TemplateImageSlot(format!(
            "{field} must be an image field"
        )));
        return;
    }
    let TemplatePlaceholderAnchor::Item {
        bounds_pt: Some(bounds),
        ..
    } = &slot.anchor
    else {
        problems.push(PrintCoverError::TemplateImageSlot(format!(
            "{field} must be anchored to a frame with page bounds"
        )));
        return;
    };
    match placement {
        SlotPlacement::FrontPanel => {
            let Some(front) = facts
                .panels
                .iter()
                .find(|panel| panel.role == Some(PanelRole::Front))
                .and_then(|panel| panel.bounds_pt)
            else {
                problems.push(PrintCoverError::TemplateImageSlot(format!(
                    "{field} has no front panel to sit in"
                )));
                return;
            };
            let inside = bounds[0] >= front[0] - SLOT_TOLERANCE_PT
                && bounds[1] >= front[1] - SLOT_TOLERANCE_PT
                && bounds[2] <= front[2] + SLOT_TOLERANCE_PT
                && bounds[3] <= front[3] + SLOT_TOLERANCE_PT;
            if !inside {
                problems.push(PrintCoverError::TemplateImageSlot(format!(
                    "{field} must sit inside the front panel"
                )));
            }
        }
        SlotPlacement::PageBox => {
            let covers = bounds[0] <= SLOT_TOLERANCE_PT
                && bounds[1] <= SLOT_TOLERANCE_PT
                && bounds[2] >= facts.page_width_pt - SLOT_TOLERANCE_PT
                && bounds[3] >= facts.page_height_pt - SLOT_TOLERANCE_PT;
            if !covers {
                problems.push(PrintCoverError::TemplateImageSlot(format!(
                    "{field} must cover the whole page box"
                )));
            }
        }
    }
}

#[cfg(test)]
#[path = "print_cover_tests.rs"]
mod tests;
