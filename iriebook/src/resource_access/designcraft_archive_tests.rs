use super::*;
use crate::utilities::cover_template::{
    FRONT_ARTWORK_FIELD, TemplatePlaceholderAnchor, TemplatePlaceholderRole, WRAP_ARTWORK_FIELD,
};
use serde_json::{Value, json};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

#[test]
fn placeholders_read_item_bounds_from_the_frame_path() {
    let document = json!({
        "spreads": [{"items": [
            {"id": 13, "path": {"subpaths": [{"anchors": [
                {"p": [10.0, 20.0]},
                {"p": [110.0, 20.0]},
                {"p": [110.0, 220.0]},
                {"p": [10.0, 220.0]}
            ]}]}}
        ]}],
        "dataMerge": {"placeholders": [
            {"field": "FrontArtwork", "role": "image", "anchor": {"kind": "item", "id": 13}},
            {"field": "Title", "role": "text", "anchor": {"kind": "text", "story": 7, "start": 0, "end": 9}}
        ]}
    });

    let placeholders = document_placeholders(&document);
    assert_eq!(placeholders.len(), 2);
    assert_eq!(placeholders[0].field, "FrontArtwork");
    assert_eq!(placeholders[0].role, TemplatePlaceholderRole::Image);
    match &placeholders[0].anchor {
        TemplatePlaceholderAnchor::Item { id, bounds_pt } => {
            assert_eq!(*id, 13);
            assert_eq!(*bounds_pt, Some([10.0, 20.0, 110.0, 220.0]));
        }
        other => panic!("unexpected anchor {other:?}"),
    }
    assert_eq!(placeholders[1].role, TemplatePlaceholderRole::Text);
}

#[test]
fn the_bundled_starter_binds_both_image_slots_over_the_contract_areas() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/cover-starter.designcraft");
    let archive = validate_template_archive(&path).unwrap();

    let slot = |field: &str| {
        archive
            .placeholders
            .iter()
            .find(|placeholder| placeholder.field == field)
            .unwrap_or_else(|| panic!("starter does not bind {field}"))
    };

    match &slot(FRONT_ARTWORK_FIELD).anchor {
        TemplatePlaceholderAnchor::Item { bounds_pt, .. } => {
            let bounds = bounds_pt.expect("front slot bounds");
            assert_eq!(bounds, [477.0, -9.0, 927.0, 657.0]);
        }
        other => panic!("unexpected front anchor {other:?}"),
    }
    match &slot(WRAP_ARTWORK_FIELD).anchor {
        TemplatePlaceholderAnchor::Item { bounds_pt, .. } => {
            let bounds = bounds_pt.expect("wrap slot bounds");
            assert_eq!(bounds, [-9.0, -9.0, 927.0, 657.0]);
        }
        other => panic!("unexpected wrap anchor {other:?}"),
    }
    assert_eq!(
        slot(FRONT_ARTWORK_FIELD).role,
        TemplatePlaceholderRole::Image
    );
    assert_eq!(
        slot(WRAP_ARTWORK_FIELD).role,
        TemplatePlaceholderRole::Image
    );
}

fn bundled_starter_document() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/cover-starter.designcraft");
    let file = File::open(&path).unwrap();
    let mut archive = ZipArchive::new(file).unwrap();
    let mut text = String::new();
    archive
        .by_name("document.json")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn the_bundled_starter_does_not_stroke_the_back_panel() {
    let document = bundled_starter_document();
    let items = document["spreads"][0]["items"].as_array().unwrap();
    let back = items.iter().find(|item| item["name"] == "back").unwrap();
    let panel = back["content"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == "Back panel")
        .unwrap();

    assert_eq!(
        panel["stroke"]["swatch"], "[None]",
        "Back panel must not draw a border around the back cover"
    );
}

