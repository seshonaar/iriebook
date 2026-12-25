use super::*;

fn entry(value: Option<&str>) -> CoverFieldEntry {
    CoverFieldEntry {
        value: value.map(str::to_owned),
        ..CoverFieldEntry::default()
    }
}

#[test]
fn standard_bindings_and_defaults_are_declared_in_core() {
    assert_eq!(
        STANDARD_COVER_FIELDS,
        ["Title", "Series", "Volume", "SideVolume", "Author", "Blurb"]
    );
    assert!(is_standard_cover_field("Volume"));
    assert!(is_standard_cover_field("SideVolume"));
    assert!(!is_standard_cover_field("Tagline"));
    assert!(default_markdown("Blurb"));
    for field in [
        "Title",
        "Series",
        "Volume",
        "SideVolume",
        "Author",
        "Tagline",
    ] {
        assert!(
            !default_markdown(field),
            "{field} should default markdown off"
        );
    }
}

#[test]
fn parses_legacy_scalar_values_verbatim_and_coerces_scalars() {
    let config =
        parse_cover_fields("Title: Custom Title\nVolume: 3\nDraft: true\nEmpty:\nTagline: Night\n")
            .unwrap();
    assert_eq!(
        config.get("Title").and_then(|entry| entry.value.as_deref()),
        Some("Custom Title")
    );
    assert_eq!(
        config
            .get("Volume")
            .and_then(|entry| entry.value.as_deref()),
        Some("3")
    );
    assert_eq!(
        config.get("Draft").and_then(|entry| entry.value.as_deref()),
        Some("true")
    );
    assert_eq!(
        config.get("Empty").and_then(|entry| entry.value.as_deref()),
        Some("")
    );
    assert_eq!(
        config
            .get("Tagline")
            .and_then(|entry| entry.value.as_deref()),
        Some("Night")
    );
}

#[test]
fn parses_sparse_structured_entries_without_requiring_values() {
    let config = parse_cover_fields(
        "Title:\n  markdown: true\n  style:\n    text-transform: UPPERCASE\nBlurb:\n  markdown: false\n  value: |\n    Line one\n    Line two\nTagline:\n  value: Night\n  markdown: true\n  style:\n    text-transform: capitalize\n",
    )
    .unwrap();
    let title = config.get("Title").unwrap();
    assert_eq!(title.value, None);
    assert_eq!(title.markdown, Some(true));
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));
    let blurb = config.get("Blurb").unwrap();
    assert_eq!(blurb.value.as_deref(), Some("Line one\nLine two\n"));
    assert_eq!(blurb.markdown, Some(false));
    let tagline = config.get("Tagline").unwrap();
    assert_eq!(
        tagline.style.text_transform,
        Some(TextTransform::Capitalize)
    );
}

#[test]
fn rejects_reserved_invalid_nested_and_unknown_entries() {
    assert!(
        validate_cover_field_name("ISBNBarcode")
            .unwrap_err()
            .contains("reserved")
    );
    assert!(
        validate_cover_field_name("FrontArtwork")
            .unwrap_err()
            .contains("reserved")
    );
    assert!(
        validate_cover_field_name("WrapArtwork")
            .unwrap_err()
            .contains("reserved")
    );
    assert!(
        validate_cover_field_name("Bad Key")
            .unwrap_err()
            .contains("letters")
    );
    assert!(
        validate_cover_field_name("1Bad")
            .unwrap_err()
            .contains("start with a letter")
    );
    assert!(validate_cover_field_name("Tagline").is_ok());

    assert!(
        parse_cover_fields("Title:\n  override: value\n")
            .unwrap_err()
            .contains("unknown entry key")
    );
    assert!(
        parse_cover_fields("Title:\n  style:\n    color: red\n")
            .unwrap_err()
            .contains("unsupported style property")
    );
    assert!(
        parse_cover_fields("Title:\n  style:\n    text-transform: shout\n")
            .unwrap_err()
            .contains("text-transform")
    );
    assert!(
        parse_cover_fields("Title:\n  markdown: false\n  style:\n    text-transform: uppercase\n")
            .unwrap_err()
            .contains("cannot disable markdown")
    );
    assert!(
        parse_cover_fields("- one\n- two")
            .unwrap_err()
            .contains("mapping")
    );
    assert!(
        parse_cover_fields("Tagline:\n  nested: value\n")
            .unwrap_err()
            .contains("unknown entry key")
    );
}

