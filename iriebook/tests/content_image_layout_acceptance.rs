//! Independent acceptance for content-image layout settings, the sparse v1
//! manifest schema, and core-generated directive attributes.
//!
//! Pins contract validation/normalization (descriptions, positive dimensions
//! with supported units, blank omission, page break), the sparse YAML manifest
//! round-trip and refusal of malformed/non-sparse data, and the documented
//! description-then-width-height-class directive order.

use iriebook::engines::{
    format_content_image_directive, format_content_image_directive_with_layout,
};
use iriebook::utilities::content_image_layout::{
    CONTENT_IMAGE_FULL_PAGE_CLASS, CONTENT_IMAGE_FULL_PAGE_FIT_CLASS,
    CONTENT_IMAGE_PAGE_BREAK_CLASS, CONTENT_IMAGES_MANIFEST_FILE, CONTENT_IMAGES_MANIFEST_VERSION,
    ContentImageAnchor, ContentImageLayoutSettings, ContentImagePageContainer,
    ContentImagePageFill, format_content_image_layout_manifest,
    parse_content_image_layout_manifest,
};
use std::collections::BTreeMap;

fn settings(
    description: Option<&str>,
    width: Option<&str>,
    height: Option<&str>,
    page_break: bool,
) -> ContentImageLayoutSettings {
    ContentImageLayoutSettings {
        description: description.map(str::to_string),
        width: width.map(str::to_string),
        height: height.map(str::to_string),
        anchor: None,
        page_break,
        placement: None,
        ..ContentImageLayoutSettings::default()
    }
}

fn full_page(
    description: Option<&str>,
    width: Option<&str>,
    height: Option<&str>,
    fit: bool,
) -> ContentImageLayoutSettings {
    ContentImageLayoutSettings {
        page_container: ContentImagePageContainer::FullPage,
        page_fill: fit.then_some(ContentImagePageFill::Fit),
        ..settings(description, width, height, true)
    }
}

#[test]
fn layout_settings_trim_normalize_and_reject_invalid_choices() {
    assert_eq!(CONTENT_IMAGES_MANIFEST_FILE, "content-images.yaml");
    assert_eq!(CONTENT_IMAGES_MANIFEST_VERSION, 1);
    assert_eq!(CONTENT_IMAGE_PAGE_BREAK_CLASS, "page-break");

    let normalized = settings(Some("  The old city  "), Some(" 60% "), Some(" 2IN "), true)
        .normalized()
        .unwrap();
    assert_eq!(
        normalized,
        settings(Some("The old city"), Some("60%"), Some("2in"), true)
    );
    assert_eq!(
        settings(None, None, None, false).normalized().unwrap(),
        settings(None, None, None, false)
    );
    assert!(
        settings(Some("   "), Some(" \t"), Some(""), false)
            .normalized()
            .unwrap()
            .is_empty()
    );
    assert!(
        !settings(None, None, None, true)
            .normalized()
            .unwrap()
            .is_empty(),
        "page break alone is an explicit layout choice"
    );

    for (input, expected) in [
        ("60%", "60%"),
        ("0.5in", "0.5in"),
        (".5in", ".5in"),
        ("2IN", "2in"),
        ("12.5cm", "12.5cm"),
        ("10mm", "10mm"),
        ("14pt", "14pt"),
        ("320px", "320px"),
        ("1.25em", "1.25em"),
        ("2REM", "2rem"),
    ] {
        let normalized = settings(None, Some(input), None, false)
            .normalized()
            .unwrap();
        assert_eq!(normalized.width.as_deref(), Some(expected));
        assert_eq!(normalized.height, None);
    }

    for description in [
        "Old]city",
        "line\nbreak",
        "line\rbreak",
        "tab\there",
        "bell\u{0007}",
        "delete\u{007f}",
    ] {
        let error = settings(Some(description), None, None, false)
            .normalized()
            .unwrap_err()
            .to_string();
        assert!(error.contains("description"), "{description:?}: {error}");
    }

    for dimension in [
        "abc",
        "60",
        "0%",
        "0.0in",
        "-10%",
        "60 %",
        "60pct",
        "60pxx",
        "60in extra",
        "NaN%",
        "infpx",
        "1e2%",
        "+2in",
    ] {
        let width_error = settings(None, Some(dimension), None, false)
            .normalized()
            .unwrap_err()
            .to_string();
        assert!(
            width_error.contains("width") || width_error.contains("Width"),
            "width {dimension:?}: {width_error}"
        );
        let height_error = settings(None, None, Some(dimension), false)
            .normalized()
            .unwrap_err()
            .to_string();
        assert!(
            height_error.contains("height") || height_error.contains("Height"),
            "height {dimension:?}: {height_error}"
        );
    }
}

