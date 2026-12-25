//! Independent acceptance for the cover field editor's core configuration
//! contract.
//!
//! Exercises the public `cover.yaml` configuration and merge seams that the
//! Cover tab editor saves through: explicit editor values replace overrides
//! and custom rows while preserving formatting, blank standard rows revert
//! to and never persist derived defaults, `standard_value` exposes the
//! metadata/blurb defaults used as watermarks, and the shared validation
//! keeps standard names owned by standard rows.

use iriebook::utilities::cover_field_config::{
    STANDARD_COVER_FIELDS, format_cover_fields, parse_cover_fields, validate_cover_field_name,
    validate_custom_variable_name,
};
use iriebook::utilities::cover_metadata::CoverMergeFields;
use iriebook::utilities::cover_style::TextTransform;
use iriebook::utilities::types::BookMetadata;
use std::collections::BTreeMap;

fn standard_values(entries: [(&str, &str); 6]) -> BTreeMap<String, String> {
    entries
        .into_iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

fn custom_values(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    entries
        .iter()
        .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
        .collect()
}

#[test]
fn editor_values_clear_blank_standard_overrides_preserve_formatting_and_never_write_defaults() {
    let existing = parse_cover_fields(
        "Title:\n  value: Old Title\n  markdown: true\n  style:\n    text-transform: uppercase\n\
         Series: Old Series\n\
         Author:\n  markdown: true\n  style:\n    text-transform: capitalize\n\
         Tagline:\n  value: Old Tagline\n  markdown: true\n  style:\n    text-transform: lowercase\n\
         FormatOnly:\n  style:\n    text-transform: uppercase\n\
         Obsolete: Gone\n",
    )
    .unwrap();
    assert_eq!(existing.standard_override("Title"), Some("Old Title"));
    assert_eq!(existing.standard_override("Series"), Some("Old Series"));
    assert_eq!(
        existing.standard_override("Author"),
        None,
        "a formatting-only standard entry is not an override"
    );
    assert_eq!(
        existing
            .custom_entries()
            .map(|(name, _)| name)
            .collect::<Vec<_>>(),
        ["FormatOnly", "Obsolete", "Tagline"],
        "custom entries are exposed in name order, including formatting-only rows"
    );

    let standard = standard_values([
        ("Title", "   \n"),
        ("Series", ""),
        ("Volume", "Cartea II"),
        ("SideVolume", "  "),
        ("Author", ""),
        ("Blurb", "Cover blurb override"),
    ]);
    let custom = custom_values(&[
        ("Tagline", "New Tagline"),
        ("Imprint", "Editura"),
        ("BlankValued", ""),
    ]);
    let updated = existing.with_editor_values(&standard, &custom);

    let title = updated.get("Title").expect("formatted Title entry");
    assert_eq!(title.value, None, "blank standard value is not an override");
    assert_eq!(title.markdown, Some(true));
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));
    assert_eq!(updated.standard_override("Title"), None);
    assert_eq!(updated.standard_override("Series"), None);
    assert!(
        updated.get("Series").is_none(),
        "a blank unformatted standard entry is omitted entirely"
    );
    assert_eq!(updated.standard_override("Volume"), Some("Cartea II"));
    assert_eq!(updated.standard_override("SideVolume"), None);
    assert_eq!(updated.standard_override("Author"), None);
    let author = updated.get("Author").expect("formatted Author entry");
    assert_eq!(author.value, None);
    assert_eq!(author.markdown, Some(true));
    assert_eq!(
        author.style.text_transform,
        Some(TextTransform::Capitalize),
        "formatting survives clearing a standard override"
    );
    assert_eq!(
        updated.standard_override("Blurb"),
        Some("Cover blurb override")
    );
    assert!(updated.resolved_formatting("Title").uses_markdown());

    let tagline = updated.get("Tagline").expect("edited custom row");
    assert_eq!(tagline.value.as_deref(), Some("New Tagline"));
    assert_eq!(tagline.markdown, Some(true));
    assert_eq!(
        tagline.style.text_transform,
        Some(TextTransform::Lowercase),
        "custom formatting follows the same-named row"
    );
    assert_eq!(
        updated
            .get("Imprint")
            .and_then(|entry| entry.value.as_deref()),
        Some("Editura")
    );
    assert_eq!(
        updated
            .get("BlankValued")
            .and_then(|entry| entry.value.as_deref()),
        Some(""),
        "a custom row with a name stays even when its value is empty"
    );
    assert!(updated.get("Obsolete").is_none());
    assert!(
        updated.get("FormatOnly").is_none(),
        "omitted custom rows are removed"
    );
    assert_eq!(
        updated
            .custom_entries()
            .map(|(name, _)| name)
            .collect::<Vec<_>>(),
        ["BlankValued", "Imprint", "Tagline"]
    );

    let formatted = format_cover_fields(&updated).unwrap();
    for stale in ["Old Title", "Old Series", "Old Tagline", "Gone"] {
        assert!(
            !formatted.contains(stale),
            "stale text {stale:?} must not survive a save: {formatted}"
        );
    }
    assert!(formatted.contains("Cartea II"), "{formatted}");
    assert!(formatted.contains("Editura"), "{formatted}");
    assert!(formatted.contains("markdown: true"), "{formatted}");
    assert!(
        formatted.contains("text-transform: uppercase"),
        "{formatted}"
    );
    assert!(
        formatted.contains("text-transform: capitalize"),
        "{formatted}"
    );
    assert!(
        formatted.contains("text-transform: lowercase"),
        "{formatted}"
    );
    let reparsed = parse_cover_fields(&formatted).unwrap();
    assert_eq!(reparsed, updated, "saved editor values must round-trip");
}