#[test]
fn formats_sparse_yaml_and_never_duplicates_default_values() {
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
    config.insert("Volume", entry(Some("Cartea II")));
    config.insert(
        "Blurb",
        CoverFieldEntry {
            value: None,
            markdown: Some(false),
            style: CoverFieldStyle::default(),
        },
    );
    config.insert(
        "Author",
        CoverFieldEntry {
            value: None,
            markdown: Some(false),
            style: CoverFieldStyle::default(),
        },
    );
    config.insert("Series", entry(Some("   ")));
    config.insert(
        "Tagline",
        entry(Some(
            "A night that does not end\nand a morning that never comes",
        )),
    );

    let text = format_cover_fields(&config).unwrap();
    assert!(text.starts_with("# Cover variables for this book."));
    assert!(text.contains("Title:"), "{text}");
    assert!(text.contains("markdown: true"), "{text}");
    assert!(text.contains("text-transform: uppercase"), "{text}");
    assert!(text.contains("Volume: Cartea II"), "{text}");
    assert!(text.contains("Blurb:\n  markdown: false"), "{text}");
    assert!(text.contains("Tagline: |"), "{text}");
    assert!(!text.contains("Series"), "{text}");
    assert!(!text.contains("Author"), "{text}");

    let reparsed = parse_cover_fields(&text).unwrap();
    assert_eq!(
        reparsed.get("Title").unwrap().style.text_transform,
        Some(TextTransform::Uppercase)
    );
    assert_eq!(reparsed.get("Title").unwrap().value, None);
    assert_eq!(
        reparsed.get("Volume").unwrap().value.as_deref(),
        Some("Cartea II")
    );
    assert_eq!(reparsed.get("Blurb").unwrap().markdown, Some(false));
    assert_eq!(reparsed.get("Series"), None);
    assert_eq!(reparsed.get("Author"), None);
    assert_eq!(
        reparsed.get("Tagline").unwrap().value.as_deref(),
        Some("A night that does not end\nand a morning that never comes")
    );
}

#[test]
fn formatting_round_trips_empty_awkward_and_multiline_custom_values() {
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
        let mut config = CoverFieldConfig::new();
        config.insert("Tagline", entry(Some(value)));
        let text = format_cover_fields(&config).unwrap();
        assert_eq!(
            parse_cover_fields(&text)
                .unwrap()
                .get("Tagline")
                .and_then(|entry| entry.value.as_deref()),
            Some(value),
            "value {value:?} did not round-trip through {text:?}"
        );
    }
}

#[test]
fn formatting_rejects_reserved_invalid_and_contradictory_entries() {
    for key in ["ISBNBarcode", "1Tag", "Bad Key"] {
        let mut config = CoverFieldConfig::new();
        config.insert(key, entry(Some("value")));
        assert!(
            format_cover_fields(&config).is_err(),
            "{key} must be refused"
        );
    }
    let mut config = CoverFieldConfig::new();
    config.insert(
        "Title",
        CoverFieldEntry {
            value: None,
            markdown: Some(false),
            style: CoverFieldStyle {
                text_transform: Some(TextTransform::Uppercase),
            },
        },
    );
    assert!(
        format_cover_fields(&config)
            .unwrap_err()
            .contains("cannot disable markdown")
    );
}

#[test]
fn effective_formatting_defaults_and_deviations_are_sparse() {
    let config = parse_cover_fields(
        "Title:\n  style:\n    text-transform: uppercase\nTagline:\n  markdown: true\nBlurb:\n  markdown: true\nAuthor:\n  markdown: false\n",
    )
    .unwrap();
    let title = config.resolved_formatting("Title");
    assert!(title.markdown, "an active transform requires markdown");
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));
    assert!(config.resolved_formatting("Tagline").markdown);
    assert!(config.resolved_formatting("Blurb").markdown);
    assert!(!config.resolved_formatting("Author").markdown);
    assert_eq!(
        config.resolved_formatting("Series"),
        CoverFieldFormatting::default_for("Series")
    );

    let deviations = config.formatting_deviations();
    assert!(deviations.contains_key("Title"));
    assert!(deviations.contains_key("Tagline"));
    assert!(
        !deviations.contains_key("Blurb"),
        "Blurb markdown on is the default"
    );
    assert!(
        !deviations.contains_key("Author"),
        "Author markdown off is the default"
    );
}

#[test]
fn custom_variable_updates_preserve_standard_configuration_and_existing_formatting() {
    let config = parse_cover_fields(
        "Title:\n  value: Custom\n  style:\n    text-transform: uppercase\nTagline:\n  value: Old\n  markdown: true\nOld:\n  value: Gone\n",
    )
    .unwrap();
    let custom = BTreeMap::from([
        ("Tagline".to_string(), "New".to_string()),
        ("Extra".to_string(), "Added".to_string()),
    ]);
    let updated = config.with_custom_values(&custom);
    assert_eq!(
        updated.get("Title").unwrap().value.as_deref(),
        Some("Custom")
    );
    assert_eq!(
        updated.get("Title").unwrap().style.text_transform,
        Some(TextTransform::Uppercase)
    );
    assert_eq!(
        updated.get("Tagline").unwrap().value.as_deref(),
        Some("New")
    );
    assert_eq!(updated.get("Tagline").unwrap().markdown, Some(true));
    assert_eq!(
        updated.get("Extra").unwrap().value.as_deref(),
        Some("Added")
    );
    assert_eq!(updated.get("Old"), None);
    assert_eq!(
        updated.custom_values(),
        custom,
        "standard variables never appear as custom rows"
    );
}