#[test]
fn v1_manifest_formats_sparse_entries_and_round_trips() {
    let entries = BTreeMap::from([
        (
            "images/map.png".to_string(),
            settings(Some("The old city"), Some("60%"), Some("2in"), true),
        ),
        (
            "images/nested/chart.jpg".to_string(),
            settings(None, Some("50%"), None, false),
        ),
        (
            "images/ornament.svg".to_string(),
            settings(None, None, None, true),
        ),
    ]);

    let yaml = format_content_image_layout_manifest(&entries).unwrap();
    assert!(yaml.contains("version: 1"), "{yaml}");
    assert!(yaml.contains("images/map.png:"));
    assert!(yaml.contains("description: The old city"));
    assert!(yaml.contains("width: 60%"));
    assert!(yaml.contains("height: 2in"));
    assert!(yaml.contains("page_break: true"));
    assert!(yaml.contains("images/ornament.svg:"));
    assert!(!yaml.contains("description: null"), "{yaml}");
    assert!(!yaml.contains("width: null"), "{yaml}");
    assert!(!yaml.contains("height: null"), "{yaml}");
    assert!(!yaml.contains("page_break: false"), "{yaml}");
    assert_eq!(parse_content_image_layout_manifest(&yaml).unwrap(), entries);

    let parsed = parse_content_image_layout_manifest(
        "version: 1\nimages:\n  images/map.png:\n    description: '  Map  '\n    width: 2IN\n    height: .5CM\n    page_break: true\n",
    )
    .unwrap();
    assert_eq!(
        parsed.get("images/map.png"),
        Some(&settings(Some("Map"), Some("2in"), Some(".5cm"), true))
    );

    let empty = format_content_image_layout_manifest(&BTreeMap::new()).unwrap();
    assert!(empty.contains("version: 1"));
    assert!(
        parse_content_image_layout_manifest(&empty)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn manifest_rejects_invalid_yaml_versions_fields_paths_values_and_empty_entries() {
    for yaml in [
        "not: [valid\n",
        "images: {}\n",
        "version: 2\nimages: {}\n",
        "version: 0\nimages: {}\n",
        "version: 1\nextra: true\nimages: {}\n",
        "version: 1\nimages:\n  images/map.png:\n    description: Map\n    unknown: true\n",
        "version: 1\nimages:\n  images/map.png: {}\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: false\n",
        "version: 1\nimages:\n  images/map.png:\n    description: '   '\n",
        "version: 1\nimages:\n  images/map.png:\n    width: 0%\n",
        "version: 1\nimages:\n  images/map.png:\n    height: wide\n",
        "version: 1\nimages:\n  images/map.png:\n    description: 'Bad]value'\n",
        "version: 1\nimages: []\n",
        "version: 1\nimages: true\n",
    ] {
        assert!(
            parse_content_image_layout_manifest(yaml).is_err(),
            "expected manifest rejection for {yaml:?}"
        );
    }

    let empty_entry = BTreeMap::from([(
        "images/map.png".to_string(),
        settings(None, None, None, false),
    )]);
    let error = format_content_image_layout_manifest(&empty_entry).unwrap_err();
    assert!(error.contains("no layout settings"), "{error}");

    let invalid_entry = BTreeMap::from([(
        "images/map.png".to_string(),
        settings(None, Some("wide"), None, false),
    )]);
    let error = format_content_image_layout_manifest(&invalid_entry).unwrap_err();
    assert!(
        error.contains("width") || error.contains("Width"),
        "{error}"
    );
}

#[test]
fn core_formatting_orders_description_dimensions_then_page_break_class() {
    assert_eq!(
        format_content_image_directive("images/map.png"),
        "[IMAGE: images/map.png]"
    );

    let cases = [
        (settings(None, None, None, false), "[IMAGE: images/map.png]"),
        (
            settings(Some("The old city"), None, None, false),
            "[IMAGE: images/map.png | The old city]",
        ),
        (
            settings(None, Some("60%"), None, false),
            "[IMAGE: images/map.png]{width=60%}",
        ),
        (
            settings(None, None, Some("2in"), false),
            "[IMAGE: images/map.png]{height=2in}",
        ),
        (
            settings(None, None, None, true),
            "[IMAGE: images/map.png]{.page-break .full-page}",
        ),
        (
            settings(Some("The old city"), Some("60%"), None, true),
            "[IMAGE: images/map.png | The old city]{width=60% .page-break .full-page}",
        ),
        (
            settings(None, Some("60%"), Some("2in"), false),
            "[IMAGE: images/map.png]{width=60% height=2in}",
        ),
        (
            settings(None, None, Some("2in"), true),
            "[IMAGE: images/map.png]{height=2in .page-break .full-page}",
        ),
        (
            settings(Some("The old city"), Some("60%"), Some("2in"), true),
            "[IMAGE: images/map.png | The old city]{width=60% height=2in .page-break .full-page}",
        ),
    ];
    for (layout, expected) in cases {
        assert_eq!(
            format_content_image_directive_with_layout("images/map.png", &layout),
            expected
        );
    }
}

fn anchored(
    description: Option<&str>,
    width: Option<&str>,
    height: Option<&str>,
    anchor: ContentImageAnchor,
    page_break: bool,
) -> ContentImageLayoutSettings {
    ContentImageLayoutSettings {
        anchor: Some(anchor),
        page_container: if page_break {
            ContentImagePageContainer::PrintableArea
        } else {
            ContentImagePageContainer::FullPage
        },
        ..settings(description, width, height, page_break)
    }
}

fn printable(
    description: Option<&str>,
    width: Option<&str>,
    height: Option<&str>,
) -> ContentImageLayoutSettings {
    ContentImageLayoutSettings {
        page_container: ContentImagePageContainer::PrintableArea,
        ..settings(description, width, height, true)
    }
}

#[test]
fn page_anchor_vocabulary_normalizes_requires_page_break_and_omits_center() {
    let anchors = [
        (ContentImageAnchor::TopLeft, "top-left"),
        (ContentImageAnchor::TopCenter, "top-center"),
        (ContentImageAnchor::TopRight, "top-right"),
        (ContentImageAnchor::MiddleLeft, "middle-left"),
        (ContentImageAnchor::Center, "center"),
        (ContentImageAnchor::MiddleRight, "middle-right"),
        (ContentImageAnchor::BottomLeft, "bottom-left"),
        (ContentImageAnchor::BottomCenter, "bottom-center"),
        (ContentImageAnchor::BottomRight, "bottom-right"),
    ];
    for (anchor, expected) in anchors {
        assert_eq!(anchor.as_str(), expected);
        let yaml = serde_yaml::to_string(&anchor).unwrap();
        assert_eq!(yaml.trim(), expected);
        assert_eq!(
            serde_yaml::from_str::<ContentImageAnchor>(expected).unwrap(),
            anchor
        );
    }

    for (anchor, expected) in anchors {
        let normalized = anchored(None, None, None, anchor, true)
            .normalized()
            .unwrap();
        if anchor == ContentImageAnchor::Center {
            assert_eq!(normalized.anchor, None, "default center anchor is omitted");
        } else {
            assert_eq!(normalized.anchor, Some(anchor));
            assert!(!normalized.is_empty());
        }
    }

    assert!(
        anchored(None, None, None, ContentImageAnchor::Center, false)
            .normalized()
            .unwrap()
            .is_empty(),
        "center without page break carries no layout choice"
    );
    for (anchor, _) in anchors {
        if anchor == ContentImageAnchor::Center {
            continue;
        }
        let error = anchored(None, None, None, anchor, false)
            .normalized()
            .unwrap_err()
            .to_string();
        assert!(error.contains("anchor"), "{anchor:?}: {error}");
        assert!(
            serde_yaml::from_str::<ContentImageAnchor>(&format!("{anchor:?}")).is_err(),
            "enum debug names are not accepted manifest vocabulary"
        );
    }
    for invalid in ["top-middle", "middle", "diagonal", "TOP-LEFT", ""] {
        assert!(
            serde_yaml::from_str::<ContentImageAnchor>(invalid).is_err(),
            "invalid anchor {invalid:?} must be rejected"
        );
    }
}

#[test]
fn manifest_persists_sparse_anchor_and_rejects_invalid_or_unpaired_anchor() {
    let entries = BTreeMap::from([
        (
            "images/map.png".to_string(),
            anchored(
                Some("The old city"),
                Some("60%"),
                Some("2in"),
                ContentImageAnchor::TopLeft,
                true,
            ),
        ),
        (
            "images/chart.png".to_string(),
            anchored(None, None, None, ContentImageAnchor::Center, true),
        ),
        (
            "images/note.svg".to_string(),
            anchored(None, None, None, ContentImageAnchor::BottomRight, true),
        ),
    ]);
    let yaml = format_content_image_layout_manifest(&entries).unwrap();
    assert!(yaml.contains("anchor: top-left"), "{yaml}");
    assert!(yaml.contains("anchor: bottom-right"), "{yaml}");
    assert!(!yaml.contains("anchor: center"), "{yaml}");
    assert_eq!(
        yaml.matches("page_container: printable-area").count(),
        3,
        "{yaml}"
    );
    assert!(!yaml.contains("page_container: full-page"), "{yaml}");
    let parsed = parse_content_image_layout_manifest(&yaml).unwrap();
    assert_eq!(
        parsed.get("images/map.png").unwrap().anchor,
        Some(ContentImageAnchor::TopLeft)
    );
    assert_eq!(
        parsed.get("images/chart.png").unwrap().anchor,
        None,
        "center anchor is normalized away"
    );
    assert_eq!(
        parsed.get("images/note.svg").unwrap().anchor,
        Some(ContentImageAnchor::BottomRight)
    );

    let center_manifest =
        "version: 1\nimages:\n  images/map.png:\n    anchor: center\n    page_break: true\n";
    let parsed = parse_content_image_layout_manifest(center_manifest).unwrap();
    assert_eq!(
        parsed.get("images/map.png"),
        Some(&settings(None, None, None, true)),
        "explicit center manifest anchor is accepted but omitted from normalized facts"
    );

    for invalid_yaml in [
        "version: 1\nimages:\n  images/map.png:\n    anchor: diagonal\n    page_break: true\n    page_container: printable-area\n",
        "version: 1\nimages:\n  images/map.png:\n    anchor: top-left\n",
        "version: 1\nimages:\n  images/map.png:\n    description: Map\n    anchor: bottom-right\n",
        "version: 1\nimages:\n  images/map.png:\n    anchor: center\n",
        "version: 1\nimages:\n  images/map.png:\n    anchor: TOP-LEFT\n    page_break: true\n    page_container: printable-area\n",
    ] {
        assert!(
            parse_content_image_layout_manifest(invalid_yaml).is_err(),
            "expected invalid anchor manifest rejection for {invalid_yaml:?}"
        );
    }

    let empty_entry = BTreeMap::from([(
        "images/map.png".to_string(),
        anchored(None, None, None, ContentImageAnchor::Center, false),
    )]);
    let error = format_content_image_layout_manifest(&empty_entry).unwrap_err();
    assert!(error.contains("no layout settings"), "{error}");
    let unpaired = BTreeMap::from([(
        "images/map.png".to_string(),
        anchored(None, None, None, ContentImageAnchor::TopLeft, false),
    )]);
    let error = format_content_image_layout_manifest(&unpaired).unwrap_err();
    assert!(error.contains("anchor"), "{error}");
}

#[test]
fn directives_order_non_center_anchor_between_height_and_page_break() {
    let anchors = [
        (ContentImageAnchor::TopLeft, "top-left"),
        (ContentImageAnchor::TopCenter, "top-center"),
        (ContentImageAnchor::TopRight, "top-right"),
        (ContentImageAnchor::MiddleLeft, "middle-left"),
        (ContentImageAnchor::MiddleRight, "middle-right"),
        (ContentImageAnchor::BottomLeft, "bottom-left"),
        (ContentImageAnchor::BottomCenter, "bottom-center"),
        (ContentImageAnchor::BottomRight, "bottom-right"),
    ];
    for (anchor, token) in anchors {
        let layout = anchored(Some("The old city"), Some("60%"), Some("2in"), anchor, true);
        assert_eq!(
            format_content_image_directive_with_layout("images/map.png", &layout),
            format!(
                "[IMAGE: images/map.png | The old city]{{width=60% height=2in anchor={token} .page-break .printable-area}}"
            )
        );
    }
    assert_eq!(
        format_content_image_directive_with_layout(
            "images/map.png",
            &anchored(
                Some("The old city"),
                Some("60%"),
                Some("2in"),
                ContentImageAnchor::Center,
                true,
            )
        ),
        "[IMAGE: images/map.png | The old city]{width=60% height=2in .page-break .printable-area}"
    );
    assert_eq!(
        format_content_image_directive_with_layout(
            "images/map.png",
            &anchored(None, None, None, ContentImageAnchor::TopLeft, true)
        ),
        "[IMAGE: images/map.png]{anchor=top-left .page-break .printable-area}"
    );
    assert_eq!(
        format_content_image_directive_with_layout(
            "images/map.png",
            &anchored(
                Some("Map"),
                Some("50%"),
                None,
                ContentImageAnchor::BottomRight,
                false
            )
        ),
        "[IMAGE: images/map.png | Map]{width=50%}",
        "anchor without page break is ignored in directive formatting"
    );
}

#[test]
fn full_page_default_normalizes_default_crop_and_rejects_invalid_combinations() {
    assert_eq!(CONTENT_IMAGE_FULL_PAGE_CLASS, "full-page");
    assert_eq!(CONTENT_IMAGE_FULL_PAGE_FIT_CLASS, "full-page-fit");
    assert_eq!(
        ContentImagePageContainer::default(),
        ContentImagePageContainer::FullPage
    );
    assert_eq!(
        ContentImagePageContainer::PrintableArea.as_str(),
        "printable-area"
    );
    assert_eq!(ContentImagePageContainer::FullPage.as_str(), "full-page");
    assert_eq!(ContentImagePageFill::default(), ContentImagePageFill::Crop);
    assert_eq!(ContentImagePageFill::Crop.as_str(), "crop");
    assert_eq!(ContentImagePageFill::Fit.as_str(), "fit");
    assert_eq!(
        serde_yaml::from_str::<ContentImagePageContainer>("full-page").unwrap(),
        ContentImagePageContainer::FullPage
    );
    assert_eq!(
        serde_yaml::from_str::<ContentImagePageFill>("fit").unwrap(),
        ContentImagePageFill::Fit
    );
    for invalid in ["printable", "FullPage", "full_page"] {
        assert!(
            serde_yaml::from_str::<ContentImagePageContainer>(invalid).is_err(),
            "invalid page container {invalid:?} must be rejected"
        );
    }
    for invalid in ["cover", "Fill", "fit-to-page"] {
        assert!(
            serde_yaml::from_str::<ContentImagePageFill>(invalid).is_err(),
            "invalid page fill {invalid:?} must be rejected"
        );
    }

    let default_page_break = settings(None, None, None, true).normalized().unwrap();
    assert_eq!(
        default_page_break.page_container,
        ContentImagePageContainer::FullPage
    );
    assert_eq!(
        default_page_break.page_fill, None,
        "default crop fill is normalized away"
    );
    let explicit_crop = ContentImageLayoutSettings {
        page_fill: Some(ContentImagePageFill::Crop),
        ..full_page(None, None, None, false)
    }
    .normalized()
    .unwrap();
    assert_eq!(
        explicit_crop.page_container,
        ContentImagePageContainer::FullPage
    );
    assert_eq!(
        explicit_crop.page_fill, None,
        "default crop fill is normalized away"
    );
    assert!(
        !explicit_crop.is_empty(),
        "full physical page with page break is an explicit layout choice"
    );
    let fit = full_page(None, None, None, true).normalized().unwrap();
    assert_eq!(fit.page_fill, Some(ContentImagePageFill::Fit));
    let no_page_break = settings(None, None, None, false).normalized().unwrap();
    assert_eq!(
        no_page_break.page_container,
        ContentImagePageContainer::FullPage
    );
    assert!(no_page_break.is_empty());

    let error = ContentImageLayoutSettings {
        page_container: ContentImagePageContainer::PrintableArea,
        ..settings(None, None, None, false)
    }
    .normalized()
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("page container") && error.contains("page break"),
        "{error}"
    );
    for (page_break, container) in [
        (false, ContentImagePageContainer::FullPage),
        (true, ContentImagePageContainer::PrintableArea),
    ] {
        for fill in [ContentImagePageFill::Crop, ContentImagePageFill::Fit] {
            let error = ContentImageLayoutSettings {
                page_break,
                page_container: container,
                page_fill: Some(fill),
                ..settings(None, None, None, page_break)
            }
            .normalized()
            .unwrap_err()
            .to_string();
            assert!(error.contains("page fill"), "{fill:?}: {error}");
        }
    }
    let error = ContentImageLayoutSettings {
        anchor: Some(ContentImageAnchor::TopLeft),
        ..settings(None, None, None, true)
    }
    .normalized()
    .unwrap_err()
    .to_string();
    assert!(error.contains("anchor"), "{error}");
    let printable_anchor = anchored(None, None, None, ContentImageAnchor::BottomRight, true)
        .normalized()
        .unwrap();
    assert_eq!(
        printable_anchor.anchor,
        Some(ContentImageAnchor::BottomRight)
    );
    assert_eq!(
        printable_anchor.page_container,
        ContentImagePageContainer::PrintableArea
    );
}

#[test]
fn full_page_manifest_is_sparse_and_directives_append_classes_in_order() {
    let entries = BTreeMap::from([
        (
            "images/plate.png".to_string(),
            full_page(Some("The old city"), Some("60%"), Some("2in"), true),
        ),
        (
            "images/crop.png".to_string(),
            full_page(None, None, None, false),
        ),
        (
            "images/map.png".to_string(),
            settings(None, None, None, true),
        ),
        (
            "images/printable.png".to_string(),
            printable(Some("Map"), Some("50%"), None),
        ),
    ]);
    let yaml = format_content_image_layout_manifest(&entries).unwrap();
    assert!(!yaml.contains("page_container: full-page"), "{yaml}");
    assert_eq!(
        yaml.matches("page_container: printable-area").count(),
        1,
        "{yaml}"
    );
    assert_eq!(yaml.matches("page_fill: fit").count(), 1, "{yaml}");
    assert!(!yaml.contains("page_fill: crop"), "{yaml}");
    assert!(!yaml.contains("page_fill: null"), "{yaml}");
    assert_eq!(parse_content_image_layout_manifest(&yaml).unwrap(), entries);

    let explicit_crop_manifest =
        "version: 1\nimages:\n  images/crop.png:\n    page_break: true\n    page_fill: crop\n";
    let parsed = parse_content_image_layout_manifest(explicit_crop_manifest).unwrap();
    assert_eq!(
        parsed.get("images/crop.png"),
        Some(&full_page(None, None, None, false)),
        "omitted container defaults to full page and explicit crop is normalized out"
    );
    let printable_manifest = "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    page_container: printable-area\n";
    let parsed = parse_content_image_layout_manifest(printable_manifest).unwrap();
    assert_eq!(
        parsed.get("images/map.png"),
        Some(&printable(None, None, None)),
        "explicit printable-area container is retained in normalized facts"
    );

    assert_eq!(
        format_content_image_directive_with_layout(
            "images/plate.png",
            &full_page(Some("The old city"), Some("60%"), Some("2in"), false)
        ),
        "[IMAGE: images/plate.png | The old city]{width=60% height=2in .page-break .full-page}"
    );
    assert_eq!(
        format_content_image_directive_with_layout(
            "images/plate.png",
            &full_page(Some("The old city"), Some("60%"), Some("2in"), true)
        ),
        "[IMAGE: images/plate.png | The old city]{width=60% height=2in .page-break .full-page .full-page-fit}"
    );
    assert_eq!(
        format_content_image_directive_with_layout(
            "images/plate.png",
            &full_page(None, Some("25%"), None, true)
        ),
        "[IMAGE: images/plate.png]{width=25% .page-break .full-page .full-page-fit}"
    );
    assert_eq!(
        format_content_image_directive_with_layout(
            "images/map.png",
            &settings(Some("The old city"), Some("60%"), None, true)
        ),
        "[IMAGE: images/map.png | The old city]{width=60% .page-break .full-page}"
    );
    assert_eq!(
        format_content_image_directive_with_layout(
            "images/printable.png",
            &printable(Some("The old city"), Some("60%"), Some("2in"))
        ),
        "[IMAGE: images/printable.png | The old city]{width=60% height=2in .page-break .printable-area}"
    );

    for invalid_yaml in [
        "version: 1\nimages:\n  images/map.png:\n    page_container: printable-area\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    page_container: printable-area\n    page_fill: fit\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    page_container: printable-area\n    page_fill: crop\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    anchor: top-left\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    page_container: full-page\n    anchor: top-left\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    page_container: full-page\n    page_fill: cover\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    page_container: fullPage\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: false\n    page_container: full-page\n",
    ] {
        assert!(
            parse_content_image_layout_manifest(invalid_yaml).is_err(),
            "expected invalid default-full-page manifest rejection for {invalid_yaml:?}"
        );
    }
}
