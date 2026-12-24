use super::*;
use crate::utilities::cover_template::{TemplateFacts, TemplateField, TemplatePanelFact};
use crate::utilities::print_cover::*;
use proptest::prelude::*;

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected}, got {actual}"
    );
}

fn six_by_nine() -> PaperTrim {
    PaperTrim {
        width_mm: 152.4,
        height_mm: 228.6,
    }
}

fn spec(spine: SpineWidth) -> PaperbackWrapSpec {
    PaperbackWrapSpec {
        trim: six_by_nine(),
        bleed: Bleed::all(3.175),
        fold_safety_mm: 5.0,
        minimum_spine_lettering_mm: 6.35,
        binding: PaperbackBinding::PerfectBound,
        spine,
    }
}

#[test]
fn perfect_bound_geometry_places_folds_panels_and_bleed() {
    let geometry = calculate_paperback_wrap(&spec(SpineWidth::Direct { width_mm: 25.0 })).unwrap();

    close(geometry.spine_width_mm, 25.0);
    close(geometry.page_width_mm, 329.8);
    close(geometry.page_height_mm, 228.6);
    close(geometry.media_width_mm, 336.15);
    close(geometry.media_height_mm, 234.95);
    assert_eq!(geometry.fold_guides_x_mm, [152.4, 177.4]);

    assert_eq!(
        geometry.back_panel,
        Rect {
            left: 0.0,
            top: 0.0,
            right: 152.4,
            bottom: 228.6,
        }
    );
    assert_eq!(
        geometry.spine_panel,
        Rect {
            left: 152.4,
            top: 0.0,
            right: 177.4,
            bottom: 228.6,
        }
    );
    assert_eq!(
        geometry.front_panel,
        Rect {
            left: 177.4,
            top: 0.0,
            right: 329.8,
            bottom: 228.6,
        }
    );
    assert_eq!(
        geometry.bleed_bounds,
        Rect {
            left: -3.175,
            top: -3.175,
            right: 332.975,
            bottom: 231.775,
        }
    );
    assert_eq!(
        geometry.spine_safe_area,
        Rect {
            left: 157.4,
            top: 0.0,
            right: 172.4,
            bottom: 228.6,
        }
    );
    assert!(geometry.spine_lettering_allowed);
}

#[test]
fn spine_can_come_from_per_page_thickness_plus_allowance() {
    let geometry = calculate_paperback_wrap(&spec(SpineWidth::PerPage {
        page_count: 320,
        thickness_per_page_mm: 0.1,
        allowance_mm: 2.0,
    }))
    .unwrap();
    close(geometry.spine_width_mm, 34.0);
    close(geometry.page_width_mm, 338.8);
}

#[test]
fn leaf_caliper_is_halved_before_multiplying_by_page_count() {
    let geometry = calculate_paperback_wrap(&spec(SpineWidth::LeafCaliper {
        page_count: 320,
        leaf_caliper_mm: 0.2,
        allowance_mm: 2.0,
    }))
    .unwrap();
    close(geometry.spine_width_mm, 34.0);
}

#[test]
fn direct_spine_override_uses_the_printer_guide_without_inference() {
    let geometry = calculate_paperback_wrap(&spec(SpineWidth::Direct { width_mm: 12.0 })).unwrap();
    close(geometry.spine_width_mm, 12.0);
}

#[test]
fn fold_safety_that_consumes_the_spine_is_refused() {
    let mut spec = spec(SpineWidth::Direct { width_mm: 10.0 });
    spec.fold_safety_mm = 5.0;
    assert_eq!(
        calculate_paperback_wrap(&spec).unwrap_err(),
        PrintCoverError::FoldSafetyExceedsSpine
    );
}

#[test]
fn unsupported_bindings_are_refused_instead_of_approximated() {
    let mut spec = spec(SpineWidth::Direct { width_mm: 25.0 });
    spec.binding = PaperbackBinding::Hinged;
    assert_eq!(
        calculate_paperback_wrap(&spec).unwrap_err(),
        PrintCoverError::UnsupportedBinding
    );
}

#[test]
fn zero_page_count_and_non_positive_spine_widths_are_refused() {
    assert_eq!(
        calculate_paperback_wrap(&spec(SpineWidth::PerPage {
            page_count: 0,
            thickness_per_page_mm: 0.1,
            allowance_mm: 0.0,
        }))
        .unwrap_err(),
        PrintCoverError::InvalidPageCount
    );
    assert_eq!(
        calculate_paperback_wrap(&spec(SpineWidth::Direct { width_mm: 0.0 })).unwrap_err(),
        PrintCoverError::InvalidSpineWidth
    );
}