#[test]
fn standard_value_exposes_derived_defaults_and_blank_overrides_do_not_shadow_them() {
    let metadata = BookMetadata {
        title: "Derived Title".into(),
        author: "Derived Author".into(),
        belongs_to_collection: Some("Derived Series".into()),
        group_position: Some(7),
        ..BookMetadata::default()
    };
    let fields =
        CoverMergeFields::from_metadata(&metadata, Some("Derived blurb.\nSecond line.".into()));
    assert_eq!(fields.standard_value("Title"), "Derived Title");
    assert_eq!(fields.standard_value("Series"), "Derived Series");
    assert_eq!(fields.standard_value("Volume"), "7");
    assert_eq!(fields.standard_value("SideVolume"), "VII");
    assert_eq!(fields.standard_value("Author"), "Derived Author");
    assert_eq!(
        fields.standard_value("Blurb"),
        "Derived blurb.\nSecond line."
    );
    assert_eq!(fields.standard_value("Unknown"), "");
    assert_eq!(fields.standard_value("Tagline"), "");

    let config = parse_cover_fields(
        "Title: '  '\nSeries: ''\nVolume: Cartea VII\nSideVolume: \"\\t\"\nAuthor:\n  markdown: true\nBlurb: '   '\n",
    )
    .unwrap();
    for name in STANDARD_COVER_FIELDS {
        let expected = if name == "Volume" {
            Some("Cartea VII")
        } else {
            None
        };
        assert_eq!(
            config.standard_override(name),
            expected,
            "blank overrides do not shadow the default for {name}"
        );
    }

    let merged = fields.with_cover_config(&config);
    assert_eq!(merged.title, "Derived Title");
    assert_eq!(merged.series.as_deref(), Some("Derived Series"));
    assert_eq!(merged.volume.as_deref(), Some("Cartea VII"));
    assert_eq!(
        merged.side_volume.as_deref(),
        Some("VII"),
        "a Volume override does not rewrite the independent SideVolume default"
    );
    assert_eq!(merged.author, "Derived Author");
    assert_eq!(
        merged.blurb.as_deref(),
        Some("Derived blurb.\nSecond line.")
    );
    assert_eq!(merged.standard_value("Volume"), "Cartea VII");
    assert_eq!(merged.standard_value("SideVolume"), "VII");
    assert_eq!(merged.standard_value("Title"), "Derived Title");
}

#[test]
fn standard_and_custom_name_validation_keeps_standard_bindings_owned_by_standard_rows() {
    for name in STANDARD_COVER_FIELDS {
        assert!(
            validate_cover_field_name(name).is_ok(),
            "standard binding {name} is a valid cover field"
        );
        let error = validate_custom_variable_name(name).unwrap_err();
        assert!(error.contains("standard cover variable"), "{name}: {error}");
    }
    for reserved in ["FrontArtwork", "WrapArtwork", "ISBNBarcode"] {
        for error in [
            validate_cover_field_name(reserved).unwrap_err(),
            validate_custom_variable_name(reserved).unwrap_err(),
        ] {
            assert!(error.contains("reserved"), "{reserved}: {error}");
        }
    }
    for invalid in ["", "1Bad", "Bad Key", "Bad!", &"A".repeat(65)] {
        assert!(
            validate_custom_variable_name(invalid).is_err(),
            "{invalid:?} must be refused"
        );
    }
    for valid in ["Tagline", "Imprint-2", "Volume_extra"] {
        assert!(
            validate_custom_variable_name(valid).is_ok(),
            "{valid:?} must be accepted"
        );
    }
}
