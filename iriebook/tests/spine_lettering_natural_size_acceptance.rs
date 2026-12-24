//! Independent acceptance for paperback trim-fit spine lettering geometry.
//!
//! A trim change scales back, front, and spine groups by the same uniform trim
//! scale; the spine group is centred inside the requested spine width instead
//! of being stretched across it; the safety check transforms the same frames.

use iriebook::{
    engines::print_cover::{
        calculate_paperback_wrap, check_spine_frames, fit_spine_frames, read_template_baseline,
        wrap_transform_plan,
    },
    utilities::{
        cover_template::TemplatePanelFact,
        print_cover::{
            Bleed, PanelRole, PaperTrim, PaperbackBinding, PaperbackWrapSpec, Rect, SpineFrame,
            SpineFrameProblemKind, SpineWidth, mm_to_points, points_to_mm,
        },
    },
};

fn close(actual: f64, expected: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= 1e-6,
        "{label}: expected {expected}, got {actual}"
    );
}

fn six_by_nine() -> PaperTrim {
    PaperTrim {
        width_mm: 152.4,
        height_mm: 228.6,
    }
}

fn baseline() -> iriebook::utilities::print_cover::TemplateBaseline {
    read_template_baseline(six_by_nine(), 918.0, 648.0, &[432.0, 486.0]).unwrap()
}

fn panel(
    id: u64,
    name: &str,
    role: PanelRole,
    is_group: bool,
    bounds_pt: [f64; 4],
) -> TemplatePanelFact {
    TemplatePanelFact {
        id: Some(id),
        name: name.into(),
        kind: if is_group {
            "group".into()
        } else {
            "frame".into()
        },
        is_group,
        is_authored: true,
        role: Some(role),
        bounds_pt: Some(bounds_pt),
    }
}

fn panels() -> Vec<TemplatePanelFact> {
    vec![
        panel(
            8,
            "background",
            PanelRole::Background,
            false,
            [-9.0, -9.0, 927.0, 657.0],
        ),
        panel(9, "back", PanelRole::Back, true, [0.0, 0.0, 432.0, 648.0]),
        panel(
            12,
            "back child",
            PanelRole::Back,
            false,
            [10.0, 10.0, 400.0, 600.0],
        ),
        panel(
            10,
            "front",
            PanelRole::Front,
            true,
            [486.0, 0.0, 918.0, 648.0],
        ),
        panel(
            11,
            "front child",
            PanelRole::Front,
            false,
            [496.0, 10.0, 900.0, 620.0],
        ),
        panel(
            20,
            "spine",
            PanelRole::Spine,
            true,
            [432.0, 0.0, 486.0, 648.0],
        ),
        panel(
            21,
            "spine child",
            PanelRole::Spine,
            false,
            [448.0, 60.0, 470.0, 600.0],
        ),
    ]
}

fn spec(
    trim: PaperTrim,
    spine: f64,
    fold_safety: f64,
    minimum_lettering: f64,
) -> PaperbackWrapSpec {
    PaperbackWrapSpec {
        trim,
        bleed: Bleed::all(3.175),
        fold_safety_mm: fold_safety,
        minimum_spine_lettering_mm: minimum_lettering,
        binding: PaperbackBinding::PerfectBound,
        spine: SpineWidth::Direct { width_mm: spine },
    }
}

fn spine_frame(name: &str, bounds_pt: [f64; 4]) -> SpineFrame {
    SpineFrame {
        name: name.into(),
        rect: Rect {
            left: points_to_mm(bounds_pt[0]),
            top: points_to_mm(bounds_pt[1]),
            right: points_to_mm(bounds_pt[2]),
            bottom: points_to_mm(bounds_pt[3]),
        },
    }
}