#[test]
fn spine_lettering_below_the_printer_minimum_is_reported_for_each_frame() {
    let mut spec = spec(SpineWidth::Direct { width_mm: 5.0 });
    spec.fold_safety_mm = 1.0;
    spec.minimum_spine_lettering_mm = 6.35;
    let geometry = calculate_paperback_wrap(&spec).unwrap();
    assert!(!geometry.spine_lettering_allowed);

    let frames = [
        SpineFrame {
            name: "Spine Title".into(),
            rect: Rect {
                left: 2.0,
                top: 10.0,
                right: 4.0,
                bottom: 100.0,
            },
        },
        SpineFrame {
            name: "Spine Author".into(),
            rect: Rect {
                left: 2.0,
                top: 120.0,
                right: 4.0,
                bottom: 200.0,
            },
        },
    ];
    let problems = check_spine_frames(&geometry, &frames);
    assert_eq!(problems.len(), 2);
    for problem in problems {
        assert_eq!(
            problem.kind,
            SpineFrameProblemKind::LetteringBelowMinimum {
                spine_width_mm: 5.0,
                minimum_mm: 6.35,
            }
        );
    }
}

#[test]
fn spine_frames_must_stay_inside_the_fold_safe_area() {
    let geometry = calculate_paperback_wrap(&spec(SpineWidth::Direct { width_mm: 25.0 })).unwrap();
    let frames = [
        SpineFrame {
            name: "inside".into(),
            rect: Rect {
                left: 158.0,
                top: 10.0,
                right: 171.0,
                bottom: 200.0,
            },
        },
        SpineFrame {
            name: "crosses fold".into(),
            rect: Rect {
                left: 150.0,
                top: 10.0,
                right: 171.0,
                bottom: 200.0,
            },
        },
    ];
    let problems = check_spine_frames(&geometry, &frames);
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].frame, "crosses fold");
    match &problems[0].kind {
        SpineFrameProblemKind::OutsideSafeArea { overflow } => {
            close(overflow.left_mm, 7.4);
            close(overflow.top_mm, 0.0);
            close(overflow.right_mm, 0.0);
            close(overflow.bottom_mm, 0.0);
        }
        other => panic!("unexpected problem: {other:?}"),
    }
}

#[test]
fn spine_frames_are_read_from_template_facts_in_millimetres() {
    let facts = TemplateFacts {
        page_count: 1,
        facing_pages: false,
        page_width_pt: 900.0,
        page_height_pt: 648.0,
        fold_guides_x_pt: vec![432.0, 468.0],
        panels: vec![
            TemplatePanelFact {
                id: Some(20),
                name: "Spine Title".into(),
                kind: "<text frame>".into(),
                is_group: false,
                is_authored: true,
                role: Some(PanelRole::Spine),
                bounds_pt: Some([435.0, 89.0, 465.0, 493.0]),
            },
            TemplatePanelFact {
                id: Some(10),
                name: "Front Title".into(),
                kind: "<text frame>".into(),
                is_group: false,
                is_authored: true,
                role: Some(PanelRole::Front),
                bounds_pt: Some([488.0, 472.0, 880.0, 570.0]),
            },
        ],
        fields: vec![],
        placeholders: Vec::new(),
    };

    let frames = spine_frames_from_facts(&facts);
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].name, "Spine Title");
    close(frames[0].rect.left, 153.458_333_333_333_3);
    close(frames[0].rect.top, 31.397_222_222_222_2);
    close(frames[0].rect.right, 164.041_666_666_666_6);
    close(frames[0].rect.bottom, 173.919_444_444_444_4);
}

#[test]
fn front_trim_crop_matches_the_native_bleed_png() {
    let geometry = calculate_paperback_wrap(&spec(SpineWidth::Direct { width_mm: 12.7 })).unwrap();
    assert_eq!(
        front_trim_crop(&geometry, 2),
        Some(PixelRect {
            x: 954,
            y: 18,
            width: 864,
            height: 1296,
        })
    );
    assert_eq!(front_trim_crop(&geometry, 0), None);

    let wider = calculate_paperback_wrap(&spec(SpineWidth::Direct { width_mm: 19.05 })).unwrap();
    assert_eq!(
        front_trim_crop(&wider, 2),
        Some(PixelRect {
            x: 990,
            y: 18,
            width: 864,
            height: 1296,
        })
    );
}

#[test]
fn rendered_bleed_is_derived_from_the_front_png_width() {
    close(rendered_bleed_mm(1872, 918.0, 2), 3.175);
    close(rendered_bleed_mm(1956, 918.0, 2), points_to_mm(30.0));
    close(rendered_bleed_mm(918, 918.0, 1), 0.0);
    close(rendered_bleed_mm(1872, 918.0, 0), 0.0);
}

#[test]
fn asymmetric_bleed_expands_the_background_independently() {
    let mut spec = spec(SpineWidth::Direct { width_mm: 25.0 });
    spec.bleed = Bleed {
        top_mm: 2.0,
        right_mm: 3.0,
        bottom_mm: 4.0,
        left_mm: 5.0,
    };
    let geometry = calculate_paperback_wrap(&spec).unwrap();
    assert_eq!(
        geometry.bleed_bounds,
        Rect {
            left: -5.0,
            top: -2.0,
            right: 332.8,
            bottom: 232.6,
        }
    );
    close(geometry.media_width_mm, 337.8);
    close(geometry.media_height_mm, 234.6);
}

#[test]
fn template_baseline_reads_the_proof_page_and_fold_guides() {
    let baseline = read_template_baseline(six_by_nine(), 900.0, 648.0, &[432.0, 468.0]).unwrap();
    close(baseline.page_width_mm, 317.5);
    close(baseline.page_height_mm, 228.6);
    close(baseline.fold_guides_x_mm[0], 152.4);
    close(baseline.fold_guides_x_mm[1], 165.1);
    close(baseline.spine_width_mm, 12.7);
}

