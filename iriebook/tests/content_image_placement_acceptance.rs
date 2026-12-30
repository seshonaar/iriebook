//! Independent core acceptance for publisher-owned content-image page
//! placement vocabulary, manifest mapping, copyable directive isolation, and
//! published chapter target validation.

use iriebook::engines::format_content_image_directive_with_layout;
use iriebook::engines::text_processing::markdown_transform::{
    content_image_manuscript_structure, validate_content_image_placement,
};
use iriebook::utilities::content_image_layout::{
    ContentImageAnchor, ContentImageLayoutSettings, ContentImagePageContainer,
    ContentImagePlacement, format_content_image_layout_manifest,
    parse_content_image_layout_manifest,
};
use std::collections::BTreeMap;

const MANUSCRIPT: &str = "\
# Synthetic Book

### *For my family*

## Prologue

Prologue prose.

## Chapter 7

Chapter prose.

## Epilogue

Epilogue prose.
";

fn placed(placement: ContentImagePlacement) -> ContentImageLayoutSettings {
    ContentImageLayoutSettings {
        page_break: true,
        placement: Some(placement),
        ..ContentImageLayoutSettings::default()
    }
}

#[test]
fn placement_settings_normalize_serialize_and_stay_out_of_copyable_directive() {
    let after = ContentImageLayoutSettings {
        description: Some("  After dedication  ".to_string()),
        width: Some(" 60% ".to_string()),
        anchor: Some(ContentImageAnchor::TopLeft),
        page_break: true,
        page_container: ContentImagePageContainer::PrintableArea,
        placement: Some(ContentImagePlacement::AfterDedication),
        ..ContentImageLayoutSettings::default()
    }
    .normalized()
    .unwrap();
    assert_eq!(after.description.as_deref(), Some("After dedication"));
    assert_eq!(after.width.as_deref(), Some("60%"));
    assert_eq!(after.anchor, Some(ContentImageAnchor::TopLeft));
    assert!(after.page_break);
    assert_eq!(
        after.placement,
        Some(ContentImagePlacement::AfterDedication)
    );
    assert!(!after.is_empty());

    let before = placed(ContentImagePlacement::BeforeChapter {
        chapter: 2,
        title: "  Chapter  1  ".to_string(),
    })
    .normalized()
    .unwrap();
    assert_eq!(
        before.placement,
        Some(ContentImagePlacement::BeforeChapter {
            chapter: 2,
            title: "Chapter  1".to_string(),
        })
    );

    let invalid = [
        (
            ContentImageLayoutSettings {
                page_break: false,
                placement: Some(ContentImagePlacement::AfterDedication),
                ..ContentImageLayoutSettings::default()
            },
            "page placement can only be set when page break is selected",
        ),
        (
            placed(ContentImagePlacement::BeforeChapter {
                chapter: 0,
                title: "Prologue".to_string(),
            }),
            "chapter must be at least 1",
        ),
        (
            placed(ContentImagePlacement::BeforeChapter {
                chapter: 1,
                title: "   ".to_string(),
            }),
            "chapter title cannot be empty",
        ),
        (
            placed(ContentImagePlacement::BeforeChapter {
                chapter: 1,
                title: "Bad\nTitle".to_string(),
            }),
            "chapter title cannot be empty or contain line breaks and control characters",
        ),
    ];
    for (settings, expected) in invalid {
        let error = settings.normalized().unwrap_err().to_string();
        assert!(
            error.contains(expected),
            "expected {expected:?} in error: {error}"
        );
    }

    let yaml_after = serde_yaml::to_string(&ContentImagePlacement::AfterDedication).unwrap();
    assert!(
        yaml_after.contains("slot: after-dedication"),
        "{yaml_after}"
    );
    let yaml_before = serde_yaml::to_string(&ContentImagePlacement::BeforeChapter {
        chapter: 2,
        title: "Chapter 1".to_string(),
    })
    .unwrap();
    assert!(
        yaml_before.contains("slot: before-chapter"),
        "{yaml_before}"
    );
    assert!(yaml_before.contains("chapter: 2"), "{yaml_before}");
    assert!(yaml_before.contains("title: Chapter 1"), "{yaml_before}");
    assert!(serde_yaml::from_str::<ContentImagePlacement>("slot: after-dedication").is_ok());
    assert!(
        serde_yaml::from_str::<ContentImagePlacement>(
            "slot: before-chapter\nchapter: 2\ntitle: Chapter 1"
        )
        .is_ok()
    );

    let chapter_one_a = ContentImagePlacement::BeforeChapter {
        chapter: 1,
        title: "Prologue".to_string(),
    };
    let chapter_one_b = ContentImagePlacement::BeforeChapter {
        chapter: 1,
        title: "Old title snapshot".to_string(),
    };
    let chapter_two = ContentImagePlacement::BeforeChapter {
        chapter: 2,
        title: "Chapter 1".to_string(),
    };
    assert!(
        ContentImagePlacement::AfterDedication
            .occupies_same_slot(&ContentImagePlacement::AfterDedication)
    );
    assert!(!ContentImagePlacement::AfterDedication.occupies_same_slot(&chapter_one_a));
    assert!(chapter_one_a.occupies_same_slot(&chapter_one_b));
    assert!(!chapter_one_a.occupies_same_slot(&chapter_two));

    let directive = format_content_image_directive_with_layout("images/map.png", &after);
    assert_eq!(
        directive,
        "[IMAGE: images/map.png | After dedication]{width=60% anchor=top-left .page-break .printable-area}"
    );
    assert!(!directive.contains("placement"));
    assert!(!directive.contains("after-dedication"));
    assert!(!directive.contains("chapter"));

    let before_directive = format_content_image_directive_with_layout(
        "images/map.png",
        &ContentImageLayoutSettings {
            description: Some("Before chapter".to_string()),
            placement: Some(ContentImagePlacement::BeforeChapter {
                chapter: 2,
                title: "Chapter 1".to_string(),
            }),
            page_break: true,
            ..ContentImageLayoutSettings::default()
        },
    );
    assert_eq!(
        before_directive,
        "[IMAGE: images/map.png | Before chapter]{.page-break .full-page}"
    );
    assert!(!before_directive.contains("before-chapter"));
    assert!(!before_directive.contains("Chapter 1"));
}