#[test]
fn trim_fit_scales_all_groups_uniformly_and_centres_the_spine_group() {
    let baseline = baseline();
    let authored_spine_pt = mm_to_points(baseline.spine_width_mm);
    let authored_height_pt = mm_to_points(baseline.trim.height_mm);
    let target_trim = PaperTrim {
        width_mm: 140.0,
        height_mm: 220.0,
    };
    let scale = (target_trim.width_mm / baseline.trim.width_mm)
        .min(target_trim.height_mm / baseline.trim.height_mm);

    // Both a spine narrower and one wider than the uniformly scaled authored
    // spine must keep the same natural group width and centreline.
    for requested_spine in [15.5, 28.0] {
        let geometry =
            calculate_paperback_wrap(&spec(target_trim, requested_spine, 2.5, 6.35)).unwrap();
        let plan = wrap_transform_plan(&baseline, &geometry, &panels(), None).unwrap();

        assert!(
            plan.shifts.is_empty(),
            "a trim change fits groups instead of shifting them"
        );
        let fit = |role: PanelRole| {
            plan.fits
                .iter()
                .find(|fit| fit.role == role)
                .unwrap_or_else(|| panic!("missing {role:?} fit"))
        };
        for role in [PanelRole::Back, PanelRole::Front, PanelRole::Spine] {
            let fit = fit(role);
            let scale_x = (fit.to_pt[2] - fit.to_pt[0]) / (fit.from_pt[2] - fit.from_pt[0]);
            let scale_y = (fit.to_pt[3] - fit.to_pt[1]) / (fit.from_pt[3] - fit.from_pt[1]);
            close(scale_x, scale, "fit x scale equals trim scale");
            close(scale_y, scale, "fit y scale equals trim scale");
        }

        // Only the role groups are move targets, not their children.
        assert_eq!(fit(PanelRole::Back).target_ids, vec![9]);
        assert_eq!(fit(PanelRole::Front).target_ids, vec![10]);
        assert_eq!(fit(PanelRole::Spine).target_ids, vec![20]);

        let spine = fit(PanelRole::Spine);
        let fit_width = spine.to_pt[2] - spine.to_pt[0];
        let fit_height = spine.to_pt[3] - spine.to_pt[1];
        let natural_spine_pt = authored_spine_pt * scale;
        close(fit_width, natural_spine_pt, "natural spine width");
        close(
            fit_height,
            authored_height_pt * scale,
            "natural spine height",
        );
        close(
            fit_width / fit_height,
            authored_spine_pt / authored_height_pt,
            "spine group aspect ratio preserved",
        );

        let target_center_mm = geometry.spine_panel.left + geometry.spine_width_mm / 2.0;
        close(
            (spine.to_pt[0] + spine.to_pt[2]) / 2.0,
            mm_to_points(target_center_mm),
            "spine group centred on requested spine",
        );
        assert_eq!(target_center_mm, 140.0 + requested_spine / 2.0);
        if requested_spine == 15.5 {
            assert!(
                fit_width > mm_to_points(requested_spine),
                "a narrower requested spine must not compress the natural group"
            );
        } else {
            assert!(
                fit_width < mm_to_points(requested_spine),
                "a wider requested spine must not stretch the natural group"
            );
        }
        let inset_pt = (mm_to_points(target_trim.height_mm) - authored_height_pt * scale) / 2.0;
        assert!(inset_pt > 1.0, "this trim exercises vertical centring");
        close(spine.to_pt[1], inset_pt, "spine vertical top inset");
        close(
            spine.to_pt[3],
            mm_to_points(target_trim.height_mm) - inset_pt,
            "spine vertical bottom inset",
        );

        let front = fit(PanelRole::Front);
        let back = fit(PanelRole::Back);
        close(
            front.to_pt[0],
            mm_to_points(geometry.fold_guides_x_mm[1]),
            "front target left",
        );
        close(
            front.to_pt[2],
            mm_to_points(geometry.page_width_mm),
            "front target right",
        );
        close(back.to_pt[0], 0.0, "back target left");
        close(
            back.to_pt[2],
            mm_to_points(geometry.fold_guides_x_mm[0]),
            "back target right",
        );

        let guides: Vec<(usize, f64)> = plan
            .guide_shifts
            .iter()
            .map(|guide| (guide.index, guide.position_pt))
            .collect();
        assert_eq!(guides.len(), 2);
        assert_eq!(guides[0].0, 0);
        close(
            guides[0].1,
            mm_to_points(geometry.fold_guides_x_mm[0]),
            "left fold guide",
        );
        assert_eq!(guides[1].0, 1);
        close(
            guides[1].1,
            mm_to_points(geometry.fold_guides_x_mm[1]),
            "right fold guide",
        );
    }
}

