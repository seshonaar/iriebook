//! Independent acceptance for the cover field editor's core configuration
//! contract, formatting choices, and toggle invariant.
//!
//! Exercises the public `cover.yaml` configuration and merge seams that the
//! Cover tab editor saves through: explicit editor values and formatting
//! choices, blank standard reverts without persisting defaults, exact sparse
//! `style.text-transform: uppercase` storage, closed legal choices with core
//! toggle transitions, `standard_value` watermark defaults, and shared
//! standard/custom name validation.

use iriebook::utilities::cover_field_config::{
    CoverFieldConfig, CoverFieldEdit, CoverFieldFormatting, CoverFieldFormattingChoice,
    CoverFieldFormattingToggle, STANDARD_COVER_FIELDS, format_cover_fields, parse_cover_fields,
    validate_cover_field_name, validate_custom_variable_name,
};
use iriebook::utilities::cover_metadata::CoverMergeFields;
use iriebook::utilities::cover_style::TextTransform;
use iriebook::utilities::types::BookMetadata;
use std::collections::BTreeMap;

fn edit(value: &str, formatting: CoverFieldFormattingChoice) -> CoverFieldEdit {
    CoverFieldEdit {
        value: value.to_string(),
        formatting,
    }
}

fn standard_edits(
    entries: [(&str, &str, CoverFieldFormattingChoice); 6],
) -> BTreeMap<String, CoverFieldEdit> {
    entries
        .into_iter()
        .map(|(name, value, formatting)| (name.to_string(), edit(value, formatting)))
        .collect()
}

fn custom_edits(
    entries: &[(&str, &str, CoverFieldFormattingChoice)],
) -> BTreeMap<String, CoverFieldEdit> {
    entries
        .iter()
        .map(|(name, value, formatting)| ((*name).to_string(), edit(value, *formatting)))
        .collect()
}

