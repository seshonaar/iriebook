use super::CoverMergeFields;
use crate::utilities::types::{BookMetadata, Identifier};

#[test]
fn maps_edition_metadata_to_merge_fields_with_explicit_optional_values() {
    let metadata = BookMetadata {
        title: "Synthetic Title".to_string(),
        author: "Synthetic Author".to_string(),
        belongs_to_collection: Some("Synthetic Series".to_string()),
        group_position: Some(3),
        ..BookMetadata::default()
    };

    let fields = CoverMergeFields::from_metadata(&metadata, Some("A blurb.".to_string()));
    assert_eq!(fields.title, "Synthetic Title");
    assert_eq!(fields.author, "Synthetic Author");
    assert_eq!(fields.series.as_deref(), Some("Synthetic Series"));
    assert_eq!(fields.volume.as_deref(), Some("3"));
    assert_eq!(fields.blurb.as_deref(), Some("A blurb."));
    assert!(fields.validate().is_ok());
}

#[test]
fn maps_a_valid_isbn_identifier_and_prefers_a_hyphenated_isbn13() {
    let metadata = BookMetadata {
        title: "Synthetic Title".to_string(),
        author: "Synthetic Author".to_string(),
        identifier: Some(vec![
            Identifier {
                scheme: Some("ISBN-10".to_string()),
                text: Some("0-306-40615-2".to_string()),
            },
            Identifier {
                scheme: Some("ISBN-13".to_string()),
                text: Some("978-0-306-40615-7".to_string()),
            },
        ]),
        ..BookMetadata::default()
    };
    let fields = CoverMergeFields::from_metadata(&metadata, None);
    assert_eq!(fields.isbn.as_deref(), Some("978-0-306-40615-7"));
}

#[test]
fn converts_a_lone_isbn10_identifier_to_the_978_display() {
    let metadata = BookMetadata {
        title: "Synthetic Title".to_string(),
        author: "Synthetic Author".to_string(),
        identifier: Some(vec![Identifier {
            scheme: Some("ISBN".to_string()),
            text: Some("0-306-40615-2".to_string()),
        }]),
        ..BookMetadata::default()
    };
    let fields = CoverMergeFields::from_metadata(&metadata, None);
    assert_eq!(fields.isbn.as_deref(), Some("978-0-306-40615-7"));
}

#[test]
fn ignores_non_isbn_schemes_and_invalid_isbn_text() {
    let metadata = BookMetadata {
        title: "Synthetic Title".to_string(),
        author: "Synthetic Author".to_string(),
        identifier: Some(vec![
            Identifier {
                scheme: Some("DOI".to_string()),
                text: Some("978-0-306-40615-7".to_string()),
            },
            Identifier {
                scheme: Some("ISBN-13".to_string()),
                text: Some("9780306406158".to_string()),
            },
        ]),
        ..BookMetadata::default()
    };
    let fields = CoverMergeFields::from_metadata(&metadata, None);
    assert!(fields.isbn.is_none());
}

#[test]
fn a_print_profile_isbn_wins_over_edition_metadata() {
    let metadata = BookMetadata {
        title: "Synthetic Title".to_string(),
        author: "Synthetic Author".to_string(),
        identifier: Some(vec![Identifier {
            scheme: Some("ISBN-13".to_string()),
            text: Some("978-0-306-40615-7".to_string()),
        }]),
        ..BookMetadata::default()
    };

    let fields =
        CoverMergeFields::from_metadata(&metadata, None).with_print_isbn(Some("978-0-00-000000-2"));

    assert_eq!(fields.isbn.as_deref(), Some("978-0-00-000000-2"));
}

#[test]
fn a_print_profile_isbn10_is_converted_to_the_978_display() {
    let fields = CoverMergeFields::new("Synthetic Title", "Synthetic Author")
        .with_print_isbn(Some("0-8044-2957-X"));

    assert_eq!(fields.isbn.as_deref(), Some("978-0-8044-2957-3"));
}

#[test]
fn an_absent_print_profile_isbn_keeps_the_metadata_isbn() {
    let fields = CoverMergeFields::new("Synthetic Title", "Synthetic Author")
        .with_isbn("978-0-306-40615-7")
        .with_print_isbn(None);

    assert_eq!(fields.isbn.as_deref(), Some("978-0-306-40615-7"));
}

#[test]
fn an_invalid_print_profile_isbn_is_silent_and_keeps_the_metadata_isbn() {
    let fields = CoverMergeFields::new("Synthetic Title", "Synthetic Author")
        .with_isbn("978-0-306-40615-7")
        .with_print_isbn(Some("not-an-isbn"));

    assert_eq!(fields.isbn.as_deref(), Some("978-0-306-40615-7"));
    assert!(
        CoverMergeFields::new("Synthetic Title", "Synthetic Author")
            .with_print_isbn(Some("978-0-00-000000-0"))
            .isbn
            .is_none(),
        "a bad profile ISBN must not invent a usable one"
    );
}

#[test]
fn cover_yaml_cannot_override_the_barcode_field() {
    assert!(
        super::parse_cover_extras("ISBNBarcode: /tmp/override.png")
            .unwrap_err()
            .contains("reserved")
    );
}

