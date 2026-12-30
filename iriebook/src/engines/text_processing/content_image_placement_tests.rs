use super::*;
use crate::utilities::content_image_layout::{ContentImagePageContainer, ContentImagePlacement};

fn settings(placement: ContentImagePlacement, with_page_break: bool) -> ContentImageLayoutSettings {
    ContentImageLayoutSettings {
        page_break: with_page_break,
        placement: Some(placement),
        ..ContentImageLayoutSettings::default()
    }
}

fn manuscript() -> &'static str {
    "### *For someone*

## Prologue

Prologue text.

## Chapter 7

Chapter text.
"
}

#[test]
fn derives_published_chapter_structure_including_unnumbered_openings() {
    let structure = content_image_manuscript_structure(manuscript());
    assert_eq!(structure.chapters, vec!["Prologue", "Chapter 1"]);
    assert!(structure.has_dedication);

    let no_dedication = content_image_manuscript_structure("## Prologue\n\nText.\n");
    assert_eq!(no_dedication.chapters, vec!["Prologue"]);
    assert!(!no_dedication.has_dedication);
}

#[test]
fn injects_manifest_placed_images_at_their_semantic_slots() {
    let entries = BTreeMap::from([
        (
            "images/after.png".to_string(),
            ContentImageLayoutSettings {
                description: Some("After dedication".to_string()),
                width: Some("60%".to_string()),
                anchor: Some(crate::utilities::content_image_layout::ContentImageAnchor::TopLeft),
                page_container: ContentImagePageContainer::PrintableArea,
                ..settings(ContentImagePlacement::AfterDedication, true)
            },
        ),
        (
            "images/prologue.png".to_string(),
            settings(
                ContentImagePlacement::BeforeChapter {
                    chapter: 1,
                    title: "Prologue".to_string(),
                },
                true,
            ),
        ),
        (
            "images/chapter one.png".to_string(),
            settings(
                ContentImagePlacement::BeforeChapter {
                    chapter: 2,
                    title: "Chapter 1".to_string(),
                },
                true,
            ),
        ),
    ]);

    let transformed =
        transform_with_content_image_placements(manuscript(), None, &entries).unwrap();
    let after_dedication_heading = transformed
        .find("# {.content-image-page .unnumbered .unlisted}")
        .unwrap();
    let after_image = transformed
        .find("![After dedication](images/after.png){width=60% anchor=top-left .page-break .printable-area}")
        .unwrap();
    let prologue_image = transformed
        .find("![](images/prologue.png){.page-break .full-page}")
        .unwrap();
    let prologue_heading = transformed.find("# Prologue").unwrap();
    let chapter_image = transformed
        .find("![](<images/chapter one.png>){.page-break .full-page}")
        .unwrap();
    let chapter_heading = transformed.find("# Chapter 1").unwrap();

    assert!(after_dedication_heading < after_image);
    assert_eq!(
        transformed
            .matches("<!-- IRIE_CONTENT_IMAGE_SLOT: after-dedication -->")
            .count(),
        1
    );
    assert_eq!(
        transformed
            .matches("<!-- IRIE_CONTENT_IMAGE_SLOT: before-chapter -->")
            .count(),
        2
    );
    assert!(after_image < prologue_image);
    assert!(prologue_image < prologue_heading);
    assert!(prologue_heading < chapter_image);
    assert!(chapter_image < chapter_heading);
}

#[test]
fn leaves_unplaced_transformation_unchanged() {
    let entries = BTreeMap::new();
    assert_eq!(
        transform_with_content_image_placements(manuscript(), None, &entries).unwrap(),
        transform_impl(manuscript(), None)
    );
}

#[test]
fn rejects_missing_dedication_out_of_range_stale_and_duplicate_slots() {
    let no_dedication = "## Prologue\n\nText.\n";
    let after = BTreeMap::from([(
        "images/after.png".to_string(),
        settings(ContentImagePlacement::AfterDedication, true),
    )]);
    let error = transform_with_content_image_placements(no_dedication, None, &after)
        .unwrap_err()
        .to_string();
    assert!(error.contains("no dedication page"), "{error}");

    let out_of_range = BTreeMap::from([(
        "images/late.png".to_string(),
        settings(
            ContentImagePlacement::BeforeChapter {
                chapter: 3,
                title: "Chapter 2".to_string(),
            },
            true,
        ),
    )]);
    let error = transform_with_content_image_placements(manuscript(), None, &out_of_range)
        .unwrap_err()
        .to_string();
    assert!(error.contains("2 chapters"), "{error}");

    let stale = BTreeMap::from([(
        "images/stale.png".to_string(),
        settings(
            ContentImagePlacement::BeforeChapter {
                chapter: 2,
                title: "Old Title".to_string(),
            },
            true,
        ),
    )]);
    let error = transform_with_content_image_placements(manuscript(), None, &stale)
        .unwrap_err()
        .to_string();
    assert!(error.contains("now 'Chapter 1'"), "{error}");

    let duplicates = BTreeMap::from([
        (
            "images/one.png".to_string(),
            settings(ContentImagePlacement::AfterDedication, true),
        ),
        (
            "images/two.png".to_string(),
            settings(ContentImagePlacement::AfterDedication, true),
        ),
    ]);
    let error = transform_with_content_image_placements(manuscript(), None, &duplicates)
        .unwrap_err()
        .to_string();
    assert!(error.contains("already assigned"), "{error}");

    let invalid = BTreeMap::from([(
        "images/invalid.png".to_string(),
        settings(ContentImagePlacement::AfterDedication, false),
    )]);
    assert!(transform_with_content_image_placements(manuscript(), None, &invalid).is_err());
}
