use super::*;
use crate::utilities::cover_field_config::{CoverFieldConfig, CoverFieldEntry, parse_cover_fields};
use crate::utilities::cover_style::{CoverFieldStyle, TextTransform};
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
    assert_eq!(fields.side_volume.as_deref(), Some("III"));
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
        parse_cover_fields("ISBNBarcode: /tmp/override.png")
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
    assert!(fields.side_volume.is_none());
    assert!(fields.blurb.is_none());

    assert!(CoverMergeFields::new("", "Author").validate().is_err());
    assert!(CoverMergeFields::new("Title", "").validate().is_err());
}

#[test]
fn standard_overrides_apply_and_custom_fields_remain_extras() {
    let metadata = BookMetadata {
        title: "Metadata Title".to_string(),
        author: "Metadata Author".to_string(),
        belongs_to_collection: Some("Metadata Series".to_string()),
        group_position: Some(2),
        ..BookMetadata::default()
    };
    let config = parse_cover_fields(
        "Title: Cover Title\nSeries: Cover Series\nVolume: Cartea II\nSideVolume: II\nAuthor: Cover Author\nBlurb: Cover blurb\nTagline: Night\nTitleDisplay: Ignored legacy key\n",
    )
    .unwrap();
    let fields =
        CoverMergeFields::from_metadata_with_config(&metadata, Some("File blurb".into()), &config);

    assert_eq!(fields.title, "Cover Title");
    assert_eq!(fields.series.as_deref(), Some("Cover Series"));
    assert_eq!(fields.volume.as_deref(), Some("Cartea II"));
    assert_eq!(fields.side_volume.as_deref(), Some("II"));
    assert_eq!(fields.author, "Cover Author");
    assert_eq!(fields.blurb.as_deref(), Some("Cover blurb"));
    assert_eq!(
        fields.extras.get("Tagline").map(String::as_str),
        Some("Night")
    );
    assert_eq!(
        fields.extras.get("TitleDisplay").map(String::as_str),
        Some("Ignored legacy key"),
        "a removed derived field is just an ordinary custom name now"
    );
}

#[test]
fn blank_standard_override_falls_back_to_metadata_defaults() {
    let metadata = BookMetadata {
        title: "Metadata Title".to_string(),
        author: "Metadata Author".to_string(),
        group_position: Some(2),
        ..BookMetadata::default()
    };
    let config = parse_cover_fields("Title: '   '\nSideVolume:\n").unwrap();
    let fields =
        CoverMergeFields::from_metadata_with_config(&metadata, Some("File blurb".into()), &config);
    assert_eq!(fields.title, "Metadata Title");
    assert_eq!(fields.side_volume.as_deref(), Some("II"));
    assert_eq!(fields.blurb.as_deref(), Some("File blurb"));
}

#[test]
fn side_volume_defaults_to_the_metadata_roman_numeral_independently_of_volume_override() {
    let metadata = BookMetadata {
        title: "Title".to_string(),
        author: "Author".to_string(),
        group_position: Some(17),
        ..BookMetadata::default()
    };
    let config = parse_cover_fields("Volume: CARTEA I\n").unwrap();
    let fields = CoverMergeFields::from_metadata_with_config(&metadata, None, &config);
    assert_eq!(fields.volume.as_deref(), Some("CARTEA I"));
    assert_eq!(
        fields.side_volume.as_deref(),
        Some("XVII"),
        "SideVolume keeps its own metadata default until overridden"
    );
    assert_eq!(
        CoverMergeFields::new("Title", "Author").side_volume(),
        "",
        "a missing volume merges blank"
    );
}

#[test]
fn formatting_deviations_travel_with_the_merge_fields() {
    let metadata = BookMetadata {
        title: "Title".to_string(),
        author: "Author".to_string(),
        ..BookMetadata::default()
    };
    let mut config = CoverFieldConfig::new();
    config.insert(
        "Title",
        CoverFieldEntry {
            value: None,
            markdown: Some(true),
            style: CoverFieldStyle {
                text_transform: Some(TextTransform::Uppercase),
            },
        },
    );
    config.insert(
        "Blurb",
        CoverFieldEntry {
            value: None,
            markdown: Some(false),
            style: CoverFieldStyle::default(),
        },
    );
    let fields = CoverMergeFields::from_metadata_with_config(&metadata, None, &config);
    let title = fields.field_formatting("Title");
    assert!(title.markdown);
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));
    assert!(!fields.field_formatting("Blurb").markdown);
    assert!(!fields.field_formatting("Author").markdown);
    assert!(fields.field_formatting("Tagline").style.is_empty());
}

#[test]
fn standard_value_exposes_derived_defaults_without_applying_overrides() {
    let metadata = BookMetadata {
        title: "Synthetic Title".to_string(),
        author: "Synthetic Author".to_string(),
        belongs_to_collection: Some("Synthetic Series".to_string()),
        group_position: Some(2),
        ..BookMetadata::default()
    };
    let fields = CoverMergeFields::from_metadata(&metadata, Some("A synthetic blurb.".to_string()));
    assert_eq!(fields.standard_value("Title"), "Synthetic Title");
    assert_eq!(fields.standard_value("Series"), "Synthetic Series");
    assert_eq!(fields.standard_value("Volume"), "2");
    assert_eq!(fields.standard_value("SideVolume"), "II");
    assert_eq!(fields.standard_value("Author"), "Synthetic Author");
    assert_eq!(fields.standard_value("Blurb"), "A synthetic blurb.");
    assert_eq!(fields.standard_value("Unknown"), "");

    let overridden = fields.with_cover_config(&parse_cover_fields("Volume: Cartea I\n").unwrap());
    assert_eq!(overridden.standard_value("Volume"), "Cartea I");
    assert_eq!(
        overridden.standard_value("SideVolume"),
        "II",
        "Volume override does not rewrite the independent SideVolume default"
    );
}