#[test]
fn a_design_without_a_spine_group_still_plans() {
    let baseline = read_template_baseline(six_by_nine(), 900.0, 648.0, &[432.0, 468.0]).unwrap();
    let geometry = calculate_paperback_wrap(&spec(SpineWidth::Direct { width_mm: 19.05 })).unwrap();
    let panels = [
        TemplatePanelFact {
            id: Some(8),
            name: "background".into(),
            kind: "rectangle".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Background),
            bounds_pt: Some([-9.0, -9.0, 909.0, 657.0]),
        },
        TemplatePanelFact {
            id: Some(9),
            name: "Back panel".into(),
            kind: "rectangle".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Back),
            bounds_pt: None,
        },
        TemplatePanelFact {
            id: Some(10),
            name: "Front panel".into(),
            kind: "rectangle".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Front),
            bounds_pt: None,
        },
    ];

    let plan = wrap_transform_plan(&baseline, &geometry, &panels, None).unwrap();
    assert!(
        plan.shifts
            .iter()
            .all(|shift| shift.role != PanelRole::Spine)
    );
    assert!(plan.fits.iter().all(|fit| fit.role != PanelRole::Spine));
    assert_eq!(plan.shifts[0].role, PanelRole::Front);

    // A different trim size also plans without a spine move target.
    let mut settings = spec(SpineWidth::Direct { width_mm: 19.05 });
    settings.trim = PaperTrim {
        width_mm: 139.7,
        height_mm: 215.9,
    };
    let target = calculate_paperback_wrap(&settings).unwrap();
    let scaled = wrap_transform_plan(&baseline, &target, &panels, None).unwrap();
    assert!(scaled.fits.iter().all(|fit| fit.role != PanelRole::Spine));
}

#[test]
fn template_shift_moves_front_by_the_delta_and_spine_by_half() {
    let baseline = read_template_baseline(six_by_nine(), 900.0, 648.0, &[432.0, 468.0]).unwrap();
    let geometry = calculate_paperback_wrap(&spec(SpineWidth::Direct { width_mm: 19.05 })).unwrap();
    let shift = template_shift(&geometry, &baseline);
    close(shift.page_width_delta_mm, 6.35);
    close(shift.front_by_mm, 6.35);
    close(shift.spine_by_mm, 3.175);
}

#[test]
fn wrap_transform_plan_uses_spine_delta_and_target_boxes() {
    let baseline = read_template_baseline(six_by_nine(), 900.0, 648.0, &[432.0, 468.0]).unwrap();
    let geometry = calculate_paperback_wrap(&spec(SpineWidth::Direct { width_mm: 19.05 })).unwrap();
    let panels = [
        TemplatePanelFact {
            id: Some(8),
            name: "background".into(),
            kind: "rectangle".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Background),
            bounds_pt: Some([-9.0, -9.0, 909.0, 657.0]),
        },
        TemplatePanelFact {
            id: Some(9),
            name: "back-blurb".into(),
            kind: "text frame".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Back),
            bounds_pt: None,
        },
        TemplatePanelFact {
            id: Some(10),
            name: "front-title".into(),
            kind: "text frame".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Front),
            bounds_pt: None,
        },
        TemplatePanelFact {
            id: Some(20),
            name: "spine-title".into(),
            kind: "text frame".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Spine),
            bounds_pt: None,
        },
    ];
    let plan = wrap_transform_plan(&baseline, &geometry, &panels, None).unwrap();
    close(plan.page_width_pt, 918.0);
    close(plan.page_height_pt, 648.0);
    close(plan.bleed_pt, mm_to_points(3.175));
    let front = plan
        .shifts
        .iter()
        .find(|shift| shift.role == PanelRole::Front)
        .unwrap();
    let spine = plan
        .shifts
        .iter()
        .find(|shift| shift.role == PanelRole::Spine)
        .unwrap();
    close(front.dx_pt, 18.0);
    close(spine.dx_pt, 9.0);
    assert_eq!(front.target_ids, vec![10]);
    assert_eq!(spine.target_ids, vec![20]);
    assert_eq!(plan.background_id, 8);
    assert_eq!(plan.background_from_pt, [-9.0, -9.0, 909.0, 657.0]);
    assert_eq!(plan.guide_shifts[0].index, 1);
    close(plan.guide_shifts[0].position_pt, 486.0);
    close(plan.background_to_pt[0], -9.0);
    close(plan.background_to_pt[2], 927.0);

    for (width_mm, height_mm) in [(139.7, 215.9), (148.0, 210.0)] {
        let mut settings = spec(SpineWidth::Direct { width_mm: 19.05 });
        settings.trim = PaperTrim {
            width_mm,
            height_mm,
        };
        let target = calculate_paperback_wrap(&settings).unwrap();
        let adapted = wrap_transform_plan(&baseline, &target, &panels, None).unwrap();
        let front = &adapted.fits[0];
        assert_eq!(front.target_ids, vec![10]);
        let [left, top, right, bottom] = front.to_pt;
        close((right - left) / (bottom - top), 2.0 / 3.0);
        close(
            (left + right) / 2.0,
            mm_to_points(target.front_panel.left + width_mm / 2.0),
        );
        close((top + bottom) / 2.0, mm_to_points(height_mm / 2.0));
        assert_eq!(adapted.guide_shifts.len(), 2);
    }
}

