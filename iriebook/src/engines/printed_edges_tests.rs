use super::*;
use crate::engines::print_cover::calculate_paperback_wrap;
use crate::utilities::print_cover::{
    Bleed, PaperTrim, PaperbackBinding, PaperbackWrapSpec, SpineWidth, mm_to_points,
};
use crate::utilities::printed_edges::PrintedEdge;

fn geometry(bleed_mm: f64) -> PaperbackWrapGeometry {
    calculate_paperback_wrap(&PaperbackWrapSpec {
        trim: PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        bleed: Bleed::all(bleed_mm),
        fold_safety_mm: 0.0,
        minimum_spine_lettering_mm: 0.0,
        binding: PaperbackBinding::PerfectBound,
        spine: SpineWidth::Direct { width_mm: 20.0 },
    })
    .unwrap()
}

#[test]
fn the_three_edges_use_the_trim_and_the_block_thickness() {
    let plan = printed_edges_plan(&geometry(3.0)).unwrap();

    assert_eq!(
        plan.pages.iter().map(|page| page.edge).collect::<Vec<_>>(),
        vec![PrintedEdge::Top, PrintedEdge::Side, PrintedEdge::Bottom]
    );
    assert_eq!(plan.page(PrintedEdge::Top).width_mm, 152.4);
    assert_eq!(plan.page(PrintedEdge::Top).height_mm, 20.0);
    assert_eq!(plan.page(PrintedEdge::Side).width_mm, 20.0);
    assert_eq!(plan.page(PrintedEdge::Side).height_mm, 228.6);
    assert_eq!(plan.page(PrintedEdge::Bottom).width_mm, 152.4);
    assert_eq!(plan.page(PrintedEdge::Bottom).height_mm, 20.0);
}

#[test]
fn bleed_wraps_every_page_and_leaves_the_trim_inside() {
    let plan = printed_edges_plan(&geometry(3.0)).unwrap();
    let top = plan.page(PrintedEdge::Top);
    let side = plan.page(PrintedEdge::Side);

    assert!((top.media_width_mm() - 158.4).abs() < 1e-9);
    assert!((top.media_height_mm() - 26.0).abs() < 1e-9);
    assert!((side.media_width_mm() - 26.0).abs() < 1e-9);
    assert!((side.media_height_mm() - 234.6).abs() < 1e-9);

    let frame = top.frame_bounds_points();
    assert!((frame[0] - mm_to_points(-3.0)).abs() < 1e-9);
    assert!((frame[1] - mm_to_points(-3.0)).abs() < 1e-9);
    assert!((frame[2] - mm_to_points(155.4)).abs() < 1e-9);
    assert!((frame[3] - mm_to_points(23.0)).abs() < 1e-9);

    let trim = top.trim_box_points();
    assert!((trim[0] - mm_to_points(3.0)).abs() < 1e-9);
    assert!((trim[1] - mm_to_points(3.0)).abs() < 1e-9);
    assert!((trim[2] - mm_to_points(155.4)).abs() < 1e-9);
    assert!((trim[3] - mm_to_points(23.0)).abs() < 1e-9);
}

#[test]
fn zero_bleed_is_allowed() {
    let plan = printed_edges_plan(&geometry(0.0)).unwrap();
    assert_eq!(plan.bleed_mm(), 0.0);
    assert_eq!(plan.page(PrintedEdge::Top).media_width_mm(), 152.4);
}

#[test]
fn non_uniform_bleed_is_refused() {
    let mut geometry = geometry(3.0);
    geometry.bleed.top_mm = 4.0;
    assert_eq!(
        printed_edges_plan(&geometry),
        Err(PrintedEdgesError::NonUniformBleed)
    );
}

#[test]
fn a_zero_thickness_is_refused() {
    let mut geometry = geometry(3.0);
    geometry.spine_width_mm = 0.0;
    assert_eq!(
        printed_edges_plan(&geometry),
        Err(PrintedEdgesError::InvalidEdgeSize)
    );
}