#[test]
fn trim_fit_safety_check_uses_the_same_uniform_centred_transform() {
    let baseline = baseline();
    let target_trim = PaperTrim {
        width_mm: 148.0,
        height_mm: 210.0,
    };
    let geometry = calculate_paperback_wrap(&spec(target_trim, 15.5, 2.5, 6.35)).unwrap();
    let plan = wrap_transform_plan(&baseline, &geometry, &panels(), None).unwrap();
    let spine_fit = plan
        .fits
        .iter()
        .find(|fit| fit.role == PanelRole::Spine)
        .expect("spine fit");
    let scale =
        (spine_fit.to_pt[2] - spine_fit.to_pt[0]) / (spine_fit.from_pt[2] - spine_fit.from_pt[0]);
    let scale_y =
        (spine_fit.to_pt[3] - spine_fit.to_pt[1]) / (spine_fit.from_pt[3] - spine_fit.from_pt[1]);
    close(scale, scale_y, "spine fit is uniform");
    close(scale, 210.0 / 228.6, "trim scale");

    let authored = [
        ("Spine Title", [448.0, 60.0, 470.0, 300.0]),
        ("Spine Author", [448.0, 320.0, 470.0, 600.0]),
    ];
    let mut frames: Vec<SpineFrame> = authored
        .iter()
        .map(|(name, bounds)| spine_frame(name, *bounds))
        .collect();
    fit_spine_frames(&mut frames, &plan);

    let target_center_mm = geometry.spine_panel.left + geometry.spine_width_mm / 2.0;
    for (frame, (_, bounds)) in frames.iter().zip(authored) {
        let expected_left = points_to_mm(spine_fit.to_pt[0])
            + (points_to_mm(bounds[0]) - points_to_mm(spine_fit.from_pt[0])) * scale;
        let expected_right = points_to_mm(spine_fit.to_pt[0])
            + (points_to_mm(bounds[2]) - points_to_mm(spine_fit.from_pt[0])) * scale;
        let expected_top = points_to_mm(spine_fit.to_pt[1])
            + (points_to_mm(bounds[1]) - points_to_mm(spine_fit.from_pt[1])) * scale;
        let expected_bottom = points_to_mm(spine_fit.to_pt[1])
            + (points_to_mm(bounds[3]) - points_to_mm(spine_fit.from_pt[1])) * scale;
        close(frame.rect.left, expected_left, "frame left");
        close(frame.rect.right, expected_right, "frame right");
        close(frame.rect.top, expected_top, "frame top");
        close(frame.rect.bottom, expected_bottom, "frame bottom");
        close(
            frame.rect.width(),
            points_to_mm(bounds[2] - bounds[0]) * scale,
            "frame width preserves uniform scale",
        );
        close(
            frame.rect.height(),
            points_to_mm(bounds[3] - bounds[1]) * scale,
            "frame height preserves uniform scale",
        );
        close(
            (frame.rect.left + frame.rect.right) / 2.0,
            target_center_mm,
            "frame centred on requested spine",
        );
        assert!(
            frame.rect.left >= geometry.spine_safe_area.left
                && frame.rect.right <= geometry.spine_safe_area.right,
            "{} must remain inside the spine safe area: {:?}",
            frame.name,
            frame.rect
        );
    }
    let problems = check_spine_frames(&geometry, &frames);
    assert!(
        problems.is_empty(),
        "narrow changed trim must be safe: {problems:?}"
    );

    // The check sees the transformed rectangle: a frame authored beyond the
    // authored safe margins must overflow the transformed safe area.
    let mut overflowing = vec![spine_frame("Wide Spine Frame", [433.0, 60.0, 485.0, 300.0])];
    fit_spine_frames(&mut overflowing, &plan);
    let problems = check_spine_frames(&geometry, &overflowing);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].frame, "Wide Spine Frame");
    assert!(
        matches!(
            problems[0].kind,
            SpineFrameProblemKind::OutsideSafeArea { .. }
        ),
        "{:?}",
        problems[0].kind
    );

    // Below the lettering minimum is still refused after the fit.
    let narrow = calculate_paperback_wrap(&spec(six_by_nine(), 5.0, 0.0, 6.35)).unwrap();
    let narrow_plan = wrap_transform_plan(&baseline, &narrow, &panels(), None).unwrap();
    let mut narrow_frames = frames.clone();
    fit_spine_frames(&mut narrow_frames, &narrow_plan);
    let problems = check_spine_frames(&narrow, &narrow_frames);
    assert_eq!(problems.len(), narrow_frames.len());
    assert!(
        problems.iter().all(|problem| matches!(
            problem.kind,
            SpineFrameProblemKind::LetteringBelowMinimum { .. }
        )),
        "{problems:?}"
    );
}