#[test]
fn template_page_height_and_both_panel_widths_must_match_the_requested_trim() {
    assert!(matches!(
        read_template_baseline(six_by_nine(), 900.0, 700.0, &[432.0, 468.0]),
        Err(PrintCoverError::TemplateHeight { .. })
    ));
    assert_eq!(
        read_template_baseline(six_by_nine(), 900.0, 648.0, &[400.0, 468.0]),
        Err(PrintCoverError::TemplatePanelWidth {
            panel: "back",
            expected_mm: 152.4,
            found_mm: points_to_mm(400.0),
        })
    );
    match read_template_baseline(six_by_nine(), 900.0, 648.0, &[432.0, 500.0]) {
        Err(PrintCoverError::TemplatePanelWidth {
            panel,
            expected_mm,
            found_mm,
        }) => {
            assert_eq!(panel, "front");
            close(expected_mm, 152.4);
            close(found_mm, points_to_mm(400.0));
        }
        other => panic!("unexpected result: {other:?}"),
    }
}

fn template_facts() -> TemplateFacts {
    TemplateFacts {
        page_count: 1,
        facing_pages: false,
        page_width_pt: 900.0,
        page_height_pt: 648.0,
        fold_guides_x_pt: vec![432.0, 468.0],
        panels: PanelRole::ALL
            .into_iter()
            .map(|role| TemplatePanelFact {
                id: Some(0),
                name: role.name().to_string(),
                kind: "group".to_string(),
                is_group: true,
                is_authored: true,
                role: Some(role),
                bounds_pt: None,
            })
            .collect(),
        fields: ["Title", "Author", "Series", "Volume", "Blurb"]
            .into_iter()
            .map(|name| TemplateField {
                name: name.to_string(),
                uses: if name == "Title" || name == "Author" {
                    2
                } else {
                    1
                },
            })
            .collect(),
        placeholders: Vec::new(),
    }
}

#[test]
fn template_conformance_accepts_the_contract_fixture_shape() {
    assert!(check_template_conformance(&template_facts(), six_by_nine()).is_empty());
}

#[test]
fn template_conformance_allows_a_design_without_a_spine_group() {
    let mut facts = template_facts();
    facts
        .panels
        .retain(|panel| panel.role != Some(PanelRole::Spine));
    assert!(check_template_conformance(&facts, six_by_nine()).is_empty());
}

#[test]
fn template_conformance_reports_missing_roles_and_field_placement() {
    let mut facts = template_facts();
    facts
        .panels
        .retain(|panel| panel.role != Some(PanelRole::Front));
    facts.fields.retain(|field| field.name != "Author");
    let title = facts
        .fields
        .iter_mut()
        .find(|field| field.name == "Title")
        .unwrap();
    title.uses = 1;

    let problems = check_template_conformance(&facts, six_by_nine());
    assert!(problems.iter().any(|problem| matches!(
        problem,
        PrintCoverError::TemplateMissingPanel {
            role: PanelRole::Front
        }
    )));
    assert!(problems.iter().any(|problem| matches!(
        problem,
        PrintCoverError::TemplateMissingField { field: "Author" }
    )));
    assert!(problems.iter().any(|problem| matches!(
        problem,
        PrintCoverError::TemplateFieldPlacement {
            field: "Title",
            uses: 1
        }
    )));
}

#[test]
fn template_conformance_reports_page_facing_and_guide_problems() {
    let mut facts = template_facts();
    facts.page_count = 2;
    facts.facing_pages = true;
    facts.fold_guides_x_pt = vec![432.0];

    let problems = check_template_conformance(&facts, six_by_nine());
    assert!(
        problems
            .iter()
            .any(|problem| matches!(problem, PrintCoverError::TemplatePageCount { .. }))
    );
    assert!(
        problems
            .iter()
            .any(|problem| matches!(problem, PrintCoverError::TemplateFacingPages))
    );
    assert!(
        problems
            .iter()
            .any(|problem| matches!(problem, PrintCoverError::TemplateFoldGuides { .. }))
    );
}

#[test]
fn template_fold_guides_must_be_exactly_two_and_ordered() {
    assert_eq!(
        read_template_baseline(six_by_nine(), 900.0, 648.0, &[432.0]),
        Err(PrintCoverError::TemplateFoldGuides { found: 1 })
    );
    assert_eq!(
        read_template_baseline(six_by_nine(), 900.0, 648.0, &[468.0, 432.0]),
        Err(PrintCoverError::TemplateFoldGuideOrder)
    );
    assert_eq!(
        read_template_baseline(six_by_nine(), 900.0, 648.0, &[0.0, 468.0]),
        Err(PrintCoverError::TemplateFoldGuideOutsidePage)
    );
}