#[test]
fn placement_manifest_round_trips_sparse_v1_and_rejects_invalid_shapes() {
    let mut entries = BTreeMap::new();
    entries.insert(
        "images/after.png".to_string(),
        ContentImageLayoutSettings {
            description: Some("After dedication".to_string()),
            width: Some("60%".to_string()),
            anchor: Some(ContentImageAnchor::TopLeft),
            page_container: ContentImagePageContainer::PrintableArea,
            ..placed(ContentImagePlacement::AfterDedication)
        },
    );
    entries.insert(
        "images/before.png".to_string(),
        placed(ContentImagePlacement::BeforeChapter {
            chapter: 2,
            title: "Prologue".to_string(),
        }),
    );

    let yaml = format_content_image_layout_manifest(&entries).unwrap();
    assert_eq!(
        yaml,
        "# Content image layout settings for this book.\nversion: 1\nimages:\n  images/after.png:\n    description: After dedication\n    width: 60%\n    anchor: top-left\n    page_break: true\n    page_container: printable-area\n    placement:\n      slot: after-dedication\n  images/before.png:\n    page_break: true\n    placement:\n      slot: before-chapter\n      chapter: 2\n      title: Prologue\n"
    );
    let parsed = parse_content_image_layout_manifest(&yaml).unwrap();
    assert_eq!(parsed, entries);

    let invalid_manifests = [
        (
            "version: 1\nimages:\n  images/map.png:\n    placement:\n      slot: after-dedication\n",
            "page placement can only be set when page break is selected",
        ),
        (
            "version: 1\nimages:\n  images/map.png:\n    page_break: false\n    placement:\n      slot: after-dedication\n",
            "page placement can only be set when page break is selected",
        ),
        (
            "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    placement:\n      slot: before-chapter\n      chapter: 0\n      title: Prologue\n",
            "chapter must be at least 1",
        ),
        (
            "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    placement:\n      slot: before-chapter\n      chapter: 1\n      title: ''\n",
            "chapter title cannot be empty",
        ),
        (
            "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    placement:\n      slot: before-cover\n",
            "unknown variant",
        ),
        (
            "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    placement:\n      slot: after-dedication\n      extra: true\n",
            "unknown field",
        ),
        (
            "version: 1\nimages:\n  images/map.png:\n    placement:\n      slot: before-chapter\n      chapter: 1\n",
            "missing field `title`",
        ),
    ];
    for (manifest, expected) in invalid_manifests {
        let error = parse_content_image_layout_manifest(manifest).unwrap_err();
        assert!(
            error.contains(expected),
            "expected {expected:?} for manifest:\n{manifest}\nerror: {error}"
        );
    }

    let empty = ContentImageLayoutSettings {
        page_break: true,
        placement: None,
        ..ContentImageLayoutSettings::default()
    };
    assert!(!empty.is_empty());
    let mut only_page_break = BTreeMap::new();
    only_page_break.insert("images/plain.png".to_string(), empty);
    let yaml = format_content_image_layout_manifest(&only_page_break).unwrap();
    assert!(!yaml.contains("placement"), "{yaml}");
    assert!(!yaml.contains("slot"), "{yaml}");
}

