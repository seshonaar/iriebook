use super::*;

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

#[test]
fn normalizes_explicit_layout_choices_and_clears_blanks() {
    assert_eq!(
        settings(Some("  The old city  "), Some(" 60% "), Some("2IN"), true)
            .normalized()
            .unwrap(),
        settings(Some("The old city"), Some("60%"), Some("2in"), true)
    );
    assert!(
        settings(Some("   "), Some(" "), Some(""), false)
            .normalized()
            .unwrap()
            .is_empty()
    );
    assert!(
        settings(None, None, None, false)
            .normalized()
            .unwrap()
            .is_empty()
    );
    assert!(
        !settings(None, None, None, true)
            .normalized()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn accepts_positive_dimensions_in_supported_units() {
    for value in [
        "60%", "0.5in", ".5in", "2IN", "12.5cm", "10mm", "14pt", "320px", "1.25em", "2REM",
    ] {
        let normalized = settings(None, Some(value), None, false)
            .normalized()
            .unwrap()
            .width
            .unwrap();
        assert_eq!(normalized, value.trim().to_ascii_lowercase());
    }
}

#[test]
fn rejects_invalid_descriptions_and_dimensions() {
    for description in ["The old]city", "line\nbreak", "line\rbreak", "tab\there"] {
        let error = settings(Some(description), None, None, false)
            .normalized()
            .unwrap_err()
            .to_string();
        assert!(error.contains("description"), "{error}");
    }
    for dimension in [
        "abc",
        "60",
        "0%",
        "0in",
        "0.0em",
        "-10%",
        "60 %",
        "60pct",
        "60pxx",
        "60in extra",
    ] {
        let error = settings(None, Some(dimension), None, false)
            .normalized()
            .unwrap_err()
            .to_string();
        assert!(error.contains("width"), "{dimension}: {error}");

        let error = settings(None, None, Some(dimension), false)
            .normalized()
            .unwrap_err()
            .to_string();
        assert!(error.contains("height"), "{dimension}: {error}");
    }
}

#[test]
fn formats_and_parses_sparse_manifest_entries() {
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

    assert!(yaml.contains("version: 1"));
    assert!(yaml.contains("images/map.png:"));
    assert!(yaml.contains("description: The old city"));
    assert!(yaml.contains("width: 60%"));
    assert!(yaml.contains("height: 2in"));
    assert!(yaml.contains("page_break: true"));
    assert!(!yaml.contains("description: null"));
    assert_eq!(parse_content_image_layout_manifest(&yaml).unwrap(), entries);
}

#[test]
fn parser_normalizes_entries_and_rejects_non_sparse_or_unknown_data() {
    let parsed = parse_content_image_layout_manifest(
        "version: 1\nimages:\n  images/map.png:\n    description: '  Map  '\n    width: 2IN\n",
    )
    .unwrap();
    assert_eq!(
        parsed.get("images/map.png").unwrap(),
        &settings(Some("Map"), Some("2in"), None, false)
    );

    for yaml in [
        "version: 2\nimages: {}\n",
        "version: 1\nextra: true\nimages: {}\n",
        "version: 1\nimages:\n  images/map.png:\n    description: Map\n    unknown: true\n",
        "version: 1\nimages:\n  images/map.png: {}\n",
        "version: 1\nimages:\n  images/map.png:\n    width: 0%\n",
        "version: 1\nimages: []\n",
        "not: [valid",
    ] {
        assert!(
            parse_content_image_layout_manifest(yaml).is_err(),
            "expected rejection for {yaml:?}"
        );
    }
}

#[test]
fn formatter_rejects_empty_entries() {
    let entries = BTreeMap::from([(
        "images/map.png".to_string(),
        ContentImageLayoutSettings::default(),
    )]);
    let error = format_content_image_layout_manifest(&entries).unwrap_err();
    assert!(error.contains("no layout settings"), "{error}");
}

#[test]
fn anchors_are_sparse_and_require_page_break() {
    assert_eq!(
        anchored(None, None, None, ContentImageAnchor::TopLeft, true)
            .normalized()
            .unwrap()
            .anchor,
        Some(ContentImageAnchor::TopLeft)
    );
    assert_eq!(
        anchored(None, None, None, ContentImageAnchor::Center, true)
            .normalized()
            .unwrap()
            .anchor,
        None
    );
    assert!(
        anchored(None, None, None, ContentImageAnchor::Center, false)
            .normalized()
            .unwrap()
            .is_empty()
    );
    let error = anchored(None, None, None, ContentImageAnchor::TopLeft, false)
        .normalized()
        .unwrap_err()
        .to_string();
    assert!(error.contains("anchor"), "{error}");
}

#[test]
fn anchor_names_match_the_manifest_vocabulary() {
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
        assert_eq!(serde_yaml::to_string(&anchor).unwrap().trim(), expected);
    }
}

#[test]
fn manifest_round_trips_anchor_entries_and_rejects_invalid_anchors() {
    let entries = BTreeMap::from([
        (
            "images/map.png".to_string(),
            anchored(
                Some("The old city"),
                Some("60%"),
                None,
                ContentImageAnchor::TopLeft,
                true,
            ),
        ),
        (
            "images/chart.jpg".to_string(),
            settings(None, None, None, true),
        ),
    ]);
    let yaml = format_content_image_layout_manifest(&entries).unwrap();
    assert!(yaml.contains("anchor: top-left"), "{yaml}");
    assert!(!yaml.contains("anchor: center"), "{yaml}");
    assert_eq!(parse_content_image_layout_manifest(&yaml).unwrap(), entries);

    let parsed = parse_content_image_layout_manifest(
        "version: 1\nimages:\n  images/map.png:\n    anchor: center\n    page_break: true\n",
    )
    .unwrap();
    assert_eq!(
        parsed.get("images/map.png").unwrap(),
        &settings(None, None, None, true)
    );

    for yaml in [
        "version: 1\nimages:\n  images/map.png:\n    anchor: middle\n    page_break: true\n",
        "version: 1\nimages:\n  images/map.png:\n    anchor: top-left\n",
    ] {
        assert!(
            parse_content_image_layout_manifest(yaml).is_err(),
            "expected rejection for {yaml:?}"
        );
    }
}

fn full_page(
    description: Option<&str>,
    width: Option<&str>,
    height: Option<&str>,
    page_fill: Option<ContentImagePageFill>,
) -> ContentImageLayoutSettings {
    ContentImageLayoutSettings {
        page_container: ContentImagePageContainer::FullPage,
        page_fill,
        ..settings(description, width, height, true)
    }
}

#[test]
fn full_page_is_default_and_printable_area_requires_page_break() {
    let default_page_break = settings(None, None, None, true).normalized().unwrap();
    assert_eq!(
        default_page_break.page_container,
        ContentImagePageContainer::FullPage
    );

    let crop = full_page(
        Some("Map"),
        Some("60%"),
        None,
        Some(ContentImagePageFill::Crop),
    )
    .normalized()
    .unwrap();
    assert_eq!(crop.page_container, ContentImagePageContainer::FullPage);
    assert_eq!(crop.page_fill, None);
    assert_eq!(crop.anchor, None);
    assert!(!crop.is_empty());

    let fit = full_page(None, None, None, Some(ContentImagePageFill::Fit))
        .normalized()
        .unwrap();
    assert_eq!(fit.page_fill, Some(ContentImagePageFill::Fit));

    let default_fill = full_page(None, None, None, None).normalized().unwrap();
    assert_eq!(default_fill.page_fill, None);

    let centered = ContentImageLayoutSettings {
        anchor: Some(ContentImageAnchor::Center),
        ..full_page(None, None, None, None)
    }
    .normalized()
    .unwrap();
    assert_eq!(centered.anchor, None);

    let printable_anchor = ContentImageLayoutSettings {
        anchor: Some(ContentImageAnchor::TopLeft),
        ..full_page(None, None, None, None)
    }
    .normalized()
    .unwrap_err()
    .to_string();
    assert!(printable_anchor.contains("anchor"), "{printable_anchor}");

    let printable_anchor = ContentImageLayoutSettings {
        anchor: Some(ContentImageAnchor::TopLeft),
        page_container: ContentImagePageContainer::PrintableArea,
        ..settings(None, None, None, true)
    }
    .normalized()
    .unwrap();
    assert_eq!(
        printable_anchor.page_container,
        ContentImagePageContainer::PrintableArea
    );
    assert_eq!(printable_anchor.anchor, Some(ContentImageAnchor::TopLeft));

    let error = ContentImageLayoutSettings {
        page_container: ContentImagePageContainer::PrintableArea,
        ..settings(None, None, None, false)
    }
    .normalized()
    .unwrap_err()
    .to_string();
    assert!(error.contains("page container"), "{error}");

    let error = ContentImageLayoutSettings {
        page_fill: Some(ContentImagePageFill::Fit),
        ..settings(None, None, None, false)
    }
    .normalized()
    .unwrap_err()
    .to_string();
    assert!(error.contains("page fill"), "{error}");

    let error = ContentImageLayoutSettings {
        page_fill: Some(ContentImagePageFill::Fit),
        page_container: ContentImagePageContainer::PrintableArea,
        ..settings(None, None, None, true)
    }
    .normalized()
    .unwrap_err()
    .to_string();
    assert!(error.contains("page fill"), "{error}");
}

#[test]
fn manifest_round_trips_page_container_and_fit_fill_sparsely() {
    let entries = BTreeMap::from([
        (
            "images/crop.png".to_string(),
            full_page(Some("Map"), Some("60%"), None, None)
                .normalized()
                .unwrap(),
        ),
        (
            "images/fit.png".to_string(),
            full_page(None, None, None, Some(ContentImagePageFill::Fit))
                .normalized()
                .unwrap(),
        ),
        (
            "images/print.png".to_string(),
            ContentImageLayoutSettings {
                page_container: ContentImagePageContainer::PrintableArea,
                ..settings(None, Some("40%"), None, true)
            }
            .normalized()
            .unwrap(),
        ),
    ]);
    let yaml = format_content_image_layout_manifest(&entries).unwrap();
    assert!(!yaml.contains("page_container: full-page"), "{yaml}");
    assert!(yaml.contains("page_container: printable-area"), "{yaml}");
    assert!(yaml.contains("page_fill: fit"), "{yaml}");
    assert!(!yaml.contains("page_fill: crop"), "{yaml}");
    assert_eq!(parse_content_image_layout_manifest(&yaml).unwrap(), entries);

    let explicit_crop = parse_content_image_layout_manifest(
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    page_container: full-page\n    page_fill: crop\n",
    )
    .unwrap();
    let crop = explicit_crop.get("images/map.png").unwrap();
    assert_eq!(crop.page_container, ContentImagePageContainer::FullPage);
    assert_eq!(crop.page_fill, None);

    let default_container = parse_content_image_layout_manifest(
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n",
    )
    .unwrap();
    assert_eq!(
        default_container
            .get("images/map.png")
            .unwrap()
            .page_container,
        ContentImagePageContainer::FullPage
    );

    let printable = parse_content_image_layout_manifest(
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    page_container: printable-area\n    anchor: top-left\n",
    )
    .unwrap();
    assert_eq!(
        printable.get("images/map.png").unwrap().page_container,
        ContentImagePageContainer::PrintableArea
    );

    for yaml in [
        "version: 1\nimages:\n  images/map.png:\n    page_container: full-page\n",
        "version: 1\nimages:\n  images/map.png:\n    description: Map\n    page_container: printable-area\n",
        "version: 1\nimages:\n  images/map.png:\n    page_fill: fit\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    page_container: printable-area\n    page_fill: fit\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    anchor: top-left\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    page_container: printable-area\n    page_fill: stretch\n",
    ] {
        assert!(
            parse_content_image_layout_manifest(yaml).is_err(),
            "expected rejection for {yaml:?}"
        );
    }
}

#[test]
fn placements_require_page_break_and_valid_chapter_targets() {
    let after = settings(None, None, None, true);
    let after = ContentImageLayoutSettings {
        placement: Some(ContentImagePlacement::AfterDedication),
        ..after
    };
    assert_eq!(after.normalized().unwrap(), after);

    let before = ContentImageLayoutSettings {
        placement: Some(ContentImagePlacement::BeforeChapter {
            chapter: 2,
            title: "  Prologue  ".to_string(),
        }),
        ..settings(None, None, None, true)
    };
    assert_eq!(
        before.normalized().unwrap().placement,
        Some(ContentImagePlacement::BeforeChapter {
            chapter: 2,
            title: "Prologue".to_string(),
        })
    );

    let error = ContentImageLayoutSettings {
        placement: Some(ContentImagePlacement::AfterDedication),
        ..settings(None, None, None, false)
    }
    .normalized()
    .unwrap_err()
    .to_string();
    assert!(error.contains("placement"), "{error}");

    for placement in [
        ContentImagePlacement::BeforeChapter {
            chapter: 0,
            title: "Prologue".to_string(),
        },
        ContentImagePlacement::BeforeChapter {
            chapter: 1,
            title: "  ".to_string(),
        },
        ContentImagePlacement::BeforeChapter {
            chapter: 1,
            title: "line\nbreak".to_string(),
        },
    ] {
        let settings = ContentImageLayoutSettings {
            placement: Some(placement),
            ..settings(None, None, None, true)
        };
        assert!(settings.normalized().is_err());
    }
}

#[test]
fn placements_share_a_slot_by_semantic_target() {
    let after = ContentImagePlacement::AfterDedication;
    let first = ContentImagePlacement::BeforeChapter {
        chapter: 1,
        title: "Prologue".to_string(),
    };
    let stale_first = ContentImagePlacement::BeforeChapter {
        chapter: 1,
        title: "Old Prologue".to_string(),
    };
    let second = ContentImagePlacement::BeforeChapter {
        chapter: 2,
        title: "Chapter 1".to_string(),
    };
    assert!(after.occupies_same_slot(&after));
    assert!(first.occupies_same_slot(&stale_first));
    assert!(!first.occupies_same_slot(&second));
    assert!(!first.occupies_same_slot(&after));
}

#[test]
fn manifest_round_trips_page_placements_and_rejects_invalid_shapes() {
    let entries = BTreeMap::from([
        (
            "images/after.png".to_string(),
            ContentImageLayoutSettings {
                placement: Some(ContentImagePlacement::AfterDedication),
                ..settings(None, None, None, true)
            },
        ),
        (
            "images/before.png".to_string(),
            ContentImageLayoutSettings {
                placement: Some(ContentImagePlacement::BeforeChapter {
                    chapter: 2,
                    title: "Prologue".to_string(),
                }),
                ..settings(None, None, None, true)
            },
        ),
    ]);
    let yaml = format_content_image_layout_manifest(&entries).unwrap();
    assert!(yaml.contains("placement:"), "{yaml}");
    assert!(yaml.contains("slot: after-dedication"), "{yaml}");
    assert!(yaml.contains("slot: before-chapter"), "{yaml}");
    assert!(yaml.contains("chapter: 2"), "{yaml}");
    assert!(yaml.contains("title: Prologue"), "{yaml}");
    assert_eq!(parse_content_image_layout_manifest(&yaml).unwrap(), entries);

    for yaml in [
        "version: 1\nimages:\n  images/map.png:\n    placement:\n      slot: after-dedication\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    placement:\n      slot: before-chapter\n      chapter: 0\n      title: Prologue\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    placement:\n      slot: before-chapter\n      chapter: 1\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    placement: somewhere\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    placement:\n      slot: after-dedication\n      extra: true\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    placement:\n      slot: before-chapter\n      chapter: 2\n      title: Chapter 1\n      extra: true\n",
    ] {
        assert!(
            parse_content_image_layout_manifest(yaml).is_err(),
            "expected rejection for {yaml:?}"
        );
    }
}