proptest! {
    #[test]
    fn panels_tile_the_page_and_media_wraps_the_bleed(
        trim_width in 50.0f64..300.0,
        trim_height in 50.0f64..400.0,
        spine_width in 3.0f64..60.0,
        bleed in 0.0f64..20.0,
    ) {
        let spec = PaperbackWrapSpec {
            trim: PaperTrim { width_mm: trim_width, height_mm: trim_height },
            bleed: Bleed::all(bleed),
            fold_safety_mm: 0.5,
            minimum_spine_lettering_mm: 0.0,
            binding: PaperbackBinding::PerfectBound,
            spine: SpineWidth::Direct { width_mm: spine_width },
        };
        let geometry = calculate_paperback_wrap(&spec).unwrap();
        prop_assert!((geometry.back_panel.width() + geometry.spine_panel.width() + geometry.front_panel.width() - geometry.page_width_mm).abs() < 1e-9);
        prop_assert!((geometry.media_width_mm - geometry.page_width_mm - 2.0 * bleed).abs() < 1e-9);
        prop_assert!((geometry.media_height_mm - geometry.page_height_mm - 2.0 * bleed).abs() < 1e-9);
        prop_assert!(geometry.spine_safe_area.width() > 0.0);
    }
}

#[test]
fn role_move_targets_prefer_groups_then_named_frames() {
    let frames = vec![
        TemplatePanelFact {
            id: Some(1),
            name: "Spine Title".into(),
            kind: "text frame".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Spine),
            bounds_pt: None,
        },
        TemplatePanelFact {
            id: Some(2),
            name: "Spine Author".into(),
            kind: "text frame".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Spine),
            bounds_pt: None,
        },
    ];
    let targets = role_move_targets(&frames, PanelRole::Spine);
    assert_eq!(targets.len(), 2);
    assert!(targets.iter().all(|panel| !panel.is_group));

    let mut grouped = vec![
        TemplatePanelFact {
            id: Some(3),
            name: "spine".into(),
            kind: "group".into(),
            is_group: true,
            is_authored: true,
            role: Some(PanelRole::Spine),
            bounds_pt: None,
        },
        TemplatePanelFact {
            id: Some(1),
            name: "Spine Title".into(),
            kind: "text frame".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Spine),
            bounds_pt: None,
        },
    ];
    let targets = role_move_targets(&grouped, PanelRole::Spine);
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].name, "spine");
    assert_eq!(
        transform_move_ids(&grouped, PanelRole::Spine).unwrap(),
        vec![3]
    );

    grouped[0].id = None;
    let error = transform_move_ids(&grouped, PanelRole::Spine).unwrap_err();
    assert!(matches!(
        error,
        PrintCoverError::TransformTargetMissingId {
            role: PanelRole::Spine
        }
    ));
}

#[test]
fn wrap_plan_moves_groups_but_not_unnamed_safety_children() {
    let baseline = read_template_baseline(six_by_nine(), 900.0, 648.0, &[432.0, 468.0]).unwrap();
    let geometry = calculate_paperback_wrap(&spec(SpineWidth::Direct { width_mm: 19.05 })).unwrap();
    let panels = [
        TemplatePanelFact {
            id: Some(8),
            name: "background".into(),
            kind: "rectangle".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Background),
            bounds_pt: Some([-9.0, -9.0, 909.0, 657.0]),
        },
        TemplatePanelFact {
            id: Some(29),
            name: "front".into(),
            kind: "group".into(),
            is_group: true,
            is_authored: true,
            role: Some(PanelRole::Front),
            bounds_pt: None,
        },
        TemplatePanelFact {
            id: Some(30),
            name: "spine".into(),
            kind: "group".into(),
            is_group: true,
            is_authored: true,
            role: Some(PanelRole::Spine),
            bounds_pt: None,
        },
        TemplatePanelFact {
            id: Some(31),
            name: "unnamed text frame #31".into(),
            kind: "text frame".into(),
            is_group: false,
            is_authored: false,
            role: Some(PanelRole::Spine),
            bounds_pt: None,
        },
    ];
    let plan = wrap_transform_plan(&baseline, &geometry, &panels, None).unwrap();
    let front = plan
        .shifts
        .iter()
        .find(|shift| shift.role == PanelRole::Front)
        .unwrap();
    let spine = plan
        .shifts
        .iter()
        .find(|shift| shift.role == PanelRole::Spine)
        .unwrap();
    assert_eq!(front.target_ids, vec![29]);
    assert_eq!(
        spine.target_ids,
        vec![30],
        "unnamed safety child must not be moved"
    );
}

#[test]
fn wrap_plan_without_group_uses_authored_frames_not_unnamed_safety_facts() {
    let baseline = read_template_baseline(six_by_nine(), 900.0, 648.0, &[432.0, 468.0]).unwrap();
    let geometry = calculate_paperback_wrap(&spec(SpineWidth::Direct { width_mm: 19.05 })).unwrap();
    let panels = [
        TemplatePanelFact {
            id: Some(8),
            name: "background".into(),
            kind: "rectangle".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Background),
            bounds_pt: Some([-9.0, -9.0, 909.0, 657.0]),
        },
        TemplatePanelFact {
            id: Some(10),
            name: "Front Title".into(),
            kind: "text frame".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Front),
            bounds_pt: None,
        },
        TemplatePanelFact {
            id: Some(20),
            name: "Spine Title".into(),
            kind: "text frame".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Spine),
            bounds_pt: None,
        },
        TemplatePanelFact {
            id: Some(31),
            name: "unnamed text frame #31".into(),
            kind: "text frame".into(),
            is_group: false,
            is_authored: false,
            role: Some(PanelRole::Spine),
            bounds_pt: None,
        },
    ];
    let plan = wrap_transform_plan(&baseline, &geometry, &panels, None).unwrap();
    let spine = plan
        .shifts
        .iter()
        .find(|shift| shift.role == PanelRole::Spine)
        .unwrap();
    assert_eq!(spine.target_ids, vec![20]);
}

