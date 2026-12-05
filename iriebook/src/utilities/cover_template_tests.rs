use super::*;
use crate::utilities::print_cover::PanelRole;

fn panel(id: u64, name: &str, bounds: [f64; 4]) -> TemplatePanelFact {
    TemplatePanelFact {
        id: Some(id),
        name: name.to_string(),
        kind: "<rectangle>".to_string(),
        is_group: false,
        is_authored: true,
        role: Some(PanelRole::Back),
        bounds_pt: Some(bounds),
    }
}

#[test]
fn the_authored_gap_between_the_blurb_and_its_support_becomes_the_padding() {
    let panels = [
        panel(12, BLURB_PANEL_NAME, [45.0, 40.0, 387.0, 600.0]),
        panel(11, BLURB_SUPPORT_PANEL_NAME, [1.0, -4.0, 431.0, 644.0]),
    ];

    let support = blurb_support(&panels).unwrap();

    assert_eq!(support.text_id, 12);
    assert_eq!(support.support_id, 11);
    assert_eq!(support.padding_pt, [44.0, 44.0, 44.0, 44.0]);
}

#[test]
fn a_design_without_a_support_panel_keeps_the_plain_blurb() {
    let panels = [panel(12, BLURB_PANEL_NAME, [45.0, 40.0, 387.0, 600.0])];

    assert_eq!(blurb_support(&panels), None);
}

#[test]
fn a_pair_without_geometry_is_not_used() {
    let mut text = panel(12, BLURB_PANEL_NAME, [0.0; 4]);
    text.bounds_pt = None;
    let panels = [
        text,
        panel(11, BLURB_SUPPORT_PANEL_NAME, [1.0, -4.0, 431.0, 644.0]),
    ];

    assert_eq!(blurb_support(&panels), None);
}