#[test]
fn manuscript_structure_uses_published_chapter_titles_and_validates_targets() {
    let structure = content_image_manuscript_structure(MANUSCRIPT);
    assert!(structure.has_dedication);
    assert_eq!(
        structure.chapters,
        vec!["Prologue", "Chapter 1", "Epilogue"]
    );

    let no_dedication = content_image_manuscript_structure("## Prologue\n\nText.\n");
    assert!(!no_dedication.has_dedication);
    assert_eq!(no_dedication.chapters, vec!["Prologue"]);

    let empty = content_image_manuscript_structure("Plain prose only.\n");
    assert!(empty.chapters.is_empty());
    assert!(!empty.has_dedication);

    validate_content_image_placement(
        "images/before.png",
        &ContentImagePlacement::BeforeChapter {
            chapter: 2,
            title: "Chapter 1".to_string(),
        },
        &structure,
    )
    .unwrap();
    validate_content_image_placement(
        "images/before.png",
        &ContentImagePlacement::BeforeChapter {
            chapter: 3,
            title: "  Epilogue  ".to_string(),
        },
        &structure,
    )
    .unwrap();
    validate_content_image_placement(
        "images/after.png",
        &ContentImagePlacement::AfterDedication,
        &structure,
    )
    .unwrap();

    let missing_dedication = validate_content_image_placement(
        "images/after.png",
        &ContentImagePlacement::AfterDedication,
        &no_dedication,
    )
    .unwrap_err()
    .to_string();
    assert!(
        missing_dedication.contains("no dedication page"),
        "{missing_dedication}"
    );

    let out_of_range = validate_content_image_placement(
        "images/late.png",
        &ContentImagePlacement::BeforeChapter {
            chapter: 3,
            title: "Chapter 2".to_string(),
        },
        &no_dedication,
    )
    .unwrap_err()
    .to_string();
    assert!(
        out_of_range.contains("manuscript has 1 chapters"),
        "{out_of_range}"
    );
    assert!(
        out_of_range.contains("chapter 3"),
        "error should name the target chapter: {out_of_range}"
    );

    let stale = validate_content_image_placement(
        "images/stale.png",
        &ContentImagePlacement::BeforeChapter {
            chapter: 2,
            title: "Old Title".to_string(),
        },
        &structure,
    )
    .unwrap_err()
    .to_string();
    assert!(stale.contains("Old Title"), "{stale}");
    assert!(stale.contains("now 'Chapter 1'"), "{stale}");

    let zero = validate_content_image_placement(
        "images/zero.png",
        &ContentImagePlacement::BeforeChapter {
            chapter: 0,
            title: "Prologue".to_string(),
        },
        &structure,
    )
    .unwrap_err()
    .to_string();
    assert!(zero.contains("chapter 0"), "{zero}");
}