#[test]
fn image_slots_accept_the_contract_placement() {
    let mut facts = template_facts();
    set_front_bounds(&mut facts);
    facts.placeholders = contract_slots([490.0, 474.0, 878.0, 568.0]);
    assert!(
        check_image_slots(&facts).is_empty(),
        "{:?}",
        check_image_slots(&facts)
    );
}

#[test]
fn a_missing_front_slot_is_reported() {
    let mut facts = template_facts();
    facts.placeholders = contract_slots([490.0, 474.0, 878.0, 568.0])
        .into_iter()
        .filter(|slot| slot.field != FRONT_ARTWORK_FIELD)
        .collect();
    let problems = check_image_slots(&facts);
    assert!(
        problems
            .iter()
            .any(|problem| problem.to_string().contains("does not bind FrontArtwork"))
    );
}

#[test]
fn a_front_slot_outside_the_front_panel_is_reported() {
    let mut facts = template_facts();
    set_front_bounds(&mut facts);
    facts.placeholders = contract_slots([400.0, 474.0, 878.0, 568.0]);
    let problems = check_image_slots(&facts);
    assert!(
        problems
            .iter()
            .any(|problem| problem.to_string().contains("inside the front panel"))
    );
}

#[test]
fn a_wrap_slot_that_does_not_cover_the_page_is_reported() {
    let mut facts = template_facts();
    facts.placeholders = contract_slots([490.0, 474.0, 878.0, 568.0]);
    if let Some(wrap) = facts
        .placeholders
        .iter_mut()
        .find(|slot| slot.field == WRAP_ARTWORK_FIELD)
    {
        wrap.anchor = crate::utilities::cover_template::TemplatePlaceholderAnchor::Item {
            id: 14,
            bounds_pt: Some([100.0, 100.0, 800.0, 600.0]),
        };
    }
    let problems = check_image_slots(&facts);
    assert!(
        problems
            .iter()
            .any(|problem| problem.to_string().contains("whole page box"))
    );
}

fn set_front_bounds(facts: &mut TemplateFacts) {
    for panel in &mut facts.panels {
        if panel.role == Some(PanelRole::Front) {
            panel.bounds_pt = Some([488.0, 472.0, 880.0, 570.0]);
        }
    }
}

fn contract_slots(
    front: [f64; 4],
) -> Vec<crate::utilities::cover_template::TemplatePlaceholderFact> {
    use crate::utilities::cover_template::{
        FRONT_ARTWORK_FIELD, TemplatePlaceholderAnchor, TemplatePlaceholderFact,
        TemplatePlaceholderRole, WRAP_ARTWORK_FIELD,
    };
    vec![
        TemplatePlaceholderFact {
            field: FRONT_ARTWORK_FIELD.to_string(),
            role: TemplatePlaceholderRole::Image,
            anchor: TemplatePlaceholderAnchor::Item {
                id: 13,
                bounds_pt: Some(front),
            },
        },
        TemplatePlaceholderFact {
            field: WRAP_ARTWORK_FIELD.to_string(),
            role: TemplatePlaceholderRole::Image,
            anchor: TemplatePlaceholderAnchor::Item {
                id: 14,
                bounds_pt: Some([-9.0, -9.0, 909.0, 657.0]),
            },
        },
    ]
}

#[test]
fn the_barcode_is_placed_absolutely_after_a_trim_fit() {
    let baseline = read_template_baseline(six_by_nine(), 918.0, 648.0, &[432.0, 486.0]).unwrap();
    let mut settings = spec(SpineWidth::Direct { width_mm: 19.05 });
    settings.trim = PaperTrim {
        width_mm: 139.7,
        height_mm: 215.9,
    };
    let geometry = calculate_paperback_wrap(&settings).unwrap();
    let panels = [
        TemplatePanelFact {
            id: Some(8),
            name: "background".into(),
            kind: "rectangle".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Background),
            bounds_pt: Some([-9.0, -9.0, 927.0, 657.0]),
        },
        TemplatePanelFact {
            id: Some(48),
            name: "back".into(),
            kind: "group".into(),
            is_group: true,
            is_authored: true,
            role: Some(PanelRole::Back),
            bounds_pt: Some([0.0, 0.0, 432.0, 648.0]),
        },
        TemplatePanelFact {
            id: Some(49),
            name: "front".into(),
            kind: "group".into(),
            is_group: true,
            is_authored: true,
            role: Some(PanelRole::Front),
            bounds_pt: Some([486.0, 0.0, 918.0, 648.0]),
        },
        TemplatePanelFact {
            id: Some(50),
            name: "spine".into(),
            kind: "group".into(),
            is_group: true,
            is_authored: true,
            role: Some(PanelRole::Spine),
            bounds_pt: Some([432.0, 0.0, 486.0, 648.0]),
        },
        TemplatePanelFact {
            id: Some(51),
            name: "ISBN Barcode".into(),
            kind: "rectangle".into(),
            is_group: false,
            is_authored: true,
            role: None,
            bounds_pt: Some([42.5197, 573.8268, 157.5197, 633.8268]),
        },
    ];
    let plan = wrap_transform_plan(&baseline, &geometry, &panels, None).unwrap();
    let barcode = plan.barcode.expect("barcode slot");
    close(barcode.to_pt[0], mm_to_points(15.0));
    close(
        barcode.to_pt[1],
        mm_to_points(215.9) - mm_to_points(5.0) - 60.0,
    );
    close(barcode.to_pt[2], mm_to_points(15.0) + 115.0);
    close(barcode.to_pt[3], mm_to_points(215.9) - mm_to_points(5.0));
}