#[test]
fn mapping_leaves_optional_values_empty_and_refuses_required_ones() {
    let metadata = BookMetadata {
        title: "Synthetic Title".to_string(),
        author: "Synthetic Author".to_string(),
        ..BookMetadata::default()
    };
    let fields = CoverMergeFields::from_metadata(&metadata, None);
    assert!(fields.series.is_none());
    assert!(fields.volume.is_none());
    assert!(fields.blurb.is_none());

    assert!(CoverMergeFields::new("", "Author").validate().is_err());
    assert!(CoverMergeFields::new("Title", "").validate().is_err());
}

#[test]
fn parses_cover_fields_verbatim_and_coerces_scalars() {
    let fields = super::parse_cover_extras(
        "VolumeDisplay: CARTEA I\nTagline: Night\nCount: 3\nDraft: true\nEmpty:\n",
    )
    .unwrap();
    assert_eq!(
        fields.get("VolumeDisplay").map(String::as_str),
        Some("CARTEA I")
    );
    assert_eq!(fields.get("Tagline").map(String::as_str), Some("Night"));
    assert_eq!(fields.get("Count").map(String::as_str), Some("3"));
    assert_eq!(fields.get("Draft").map(String::as_str), Some("true"));
    assert_eq!(fields.get("Empty").map(String::as_str), Some(""));
}

#[test]
fn rejects_reserved_invalid_and_nested_cover_fields() {
    assert!(
        super::parse_cover_extras("Title: Override")
            .unwrap_err()
            .contains("reserved")
    );
    assert!(
        super::parse_cover_extras("Bad Key: value")
            .unwrap_err()
            .contains("letters")
    );
    assert!(
        super::parse_cover_extras("Tagline:\n  nested: value")
            .unwrap_err()
            .contains("scalar")
    );
    assert!(
        super::parse_cover_extras("- one\n- two")
            .unwrap_err()
            .contains("mapping")
    );
}

#[test]
fn formats_cover_fields_as_reloadable_yaml_and_keeps_multiline_values() {
    let fields = std::collections::BTreeMap::from([
        (
            "Tagline".to_string(),
            "A novel of the night\nwith a second line".to_string(),
        ),
        ("Count".to_string(), "3".to_string()),
        ("Draft".to_string(), "true".to_string()),
    ]);

    let text = super::format_cover_extras(&fields).unwrap();
    let reparsed = super::parse_cover_extras(&text).unwrap();

    assert_eq!(reparsed, fields);
    assert!(text.starts_with("# Custom cover variables"));
    assert!(
        text.contains("|-") || text.contains('"'),
        "multiline values must use valid YAML block or quoted syntax: {text}"
    );
}

#[test]
fn formatting_round_trips_awkward_but_valid_values() {
    for value in [
        "",
        "line one\n\nline three",
        "  leading and trailing  ",
        "yes",
        "null",
        "- looks like a list",
        "key: value",
        "quotes \" and '",
        "Zoë — noaptea",
    ] {
        let fields = std::collections::BTreeMap::from([("Tagline".to_string(), value.to_string())]);
        let text = super::format_cover_extras(&fields).unwrap();
        assert_eq!(
            super::parse_cover_extras(&text).unwrap(),
            fields,
            "value {value:?} did not round-trip through {text:?}"
        );
    }
}

#[test]
fn formatting_refuses_a_reserved_or_invalid_name() {
    for key in ["Title", "1Tag", "Bad Key"] {
        let fields = std::collections::BTreeMap::from([(key.to_string(), "value".to_string())]);
        assert!(
            super::format_cover_extras(&fields).is_err(),
            "{key} must be refused"
        );
    }
}

#[test]
fn volume_display_prefers_cover_yaml_then_falls_back_to_the_number() {
    let fields = CoverMergeFields::new("Title", "Author").with_volume("3");
    assert_eq!(fields.volume_display(), "3");
    let explicit = fields.with_extra(super::VOLUME_DISPLAY_FIELD, "CARTEA I");
    assert_eq!(explicit.volume_display(), "CARTEA I");
    assert_eq!(
        CoverMergeFields::new("Title", "Author").volume_display(),
        ""
    );
}

#[test]
fn side_volume_display_prefers_explicit_then_a_trailing_roman_numeral() {
    let fields = CoverMergeFields::new("Title", "Author").with_volume("17");
    assert_eq!(fields.side_volume_display(), "XVII");

    let display = fields
        .clone()
        .with_extra(super::VOLUME_DISPLAY_FIELD, "CARTEA XVII");
    assert_eq!(display.side_volume_display(), "XVII");

    let lowercase = fields
        .clone()
        .with_extra(super::VOLUME_DISPLAY_FIELD, "cartea xvii");
    assert_eq!(lowercase.side_volume_display(), "XVII");

    let explicit = fields
        .with_extra(super::VOLUME_DISPLAY_FIELD, "CARTEA XVII")
        .with_extra(super::SIDE_VOLUME_DISPLAY_FIELD, "17");
    assert_eq!(explicit.side_volume_display(), "17");

    assert_eq!(
        CoverMergeFields::new("Title", "Author").side_volume_display(),
        ""
    );
}

#[test]
fn side_volume_display_ignores_a_non_roman_display_line() {
    let fields = CoverMergeFields::new("Title", "Author")
        .with_volume("17")
        .with_extra(super::VOLUME_DISPLAY_FIELD, "CARTEA");
    assert_eq!(fields.side_volume_display(), "XVII");

    let invalid = fields.with_extra(super::VOLUME_DISPLAY_FIELD, "CARTEA IIII");
    assert_eq!(invalid.side_volume_display(), "XVII");
}
