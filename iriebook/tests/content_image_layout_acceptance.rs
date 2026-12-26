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
    CONTENT_IMAGE_PAGE_BREAK_CLASS, CONTENT_IMAGES_MANIFEST_FILE, CONTENT_IMAGES_MANIFEST_VERSION,
    ContentImageLayoutSettings, format_content_image_layout_manifest,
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
        page_break,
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
            "[IMAGE: images/map.png]{.page-break}",
        ),
        (
            settings(Some("The old city"), Some("60%"), None, true),
            "[IMAGE: images/map.png | The old city]{width=60% .page-break}",
        ),
        (
            settings(None, Some("60%"), Some("2in"), false),
            "[IMAGE: images/map.png]{width=60% height=2in}",
        ),
        (
            settings(None, None, Some("2in"), true),
            "[IMAGE: images/map.png]{height=2in .page-break}",
        ),
        (
            settings(Some("The old city"), Some("60%"), Some("2in"), true),
            "[IMAGE: images/map.png | The old city]{width=60% height=2in .page-break}",
        ),
    ];
    for (layout, expected) in cases {
        assert_eq!(
            format_content_image_directive_with_layout("images/map.png", &layout),
            expected
        );
    }
}