#[test]
fn a_trim_change_scales_the_spine_uniformly_and_centers_it_in_the_requested_spine() {
    let baseline = read_template_baseline(six_by_nine(), 918.0, 648.0, &[432.0, 486.0]).unwrap();
    let mut settings = spec(SpineWidth::Direct { width_mm: 28.28 });
    settings.trim = PaperTrim {
        width_mm: 148.0,
        height_mm: 210.0,
    };
    let geometry = calculate_paperback_wrap(&settings).unwrap();
    let panels = [
        TemplatePanelFact {
            id: Some(8),
            name: "background".into(),
            kind: "rectangle".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Background),
            bounds_pt: Some([-9.0, -9.0, 927.0, 657.0]),
        },
        TemplatePanelFact {
            id: Some(9),
            name: "back".into(),
            kind: "group".into(),
            is_group: true,
            is_authored: true,
            role: Some(PanelRole::Back),
            bounds_pt: Some([0.0, 0.0, 432.0, 648.0]),
        },
        TemplatePanelFact {
            id: Some(10),
            name: "front".into(),
            kind: "group".into(),
            is_group: true,
            is_authored: true,
            role: Some(PanelRole::Front),
            bounds_pt: Some([486.0, 0.0, 918.0, 648.0]),
        },
        TemplatePanelFact {
            id: Some(20),
            name: "spine".into(),
            kind: "group".into(),
            is_group: true,
            is_authored: true,
            role: Some(PanelRole::Spine),
            bounds_pt: Some([444.0, 6.0, 474.0, 645.0]),
        },
    ];

    let scale = (148.0_f64 / 152.4).min(210.0_f64 / 228.6);
    let target_center = mm_to_points(geometry.spine_panel.left + geometry.spine_width_mm / 2.0);
    let plan = wrap_transform_plan(&baseline, &geometry, &panels, None).unwrap();
    let spine = plan
        .fits
        .iter()
        .find(|fit| fit.role == PanelRole::Spine)
        .expect("spine fit");
    let fit_width = spine.to_pt[2] - spine.to_pt[0];
    let fit_height = spine.to_pt[3] - spine.to_pt[1];

    close(fit_width, 54.0 * scale);
    close(fit_height, 648.0 * scale);
    close(fit_width / fit_height, 54.0 / 648.0);
    close((spine.to_pt[0] + spine.to_pt[2]) / 2.0, target_center);
    assert!(fit_width < mm_to_points(geometry.spine_width_mm));

    let mut frames = vec![SpineFrame {
        name: "Spine Title".into(),
        rect: Rect {
            left: points_to_mm(444.0),
            top: points_to_mm(6.0),
            right: points_to_mm(474.0),
            bottom: points_to_mm(346.0),
        },
    }];
    fit_spine_frames(&mut frames, &plan);
    let title = frames[0].rect;
    close(
        (title.left + title.right) / 2.0,
        geometry.spine_panel.left + geometry.spine_width_mm / 2.0,
    );
    close(title.right - title.left, points_to_mm(30.0) * scale);
    close(title.bottom - title.top, points_to_mm(340.0) * scale);
}

#[test]
fn a_spine_shift_moves_frames_into_the_safe_area_before_checking() {
    let baseline = read_template_baseline(six_by_nine(), 900.0, 648.0, &[432.0, 468.0]).unwrap();
    let geometry = calculate_paperback_wrap(&spec(SpineWidth::Direct { width_mm: 19.05 })).unwrap();
    let panels = [
        TemplatePanelFact {
            id: Some(8),
            name: "background".into(),
            kind: "rectangle".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Background),
            bounds_pt: Some([-9.0, -9.0, 909.0, 657.0]),
        },
        TemplatePanelFact {
            id: Some(10),
            name: "front".into(),
            kind: "text frame".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Front),
            bounds_pt: Some([488.0, 472.0, 880.0, 570.0]),
        },
        TemplatePanelFact {
            id: Some(20),
            name: "spine".into(),
            kind: "text frame".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Spine),
            bounds_pt: Some([445.0, 89.0, 457.0, 493.0]),
        },
    ];
    let plan = wrap_transform_plan(&baseline, &geometry, &panels, None).unwrap();
    let mut frames = vec![SpineFrame {
        name: "spine".into(),
        rect: Rect {
            left: points_to_mm(445.0),
            top: points_to_mm(89.0),
            right: points_to_mm(457.0),
            bottom: points_to_mm(493.0),
        },
    }];
    assert_eq!(check_spine_frames(&geometry, &frames).len(), 1);

    fit_spine_frames(&mut frames, &plan);

    assert!(check_spine_frames(&geometry, &frames).is_empty());
}