#[test]
fn pure_spine_width_change_shifts_front_spine_and_fold_guide_without_scaling() {
    let baseline = baseline();
    let geometry = calculate_paperback_wrap(&spec(six_by_nine(), 25.0, 2.5, 6.35)).unwrap();
    let plan = wrap_transform_plan(&baseline, &geometry, &panels(), None).unwrap();
    assert!(
        plan.fits.is_empty(),
        "an unchanged trim must not enter the fit branch"
    );

    let delta_pt = mm_to_points(25.0 - baseline.spine_width_mm);
    let shift = |role: PanelRole| {
        plan.shifts
            .iter()
            .find(|shift| shift.role == role)
            .unwrap_or_else(|| panic!("missing {role:?} shift"))
    };
    close(
        shift(PanelRole::Front).dx_pt,
        delta_pt,
        "front shift by delta",
    );
    assert_eq!(shift(PanelRole::Front).target_ids, vec![10]);
    close(
        shift(PanelRole::Spine).dx_pt,
        delta_pt / 2.0,
        "spine shift by half delta",
    );
    assert_eq!(shift(PanelRole::Spine).target_ids, vec![20]);
    assert!(
        plan.shifts
            .iter()
            .all(|shift| shift.role != PanelRole::Background),
        "background resize is separate from role shifts"
    );

    assert_eq!(plan.guide_shifts.len(), 1);
    assert_eq!(plan.guide_shifts[0].index, 1);
    close(
        plan.guide_shifts[0].position_pt,
        mm_to_points(geometry.fold_guides_x_mm[1]),
        "right fold guide follows requested spine",
    );

    let authored = [448.0, 60.0, 470.0, 300.0];
    let mut frames = vec![spine_frame("Spine Title", authored)];
    fit_spine_frames(&mut frames, &plan);
    let frame = &frames[0];
    close(
        frame.rect.width(),
        points_to_mm(authored[2] - authored[0]),
        "spine shift must not scale the frame",
    );
    close(
        frame.rect.height(),
        points_to_mm(authored[3] - authored[1]),
        "spine shift must not scale the frame height",
    );
    close(
        (frame.rect.left + frame.rect.right) / 2.0,
        geometry.spine_panel.left + geometry.spine_width_mm / 2.0,
        "shifted frame centres in requested spine",
    );
    let problems = check_spine_frames(&geometry, &frames);
    assert!(problems.is_empty(), "{problems:?}");
}