#[test]
fn editor_values_apply_explicit_formatting_choices_and_never_write_defaults() {
    let existing = parse_cover_fields(
        "Title:\n  value: Old Title\n  markdown: true\n  style:\n    text-transform: uppercase\n\
         Series: Old Series\n\
         Author:\n  markdown: true\n  style:\n    text-transform: capitalize\n\
         Tagline:\n  value: Old Tagline\n  markdown: true\n  style:\n    text-transform: lowercase\n\
         FormatOnly:\n  style:\n    text-transform: uppercase\n\
         OmittedCustom:\n  style:\n    text-transform: lowercase\n\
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
        ["FormatOnly", "Obsolete", "OmittedCustom", "Tagline"],
        "custom entries are exposed in name order, including formatting-only rows"
    );

    let standard = standard_edits([
        ("Title", "   \n", CoverFieldFormattingChoice::Uppercase),
        ("Series", "", CoverFieldFormattingChoice::Literal),
        ("Volume", "Cartea II", CoverFieldFormattingChoice::Literal),
        ("SideVolume", "  ", CoverFieldFormattingChoice::Markdown),
        ("Author", "", CoverFieldFormattingChoice::Literal),
        (
            "Blurb",
            "Cover blurb override",
            CoverFieldFormattingChoice::Markdown,
        ),
    ]);
    let custom = custom_edits(&[
        (
            "Tagline",
            "New Tagline",
            CoverFieldFormattingChoice::Markdown,
        ),
        ("Imprint", "Editura", CoverFieldFormattingChoice::Literal),
        ("BlankValued", "", CoverFieldFormattingChoice::Literal),
        ("FormatOnly", "", CoverFieldFormattingChoice::Uppercase),
    ]);
    let updated = existing.with_editor_values(&standard, &custom);

    let title = updated.get("Title").expect("formatted Title entry");
    assert_eq!(title.value, None, "blank standard value is not an override");
    assert_eq!(title.markdown, Some(true));
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));
    assert_eq!(
        updated.resolved_formatting("Title").choice(),
        CoverFieldFormattingChoice::Uppercase
    );
    assert_eq!(updated.standard_override("Title"), None);
    assert_eq!(updated.standard_override("Series"), None);
    assert!(
        updated.get("Series").is_none(),
        "a blank default-literal standard entry is omitted entirely"
    );
    let volume = updated.get("Volume").expect("plain Volume override");
    assert_eq!(volume.value.as_deref(), Some("Cartea II"));
    assert_eq!(volume.markdown, None);
    assert_eq!(volume.style.text_transform, None);
    assert_eq!(updated.standard_override("SideVolume"), None);
    let side_volume = updated
        .get("SideVolume")
        .expect("formatting-only SideVolume entry");
    assert_eq!(side_volume.value, None);
    assert_eq!(side_volume.markdown, Some(true));
    assert_eq!(
        updated.resolved_formatting("SideVolume").choice(),
        CoverFieldFormattingChoice::Markdown
    );
    assert!(
        updated.get("Author").is_none(),
        "explicit Literal replaces old capitalize formatting and omits a blank default"
    );
    let blurb = updated.get("Blurb").expect("Blurb override");
    assert_eq!(blurb.value.as_deref(), Some("Cover blurb override"));
    assert_eq!(
        blurb.markdown, None,
        "Blurb's default markdown is not stored as a deviation"
    );
    assert_eq!(
        updated.resolved_formatting("Blurb").choice(),
        CoverFieldFormattingChoice::Markdown
    );

    let tagline = updated.get("Tagline").expect("edited custom row");
    assert_eq!(tagline.value.as_deref(), Some("New Tagline"));
    assert_eq!(tagline.markdown, Some(true));
    assert_eq!(
        tagline.style.text_transform, None,
        "the explicit Markdown choice replaces old lowercase styling"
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
    let format_only = updated
        .get("FormatOnly")
        .expect("formatting-only custom row");
    assert_eq!(format_only.value.as_deref(), Some(""));
    assert_eq!(format_only.markdown, Some(true));
    assert_eq!(
        format_only.style.text_transform,
        Some(TextTransform::Uppercase)
    );
    assert!(updated.get("Obsolete").is_none());
    assert!(
        updated.get("OmittedCustom").is_none(),
        "omitted custom formatting-only rows are removed"
    );
    assert_eq!(
        updated
            .custom_entries()
            .map(|(name, _)| name)
            .collect::<Vec<_>>(),
        ["BlankValued", "FormatOnly", "Imprint", "Tagline"]
    );

    let formatted = format_cover_fields(&updated).unwrap();
    for stale in [
        "Old Title",
        "Old Series",
        "Old Tagline",
        "Gone",
        "OmittedCustom",
        "text-transform: lowercase",
        "text-transform: capitalize",
    ] {
        assert!(
            !formatted.contains(stale),
            "stale text or formatting {stale:?} must not survive a save: {formatted}"
        );
    }
    for expected in [
        "Cartea II",
        "Editura",
        "BlankValued",
        "Cover blurb override",
        "markdown: true",
        "text-transform: uppercase",
    ] {
        assert!(
            formatted.contains(expected),
            "missing {expected:?}: {formatted}"
        );
    }
    assert!(
        !formatted.contains("uppercase: true"),
        "uppercase is stored as text-transform, never a boolean: {formatted}"
    );
    let reparsed = parse_cover_fields(&formatted).unwrap();
    assert_eq!(reparsed, updated, "saved editor values must round-trip");
}

#[test]
fn formatting_choices_are_closed_and_toggles_follow_core_invariant() {
    assert!(!CoverFieldFormattingChoice::Literal.markdown());
    assert!(!CoverFieldFormattingChoice::Literal.uppercase());
    assert!(CoverFieldFormattingChoice::Markdown.markdown());
    assert!(!CoverFieldFormattingChoice::Markdown.uppercase());
    assert!(CoverFieldFormattingChoice::Uppercase.markdown());
    assert!(CoverFieldFormattingChoice::Uppercase.uppercase());
    assert!(CoverFieldFormattingChoice::Lowercase.markdown());
    assert!(!CoverFieldFormattingChoice::Lowercase.uppercase());
    assert!(CoverFieldFormattingChoice::Capitalize.markdown());
    assert!(!CoverFieldFormattingChoice::Capitalize.uppercase());

    assert_eq!(
        CoverFieldFormattingChoice::default_for("Blurb"),
        CoverFieldFormattingChoice::Markdown
    );
    for name in [
        "Title",
        "Series",
        "Volume",
        "SideVolume",
        "Author",
        "Tagline",
    ] {
        assert_eq!(
            CoverFieldFormattingChoice::default_for(name),
            CoverFieldFormattingChoice::Literal,
            "{name} defaults to literal"
        );
    }

    use CoverFieldFormattingChoice::{Capitalize, Literal, Lowercase, Markdown, Uppercase};
    use CoverFieldFormattingToggle::{Markdown as MarkdownToggle, Uppercase as UppercaseToggle};
    let transitions = [
        (Literal, MarkdownToggle, Markdown),
        (Markdown, MarkdownToggle, Literal),
        (Uppercase, MarkdownToggle, Literal),
        (Lowercase, MarkdownToggle, Literal),
        (Capitalize, MarkdownToggle, Literal),
        (Literal, UppercaseToggle, Uppercase),
        (Markdown, UppercaseToggle, Uppercase),
        (Lowercase, UppercaseToggle, Uppercase),
        (Capitalize, UppercaseToggle, Uppercase),
        (Uppercase, UppercaseToggle, Markdown),
    ];
    for (from, toggle, expected) in transitions {
        assert_eq!(
            from.toggled(toggle),
            expected,
            "{from:?}.toggled({toggle:?})"
        );
    }

    assert_eq!(CoverFieldFormatting::default_for("Title").choice(), Literal);
    assert_eq!(
        CoverFieldFormatting::default_for("Blurb").choice(),
        Markdown
    );
    let parsed = parse_cover_fields(
        "Title:\n  style:\n    text-transform: uppercase\n\
         Series:\n  style:\n    text-transform: lowercase\n\
         Volume:\n  style:\n    text-transform: capitalize\n\
         Author:\n  markdown: true\n\
         Blurb:\n  markdown: false\n\
         SideVolume: ''\n",
    )
    .unwrap();
    assert_eq!(parsed.resolved_formatting("Title").choice(), Uppercase);
    assert_eq!(parsed.resolved_formatting("Series").choice(), Lowercase);
    assert_eq!(parsed.resolved_formatting("Volume").choice(), Capitalize);
    assert_eq!(parsed.resolved_formatting("Author").choice(), Markdown);
    assert_eq!(parsed.resolved_formatting("Blurb").choice(), Literal);
    assert_eq!(parsed.resolved_formatting("SideVolume").choice(), Literal);
}