#[test]
fn custom_variables_cannot_shadow_standard_bindings() {
    assert!(validate_custom_variable_name("Tagline").is_ok());
    let error = validate_custom_variable_name("Title").unwrap_err();
    assert!(error.contains("standard cover variable"), "{error}");
    assert!(
        validate_custom_variable_name("ISBNBarcode")
            .unwrap_err()
            .contains("reserved")
    );
}

#[test]
fn effective_markdown_follows_field_default_and_active_style() {
    assert!(!CoverFieldFormatting::default_for("Title").uses_markdown());
    assert!(CoverFieldFormatting::default_for("Blurb").uses_markdown());
    let styled = CoverFieldFormatting {
        markdown: false,
        style: CoverFieldStyle {
            text_transform: Some(TextTransform::Uppercase),
        },
    };
    assert!(
        styled.uses_markdown(),
        "an active field style requires rich-text parsing"
    );
    let config = parse_cover_fields("Blurb:\n  markdown: false\n").unwrap();
    assert!(!config.resolved_formatting("Blurb").uses_markdown());
}

fn edit(value: &str, formatting: CoverFieldFormattingChoice) -> CoverFieldEdit {
    CoverFieldEdit {
        value: value.to_string(),
        formatting,
    }
}

#[test]
fn standard_overrides_ignore_blank_values_and_editor_values_apply_formatting() {
    let existing = parse_cover_fields(
        "Title:\n  value: Old Title\n  markdown: true\n  style:\n    text-transform: uppercase\nSeries:\n  value: Old Series\nLeftover: Gone\nTagline:\n  value: Old Tagline\n  markdown: true\nTagOnly:\n  style:\n    text-transform: lowercase\n",
    )
    .unwrap();
    assert_eq!(existing.standard_override("Title"), Some("Old Title"));
    assert_eq!(existing.standard_override("Series"), Some("Old Series"));
    assert_eq!(
        existing
            .custom_entries()
            .map(|(name, _)| name)
            .collect::<Vec<_>>(),
        ["Leftover", "TagOnly", "Tagline"]
    );

    let standard = BTreeMap::from([
        (
            "Title".to_string(),
            edit("   ", CoverFieldFormattingChoice::Uppercase),
        ),
        (
            "Series".to_string(),
            edit("", CoverFieldFormattingChoice::Literal),
        ),
        (
            "Volume".to_string(),
            edit("Volume Override", CoverFieldFormattingChoice::Literal),
        ),
        (
            "SideVolume".to_string(),
            edit("", CoverFieldFormattingChoice::Literal),
        ),
        (
            "Author".to_string(),
            edit("", CoverFieldFormattingChoice::Literal),
        ),
        (
            "Blurb".to_string(),
            edit("", CoverFieldFormattingChoice::Literal),
        ),
    ]);
    let custom = BTreeMap::from([
        (
            "Tagline".to_string(),
            edit("New Tagline", CoverFieldFormattingChoice::Markdown),
        ),
        (
            "Imprint".to_string(),
            edit("Editura", CoverFieldFormattingChoice::Literal),
        ),
    ]);
    let updated = existing.with_editor_values(&standard, &custom);
    let title = updated.get("Title").unwrap();
    assert_eq!(
        title.value, None,
        "a blank standard value is not an override"
    );
    assert_eq!(title.markdown, Some(true));
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));
    assert_eq!(updated.standard_override("Series"), None);
    assert_eq!(updated.standard_override("Volume"), Some("Volume Override"));
    assert_eq!(updated.standard_override("SideVolume"), None);
    assert_eq!(
        updated.get("Tagline").unwrap().value.as_deref(),
        Some("New Tagline")
    );
    assert_eq!(updated.get("Tagline").unwrap().markdown, Some(true));
    assert_eq!(
        updated.get("Imprint").unwrap().value.as_deref(),
        Some("Editura")
    );
    assert!(updated.get("Leftover").is_none());
    assert!(updated.get("TagOnly").is_none());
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
    assert_eq!(
        CoverFieldFormattingChoice::default_for("Blurb"),
        CoverFieldFormattingChoice::Markdown
    );
    assert_eq!(
        CoverFieldFormattingChoice::default_for("Title"),
        CoverFieldFormattingChoice::Literal
    );

    use CoverFieldFormattingToggle::{Markdown as MarkdownToggle, Uppercase as UppercaseToggle};
    assert_eq!(
        CoverFieldFormattingChoice::Literal.toggled(MarkdownToggle),
        CoverFieldFormattingChoice::Markdown
    );
    assert_eq!(
        CoverFieldFormattingChoice::Markdown.toggled(MarkdownToggle),
        CoverFieldFormattingChoice::Literal
    );
    assert_eq!(
        CoverFieldFormattingChoice::Literal.toggled(UppercaseToggle),
        CoverFieldFormattingChoice::Uppercase,
        "enabling uppercase enables markdown"
    );
    assert_eq!(
        CoverFieldFormattingChoice::Markdown.toggled(UppercaseToggle),
        CoverFieldFormattingChoice::Uppercase
    );
    assert_eq!(
        CoverFieldFormattingChoice::Uppercase.toggled(UppercaseToggle),
        CoverFieldFormattingChoice::Markdown,
        "turning uppercase off leaves markdown on"
    );
    assert_eq!(
        CoverFieldFormattingChoice::Uppercase.toggled(MarkdownToggle),
        CoverFieldFormattingChoice::Literal,
        "uppercase stays active only while markdown stays on"
    );
    assert_eq!(
        CoverFieldFormattingChoice::Lowercase.toggled(UppercaseToggle),
        CoverFieldFormattingChoice::Uppercase
    );
    assert_eq!(
        CoverFieldFormattingChoice::Capitalize.toggled(MarkdownToggle),
        CoverFieldFormattingChoice::Literal
    );

    assert_eq!(
        CoverFieldFormatting::default_for("Blurb").choice(),
        CoverFieldFormattingChoice::Markdown
    );
    assert_eq!(
        parse_cover_fields("Title:\n  style:\n    text-transform: uppercase\n")
            .unwrap()
            .resolved_formatting("Title")
            .choice(),
        CoverFieldFormattingChoice::Uppercase
    );
    assert_eq!(
        parse_cover_fields("Title:\n  style:\n    text-transform: lowercase\n")
            .unwrap()
            .resolved_formatting("Title")
            .choice(),
        CoverFieldFormattingChoice::Lowercase
    );
    assert_eq!(
        parse_cover_fields("Blurb:\n  markdown: false\n")
            .unwrap()
            .resolved_formatting("Blurb")
            .choice(),
        CoverFieldFormattingChoice::Literal
    );
}

