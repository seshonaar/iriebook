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

fn text_frame_for_story<'a>(items: &'a [Value], story: u64) -> Option<&'a Value> {
    for item in items {
        let content = &item["content"];
        if content["type"] == "text" && content["story"].as_u64() == Some(story) {
            return Some(item);
        }
        if let Some(nested) = content["items"].as_array() {
            if let Some(found) = text_frame_for_story(nested, story) {
                return Some(found);
            }
        }
    }
    None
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
fn the_bundled_starter_gives_the_blurb_a_dark_gold_outer_glow() {
    let document = bundled_starter_document();
    let placeholder = document["dataMerge"]["placeholders"]
        .as_array()
        .unwrap()
        .iter()
        .find(|placeholder| placeholder["field"] == "Blurb")
        .expect("Blurb placeholder");
    let story = placeholder["anchor"]["story"].as_u64().unwrap();
    let frame = text_frame_for_story(document["spreads"][0]["items"].as_array().unwrap(), story)
        .expect("Blurb text frame");
    let glow = &frame["effects"]["outerGlow"];

    assert_eq!(glow["on"], true);
    assert_eq!(glow["color"], "Dark Gold");
    assert_eq!(glow["opacity"].as_f64(), Some(1.0));
    assert_eq!(glow["size"].as_f64(), Some(80.0));
    assert_eq!(glow["spread"].as_f64(), Some(40.0));
    assert_eq!(glow["mode"], "Normal");

    let blurb = document["styles"]["paragraph"]
        .as_array()
        .unwrap()
        .iter()
        .find(|style| style["name"] == "Back Blurb")
        .unwrap();
    assert_eq!(blurb["chars"]["fill"], "Bright Gold");
    assert_eq!(blurb["chars"]["strokeWeight"].as_f64(), Some(0.0));

    let dark_gold = document["swatches"]
        .as_array()
        .unwrap()
        .iter()
        .find(|swatch| swatch["name"] == "Dark Gold")
        .expect("Dark Gold swatch");
    assert_eq!(dark_gold["value"]["kind"], "color");
    assert_eq!(dark_gold["value"]["color"]["model"], "cmyk");
    assert_eq!(dark_gold["value"]["color"]["c"].as_f64(), Some(0.0));
    assert_eq!(dark_gold["value"]["color"]["m"].as_f64(), Some(0.40));
    assert_eq!(dark_gold["value"]["color"]["k"].as_f64(), Some(0.55));
    assert_eq!(dark_gold["value"]["color"]["y"].as_f64(), Some(0.90));
}