#[test]
fn the_bundled_starter_justifies_the_blurb_with_paragraph_spacing() {
    let document = bundled_starter_document();
    let style = document["styles"]["paragraph"]
        .as_array()
        .unwrap()
        .iter()
        .find(|style| style["name"] == "Back Blurb")
        .unwrap();

    assert_eq!(style["para"]["align"], "leftJustified");
    assert_eq!(style["para"]["spaceAfter"], 8.0);
}

#[test]
fn the_bundled_starter_paints_the_blurb_in_the_title_gold() {
    let document = bundled_starter_document();
    let styles = document["styles"]["paragraph"].as_array().unwrap();
    let style = |name: &str| {
        styles
            .iter()
            .find(|style| style["name"] == name)
            .unwrap_or_else(|| panic!("missing paragraph style {name}"))
    };
    let title_gold = &style("Title")["chars"]["stroke"];
    let blurb = style("Back Blurb");

    assert_ne!(title_gold, "[None]", "the title must keep its gold stroke");
    assert_eq!(
        blurb["chars"]["fill"], *title_gold,
        "the blurb must use the same gold as the title stroke"
    );
}

#[test]
fn the_bundled_starter_stacks_the_volume_line_above_the_title_in_one_story() {
    let document = bundled_starter_document();
    let stories = document["stories"].as_object().unwrap();
    let volume_stories: Vec<&Value> = stories
        .values()
        .filter(|story| {
            story["text"]
                .as_str()
                .is_some_and(|text| text.contains("<<VolumeDisplay>>"))
        })
        .collect();

    assert_eq!(
        volume_stories.len(),
        1,
        "the volume line must live in one front story so a wrapped title pushes it up"
    );
    let story = volume_stories[0];
    assert_eq!(
        story["text"], "<<VolumeDisplay>>\n<<VolumeDisplay>>\n<<Title>>",
        "the volume shadow and gold line must stay above the title paragraph"
    );
    assert_eq!(story["paras"][0]["style"], "Volume Shadow");
    assert_eq!(story["paras"][1]["style"], "Volume");
    assert_eq!(story["paras"][2]["style"], "Title");
}

#[test]
fn the_bundled_starter_authors_a_feathered_support_panel_behind_the_blurb() {
    let document = bundled_starter_document();
    let back = document["spreads"][0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == "back")
        .unwrap();
    let children = back["content"]["items"].as_array().unwrap();
    let frame = |name: &str| {
        children
            .iter()
            .find(|item| item["name"] == name)
            .unwrap_or_else(|| panic!("missing {name}"))
    };
    let blurb = frame("Back Blurb");
    let support = frame("Back Blurb Support");

    assert_eq!(support["fill"]["swatch"], "[Black]");
    let opacity = support["opacity"].as_f64().unwrap();
    assert!((opacity - 0.4).abs() < 1e-6, "opacity was {opacity}");
    assert_eq!(support["effects"]["feather"].as_f64(), Some(44.0));
    assert_eq!(support["stroke"]["swatch"], "[None]");
    assert_eq!(
        blurb["content"]["options"]["autoSize"], "off",
        "the merge stage fits the blurb before the support is resized"
    );
    assert!(
        blurb["effects"].get("outerGlow").is_none(),
        "the blurb glow was rejected"
    );

    let bounds = |item: &Value| {
        let anchors = item["path"]["subpaths"][0]["anchors"].as_array().unwrap();
        [
            anchors[0]["p"][0].as_f64().unwrap(),
            anchors[0]["p"][1].as_f64().unwrap(),
            anchors[2]["p"][0].as_f64().unwrap(),
            anchors[2]["p"][1].as_f64().unwrap(),
        ]
    };
    let text = bounds(blurb);
    let panel = bounds(support);
    assert_eq!(
        [
            text[0] - panel[0],
            text[1] - panel[1],
            panel[2] - text[2],
            panel[3] - text[3]
        ],
        [44.0, 44.0, 44.0, 44.0]
    );
}