#[test]
fn a_trim_change_keeps_narrow_spine_frames_inside_the_safe_area() {
    let baseline = read_template_baseline(six_by_nine(), 918.0, 648.0, &[432.0, 486.0]).unwrap();
    let mut settings = spec(SpineWidth::Direct { width_mm: 15.5 });
    settings.trim = PaperTrim {
        width_mm: 148.0,
        height_mm: 210.0,
    };
    settings.fold_safety_mm = 2.5;
    let geometry = calculate_paperback_wrap(&settings).unwrap();
    let panels = [
        TemplatePanelFact {
            id: Some(8),
            name: "background".into(),
            kind: "rectangle".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Background),
            bounds_pt: Some([-9.0, -9.0, 927.0, 657.0]),
        },
        TemplatePanelFact {
            id: Some(9),
            name: "back".into(),
            kind: "group".into(),
            is_group: true,
            is_authored: true,
            role: Some(PanelRole::Back),
            bounds_pt: Some([0.0, 0.0, 432.0, 648.0]),
        },
        TemplatePanelFact {
            id: Some(10),
            name: "front".into(),
            kind: "group".into(),
            is_group: true,
            is_authored: true,
            role: Some(PanelRole::Front),
            bounds_pt: Some([486.0, 0.0, 918.0, 648.0]),
        },
        TemplatePanelFact {
            id: Some(20),
            name: "spine".into(),
            kind: "group".into(),
            is_group: true,
            is_authored: true,
            role: Some(PanelRole::Spine),
            bounds_pt: Some([444.0, 6.0, 474.0, 645.0]),
        },
    ];
    let plan = wrap_transform_plan(&baseline, &geometry, &panels, None).unwrap();
    let mut frames = vec![
        SpineFrame {
            name: "Spine Title".into(),
            rect: Rect {
                left: points_to_mm(444.0),
                top: points_to_mm(6.0),
                right: points_to_mm(474.0),
                bottom: points_to_mm(346.0),
            },
        },
        SpineFrame {
            name: "Spine Author".into(),
            rect: Rect {
                left: points_to_mm(445.0),
                top: points_to_mm(444.0),
                right: points_to_mm(473.0),
                bottom: points_to_mm(644.0),
            },
        },
    ];

    fit_spine_frames(&mut frames, &plan);

    assert!(check_spine_frames(&geometry, &frames).is_empty());
}

#[test]
fn support_bounds_follow_the_fitted_text_and_its_gap() {
    let fitted = [45.0, 40.0, 387.0, 585.706];
    let padded = support_bounds_for(fitted, [44.0, 44.0, 44.0, 44.0]);

    assert_eq!(padded, [1.0, -4.0, 431.0, 629.706]);
}

#[test]
fn a_trim_change_keeps_the_authored_gap_in_the_back_group_space() {
    let baseline = read_template_baseline(six_by_nine(), 900.0, 648.0, &[432.0, 468.0]).unwrap();
    let mut settings = spec(SpineWidth::Direct { width_mm: 19.05 });
    settings.trim = PaperTrim {
        width_mm: 139.7,
        height_mm: 215.9,
    };
    let geometry = calculate_paperback_wrap(&settings).unwrap();
    let panels = [
        TemplatePanelFact {
            id: Some(8),
            name: "background".into(),
            kind: "rectangle".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Background),
            bounds_pt: Some([-9.0, -9.0, 909.0, 657.0]),
        },
        TemplatePanelFact {
            id: Some(12),
            name: crate::utilities::cover_template::BLURB_PANEL_NAME.into(),
            kind: "text frame".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Back),
            bounds_pt: Some([45.0, 40.0, 387.0, 600.0]),
        },
        TemplatePanelFact {
            id: Some(11),
            name: crate::utilities::cover_template::BLURB_SUPPORT_PANEL_NAME.into(),
            kind: "rectangle".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Back),
            bounds_pt: Some([1.0, -4.0, 431.0, 644.0]),
        },
        TemplatePanelFact {
            id: Some(20),
            name: "front-title".into(),
            kind: "text frame".into(),
            is_group: false,
            is_authored: true,
            role: Some(PanelRole::Front),
            bounds_pt: None,
        },
    ];

    let plan = wrap_transform_plan(&baseline, &geometry, &panels, None).unwrap();
    let support = plan.blurb_support.unwrap();
    let back = plan
        .fits
        .iter()
        .find(|fit| fit.role == PanelRole::Back)
        .unwrap();

    assert!((back.to_pt[2] - back.to_pt[0]) < (back.from_pt[2] - back.from_pt[0]));
    // The resize runs in the back group's local space, so the authored gap is
    // unchanged; the group's fit scales it visually with the text.
    assert_eq!(support.padding_pt, [44.0; 4]);
}