#[test]
fn editor_formatting_stores_exact_uppercase_and_preserves_markdown_after_toggle_off() {
    let existing = CoverFieldConfig::new();
    let standard = BTreeMap::from([
        (
            "Title".to_string(),
            edit("Cover title", CoverFieldFormattingChoice::Uppercase),
        ),
        (
            "Series".to_string(),
            edit("", CoverFieldFormattingChoice::Literal),
        ),
        (
            "Volume".to_string(),
            edit("", CoverFieldFormattingChoice::Markdown),
        ),
        (
            "SideVolume".to_string(),
            edit("", CoverFieldFormattingChoice::Literal),
        ),
        (
            "Author".to_string(),
            edit("", CoverFieldFormattingChoice::Literal),
        ),
        (
            "Blurb".to_string(),
            edit("", CoverFieldFormattingChoice::Uppercase),
        ),
    ]);
    let custom = BTreeMap::from([(
        "Tagline".to_string(),
        edit("Night", CoverFieldFormattingChoice::Markdown),
    )]);
    let updated = existing.with_editor_values(&standard, &custom);
    let title = updated.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("Cover title"));
    assert_eq!(title.markdown, Some(true));
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));
    let blurb = updated.get("Blurb").unwrap();
    assert_eq!(blurb.markdown, None, "Blurb markdown on is the default");
    assert_eq!(blurb.style.text_transform, Some(TextTransform::Uppercase));
    let volume = updated.get("Volume").unwrap();
    assert_eq!(volume.markdown, Some(true));
    assert_eq!(volume.style.text_transform, None);
    assert!(updated.get("Series").is_none());
    let text = format_cover_fields(&updated).unwrap();
    assert!(text.contains("text-transform: uppercase"), "{text}");
    assert!(
        !text.contains("uppercase: true"),
        "uppercase is a CSS/Markdown transform, not a stored boolean: {text}"
    );
    assert!(
        !text.contains("Series"),
        "default literal formatting is omitted"
    );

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
        "Blurb back to its default markdown leaves no formatting deviation"
    );

    let mut after_markdown_off = after_uppercase_off.clone();
    after_markdown_off.insert(
        "Title".to_string(),
        edit(
            "Cover title",
            CoverFieldFormattingChoice::Markdown.toggled(CoverFieldFormattingToggle::Markdown),
        ),
    );
    let literal = after.with_editor_values(&after_markdown_off, &custom);
    let title = literal.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("Cover title"));
    assert_eq!(title.markdown, None);
    assert_eq!(title.style.text_transform, None);
    assert!(after.get("Volume").is_some());
}