#[test]
fn exact_uppercase_storage_is_sparse_and_toggle_off_preserves_the_required_state() {
    let standard = standard_edits([
        (
            "Title",
            "Cover title",
            CoverFieldFormattingChoice::Uppercase,
        ),
        ("Series", "", CoverFieldFormattingChoice::Literal),
        ("Volume", "", CoverFieldFormattingChoice::Markdown),
        ("SideVolume", "", CoverFieldFormattingChoice::Literal),
        ("Author", "", CoverFieldFormattingChoice::Literal),
        ("Blurb", "", CoverFieldFormattingChoice::Uppercase),
    ]);
    let custom = custom_edits(&[
        ("Tagline", "Night", CoverFieldFormattingChoice::Markdown),
        ("Upper", "Shout", CoverFieldFormattingChoice::Uppercase),
        ("Plain", "Literal", CoverFieldFormattingChoice::Literal),
        ("Lower", "low", CoverFieldFormattingChoice::Lowercase),
        ("Cap", "cap", CoverFieldFormattingChoice::Capitalize),
        ("BlankNamed", "", CoverFieldFormattingChoice::Literal),
    ]);
    let updated = CoverFieldConfig::new().with_editor_values(&standard, &custom);

    let title = updated.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("Cover title"));
    assert_eq!(title.markdown, Some(true));
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));
    assert!(updated.get("Series").is_none());
    let volume = updated.get("Volume").unwrap();
    assert_eq!(volume.value, None);
    assert_eq!(volume.markdown, Some(true));
    assert_eq!(volume.style.text_transform, None);
    assert!(updated.get("SideVolume").is_none());
    assert!(updated.get("Author").is_none());
    let blurb = updated.get("Blurb").unwrap();
    assert_eq!(blurb.value, None);
    assert_eq!(
        blurb.markdown, None,
        "Blurb markdown on is the default, so only uppercase style is stored"
    );
    assert_eq!(blurb.style.text_transform, Some(TextTransform::Uppercase));

    let tagline = updated.get("Tagline").unwrap();
    assert_eq!(tagline.value.as_deref(), Some("Night"));
    assert_eq!(tagline.markdown, Some(true));
    assert_eq!(tagline.style.text_transform, None);
    let upper = updated.get("Upper").unwrap();
    assert_eq!(upper.value.as_deref(), Some("Shout"));
    assert_eq!(upper.markdown, Some(true));
    assert_eq!(upper.style.text_transform, Some(TextTransform::Uppercase));
    let plain = updated.get("Plain").unwrap();
    assert_eq!(plain.value.as_deref(), Some("Literal"));
    assert_eq!(plain.markdown, None);
    assert_eq!(plain.style.text_transform, None);
    let lower = updated.get("Lower").unwrap();
    assert_eq!(lower.value.as_deref(), Some("low"));
    assert_eq!(lower.markdown, Some(true));
    assert_eq!(lower.style.text_transform, Some(TextTransform::Lowercase));
    let cap = updated.get("Cap").unwrap();
    assert_eq!(cap.value.as_deref(), Some("cap"));
    assert_eq!(cap.markdown, Some(true));
    assert_eq!(cap.style.text_transform, Some(TextTransform::Capitalize));
    let blank_named = updated.get("BlankNamed").unwrap();
    assert_eq!(blank_named.value.as_deref(), Some(""));
    assert_eq!(blank_named.markdown, None);
    assert_eq!(blank_named.style.text_transform, None);

    let formatted = format_cover_fields(&updated).unwrap();
    for expected in [
        "Cover title",
        "Night",
        "Shout",
        "Literal",
        "text-transform: uppercase",
        "text-transform: lowercase",
        "text-transform: capitalize",
        "markdown: true",
    ] {
        assert!(
            formatted.contains(expected),
            "missing {expected:?}: {formatted}"
        );
    }
    for omitted in [
        "uppercase: true",
        "markdown: false",
        "Series",
        "SideVolume",
        "Author",
    ] {
        assert!(
            !formatted.contains(omitted),
            "default or boolean storage {omitted:?} must be omitted: {formatted}"
        );
    }
    assert_eq!(parse_cover_fields(&formatted).unwrap(), updated);

    // Toggling uppercase off leaves Markdown on; a blank Blurb returns to its
    // default Markdown state and disappears from the sparse file.
    let mut after_uppercase_off = standard.clone();
    after_uppercase_off.insert(
        "Title".to_string(),
        edit(
            "Cover title",
            CoverFieldFormattingChoice::Uppercase.toggled(CoverFieldFormattingToggle::Uppercase),
        ),
    );
    after_uppercase_off.insert(
        "Blurb".to_string(),
        edit(
            "",
            CoverFieldFormattingChoice::Uppercase.toggled(CoverFieldFormattingToggle::Uppercase),
        ),
    );
    let after = updated.with_editor_values(&after_uppercase_off, &custom);
    let title = after.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("Cover title"));
    assert_eq!(title.markdown, Some(true));
    assert_eq!(title.style.text_transform, None);
    assert!(
        after.get("Blurb").is_none(),
        "Blurb back to its default formatting leaves no entry"
    );
    assert_eq!(
        after.resolved_formatting("Title").choice(),
        CoverFieldFormattingChoice::Markdown
    );

    // Turning Markdown off falls back to literal and removes formatting keys.
    let mut literal = after_uppercase_off.clone();
    literal.insert(
        "Title".to_string(),
        edit(
            "Cover title",
            CoverFieldFormattingChoice::Markdown.toggled(CoverFieldFormattingToggle::Markdown),
        ),
    );
    let saved_literal = after.with_editor_values(&literal, &custom);
    let title = saved_literal.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("Cover title"));
    assert_eq!(title.markdown, None);
    assert_eq!(title.style.text_transform, None);

    literal.insert(
        "Title".to_string(),
        edit("", CoverFieldFormattingChoice::Literal),
    );
    let blank_literal = after.with_editor_values(&literal, &custom);
    assert!(
        blank_literal.get("Title").is_none(),
        "blank literal default leaves no entry"
    );

    // Hand-edited capitalize/lowercase choices survive an editor save that
    // sends them back, and format round-trips them exactly.
    let hand = CoverFieldConfig::new().with_editor_values(
        &standard_edits([
            (
                "Title",
                "Hand Title",
                CoverFieldFormattingChoice::Capitalize,
            ),
            (
                "Series",
                "Hand Series",
                CoverFieldFormattingChoice::Lowercase,
            ),
            ("Volume", "", CoverFieldFormattingChoice::Literal),
            ("SideVolume", "", CoverFieldFormattingChoice::Literal),
            ("Author", "", CoverFieldFormattingChoice::Literal),
            ("Blurb", "", CoverFieldFormattingChoice::Markdown),
        ]),
        &BTreeMap::new(),
    );
    assert_eq!(
        hand.resolved_formatting("Title").choice(),
        CoverFieldFormattingChoice::Capitalize
    );
    assert_eq!(
        hand.resolved_formatting("Series").choice(),
        CoverFieldFormattingChoice::Lowercase
    );
    let hand_text = format_cover_fields(&hand).unwrap();
    assert!(
        hand_text.contains("text-transform: capitalize"),
        "{hand_text}"
    );
    assert!(
        hand_text.contains("text-transform: lowercase"),
        "{hand_text}"
    );
    assert_eq!(parse_cover_fields(&hand_text).unwrap(), hand);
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
