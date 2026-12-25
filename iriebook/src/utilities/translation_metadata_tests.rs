use super::*;

fn bundle() -> MetadataBundle {
    MetadataBundle::new(vec![
        MetadataField {
            key: MetadataFieldKey::Title,
            value: "Rebeliunea călărețului".into(),
        },
        MetadataField {
            key: MetadataFieldKey::Author,
            value: "Andrei Popescu".into(),
        },
        MetadataField {
            key: MetadataFieldKey::Series,
            value: "Cronicile Nordului".into(),
        },
        MetadataField {
            key: MetadataFieldKey::Rights,
            value: "Toate drepturile rezervate.".into(),
        },
        MetadataField {
            key: MetadataFieldKey::Blurb,
            value: "[justify] Când regele dispare, **un călăreț** știe de ce.\n[right] Sfârșit."
                .into(),
        },
        MetadataField {
            key: MetadataFieldKey::Copyright,
            value: "Responsabilitatea pentru conținut aparține autorului.".into(),
        },
        MetadataField {
            key: MetadataFieldKey::Cover("CoverLine".into()),
            value: "CARTEA I".into(),
        },
        MetadataField {
            key: MetadataFieldKey::Cover("Tagline".into()),
            value: "Fiecare jurământ are un preț.".into(),
        },
    ])
    .unwrap()
}

#[test]
fn render_and_parse_round_trip_every_field_verbatim() {
    let rendered = render(&bundle());
    assert!(rendered.starts_with("# Book metadata\n"));
    assert!(rendered.contains("## Cover text: CoverLine\n\nCARTEA I\n"));
    let parsed = parse(&rendered).unwrap();
    assert_eq!(parsed, bundle());
}

#[test]
fn translation_keeps_the_source_field_order_and_values() {
    let source = bundle();
    let translated = render(&source).replace("CARTEA I", "BOOK I");
    let parsed = parse_translation(&translated, &source).unwrap();
    assert_eq!(parsed.cover_field("CoverLine"), Some("BOOK I"));
    assert_eq!(parsed.title(), Some("Rebeliunea călărețului"));
}

#[test]
fn unknown_duplicate_and_reordered_fields_are_refused() {
    let source = bundle();
    let translated = render(&source);

    let unknown = translated.replace("## Title\n", "## Tittle\n");
    assert!(
        parse_translation(&unknown, &source)
            .unwrap_err()
            .to_string()
            .contains("unknown")
            || parse_translation(&unknown, &source)
                .unwrap_err()
                .to_string()
                .contains("Unknown")
    );

    let duplicate = translated.replace("## Author\n", "## Title\n\nA second title\n\n## Author\n");
    assert!(
        parse_translation(&duplicate, &source)
            .unwrap_err()
            .to_string()
            .contains("more than once")
    );

    let reordered = translated.replacen("## Title", "## Author", 1);
    assert!(parse_translation(&reordered, &source).is_err());
}

#[test]
fn an_emptied_translation_is_refused_but_an_empty_source_field_is_allowed() {
    let source = bundle();
    let translated = render(&source).replace("Rebeliunea călărețului", "");
    assert!(
        parse_translation(&translated, &source)
            .unwrap_err()
            .to_string()
            .contains("cannot be empty")
    );

    let mut source = bundle();
    source
        .fields
        .retain(|field| field.key != MetadataFieldKey::Series);
    let translated = render(&source);
    assert!(parse_translation(&translated, &source).is_ok());
}

#[test]
fn the_blurb_keeps_its_bracket_markers_and_rich_text_dialect() {
    let source = bundle();
    let translated = render(&source).replace("[justify]", "[center]");
    let error = parse_translation(&translated, &source)
        .unwrap_err()
        .to_string();
    assert!(error.contains("square-bracket markers"), "{error}");

    let broken = render(&source).replace("[justify]", "[middle]");
    let error = parse_translation(&broken, &source).unwrap_err().to_string();
    assert!(error.contains("Back-cover blurb"), "{error}");
}

#[test]
fn blurb_color_and_size_spans_are_validated_like_the_cover_parser() {
    let source = bundle();
    let translated = render(&source).replace(
        "**un călăreț**",
        "<span style=\"color: #fbc83c; font-size: 15pt\">**un călăreț**</span>",
    );
    assert!(parse_translation(&translated, &source).is_ok());

    let broken = render(&source).replace(
        "**un călăreț**",
        "<span style=\"color: not-a-color\">un călăreț</span>",
    );
    let error = parse_translation(&broken, &source).unwrap_err().to_string();
    assert!(error.contains("Back-cover blurb"), "{error}");
}

#[test]
fn blurb_text_transform_spans_are_validated_like_the_cover_parser() {
    let source = bundle();
    let translated = render(&source).replace(
        "**un călăreț**",
        "<span style=\"text-transform: uppercase\">**un călăreț**</span>",
    );
    assert!(parse_translation(&translated, &source).is_ok());

    let broken = render(&source).replace(
        "**un călăreț**",
        "<span style=\"text-transform: shout\">un călăreț</span>",
    );
    let error = parse_translation(&broken, &source).unwrap_err().to_string();
    assert!(error.contains("Back-cover blurb"), "{error}");
    assert!(error.contains("text-transform"), "{error}");
}

#[test]
fn bracket_tokens_ignore_escaped_and_unclosed_brackets() {
    assert_eq!(
        bracket_tokens(r"[left] A \[literal] [right] B"),
        vec!["[left]".to_owned(), "[right]".to_owned()]
    );
    assert!(bracket_tokens("An [unclosed bracket").is_empty());
}

#[test]
fn values_may_not_contain_a_field_heading() {
    let error = MetadataBundle::new(vec![MetadataField {
        key: MetadataFieldKey::Blurb,
        value: "first\n## Title\nsecond".into(),
    }])
    .unwrap_err()
    .to_string();
    assert!(error.contains("##"), "{error}");
}

fn bundle_of(fields: &[(MetadataFieldKey, &str)]) -> MetadataBundle {
    MetadataBundle::new(
        fields
            .iter()
            .map(|(key, value)| MetadataField {
                key: key.clone(),
                value: (*value).to_owned(),
            })
            .collect(),
    )
    .unwrap()
}

#[test]
fn refresh_keeps_translations_and_reports_added_changed_and_removed_fields() {
    let old_source = bundle_of(&[
        (MetadataFieldKey::Title, "Titlu"),
        (MetadataFieldKey::Series, "Serie"),
        (MetadataFieldKey::Blurb, "[justify] Text vechi."),
        (MetadataFieldKey::Cover("Tagline".into()), "Vechi"),
    ]);
    let old_working = bundle_of(&[
        (MetadataFieldKey::Title, "Title"),
        (MetadataFieldKey::Series, "Series"),
        (MetadataFieldKey::Blurb, "[justify] Old text."),
        (MetadataFieldKey::Cover("Tagline".into()), "Old"),
    ]);
    let new_source = bundle_of(&[
        (MetadataFieldKey::Title, "Titlu nou"),
        (MetadataFieldKey::Series, "Serie"),
        (MetadataFieldKey::Blurb, "[justify] Text nou."),
        (MetadataFieldKey::Rights, "Drepturi."),
    ]);
    let refresh = merge_refresh(&old_source, &old_working, &new_source).unwrap();
    assert_eq!(refresh.working.title(), Some("Title"));
    assert_eq!(refresh.working.series(), Some("Series"));
    assert_eq!(refresh.working.blurb(), Some("[justify] Old text."));
    assert_eq!(refresh.working.rights(), Some("Drepturi."));
    assert_eq!(refresh.working.cover_fields().count(), 0);
    assert_eq!(refresh.fields.len(), 4);
    assert!(refresh.fields.iter().any(|field| {
        field.action == MetadataRefreshAction::Changed
            && field.key == MetadataFieldKey::Title
            && field.translation_kept
    }));
    assert!(refresh.fields.iter().any(|field| {
        field.action == MetadataRefreshAction::Added && field.key == MetadataFieldKey::Rights
    }));
    assert!(refresh.fields.iter().any(|field| {
        field.action == MetadataRefreshAction::Removed
            && field.key == MetadataFieldKey::Cover("Tagline".into())
    }));
}

#[test]
fn refresh_follows_the_new_source_for_untouched_fields() {
    let old_source = bundle_of(&[(MetadataFieldKey::Rights, "Vechi")]);
    let old_working = bundle_of(&[(MetadataFieldKey::Rights, "Vechi")]);
    let new_source = bundle_of(&[(MetadataFieldKey::Rights, "Nou")]);
    let refresh = merge_refresh(&old_source, &old_working, &new_source).unwrap();
    assert_eq!(refresh.working.rights(), Some("Nou"));
    assert_eq!(refresh.fields.len(), 1);
    assert!(!refresh.fields[0].translation_kept);
}

#[test]
fn a_changed_blurb_keeps_a_translation_only_when_its_markers_still_match() {
    let old_source = bundle_of(&[(MetadataFieldKey::Blurb, "[justify] Old.")]);
    let translated = bundle_of(&[(MetadataFieldKey::Blurb, "[justify] Vechi tradus.")]);
    let same_markers = bundle_of(&[(MetadataFieldKey::Blurb, "[justify] New source.")]);
    let kept = merge_refresh(&old_source, &translated, &same_markers).unwrap();
    assert_eq!(kept.working.blurb(), Some("[justify] Vechi tradus."));
    assert!(kept.fields[0].translation_kept);

    let different_markers = bundle_of(&[(MetadataFieldKey::Blurb, "[center] New source.")]);
    let reset = merge_refresh(&old_source, &translated, &different_markers).unwrap();
    assert_eq!(reset.working.blurb(), Some("[center] New source."));
    assert!(!reset.fields[0].translation_kept);
}

#[test]
fn an_unchanged_source_produces_no_refresh_fields() {
    let source = bundle_of(&[(MetadataFieldKey::Title, "Titlu")]);
    let working = bundle_of(&[(MetadataFieldKey::Title, "Title")]);
    let refresh = merge_refresh(&source, &working, &source).unwrap();
    assert!(refresh.is_empty());
    assert_eq!(refresh.working.title(), Some("Title"));
}

#[test]
fn cover_text_labels_allow_standard_bindings_but_not_reserved_image_slots() {
    let source = bundle_of(&[(
        MetadataFieldKey::Cover("Title".into()),
        "Custom Cover Title",
    )]);
    let rendered = render(&source);
    assert!(rendered.contains("## Cover text: Title\n\nCustom Cover Title\n"));
    let parsed = parse(&rendered).unwrap();
    assert_eq!(parsed.cover_field("Title"), Some("Custom Cover Title"));
    assert!(
        parse(&rendered.replace("Cover text: Title", "Cover text: ISBNBarcode"))
            .unwrap_err()
            .to_string()
            .contains("reserved")
    );
}

fn markdown_config() -> crate::utilities::cover_field_config::CoverFieldConfig {
    crate::utilities::cover_field_config::parse_cover_fields(
        "Title:\n  markdown: true\n  style:\n    text-transform: uppercase\n\
         Tagline:\n  markdown: true\n\
         Blurb:\n  markdown: false\n",
    )
    .unwrap()
}

#[test]
fn translation_validation_follows_effective_per_field_markdown_and_style() {
    let config = markdown_config();
    let source = bundle_of(&[
        (MetadataFieldKey::Title, "[center] Source **title**"),
        (MetadataFieldKey::Blurb, "[justify] Source blurb."),
        (
            MetadataFieldKey::Cover("Tagline".into()),
            "[right] Old **tag**",
        ),
    ]);
    let translated = render(&source)
        .replace(
            "[center] Source **title**",
            "[center] Translated <span style=\"color: #ff0000\">**title**</span>",
        )
        .replace("Old **tag**", "New *tag*")
        .replace(
            "[justify] Source blurb.",
            "[center] Translated **blurb literal",
        );
    let parsed = parse_translation_with_config(&translated, &source, &config).unwrap();
    assert!(
        parsed
            .title()
            .unwrap()
            .contains("<span style=\"color: #ff0000\">")
    );
    assert_eq!(parsed.blurb(), Some("[center] Translated **blurb literal"));
    assert_eq!(parsed.cover_field("Tagline"), Some("[right] New *tag*"));

    let bad_title = translated.replace(
        "<span style=\"color: #ff0000\">**title**</span>",
        "<span style=\"color: not-a-color\">title</span>",
    );
    let error = parse_translation_with_config(&bad_title, &source, &config)
        .unwrap_err()
        .to_string();
    assert!(error.contains("Title"), "{error}");
    assert!(error.contains("paragraph 1"), "{error}");

    let changed_markers = translated.replace("[right] New *tag*", "New *tag*");
    let error = parse_translation_with_config(&changed_markers, &source, &config)
        .unwrap_err()
        .to_string();
    assert!(error.contains("Tagline"), "{error}");
    assert!(error.contains("square-bracket"), "{error}");

    let bad_tag = translated.replace("New *tag*", "New <span style=\"color: nope\">tag</span>");
    let error = parse_translation_with_config(&bad_tag, &source, &config)
        .unwrap_err()
        .to_string();
    assert!(error.contains("Tagline"), "{error}");

    let default_config = crate::utilities::cover_field_config::CoverFieldConfig::new();
    let literal_title = source
        .fields()
        .iter()
        .map(|field| MetadataField {
            key: field.key.clone(),
            value: if field.key == MetadataFieldKey::Title {
                "**literal title".into()
            } else {
                field.value.clone()
            },
        })
        .collect();
    let literal_title = MetadataBundle::new(literal_title).unwrap();
    assert!(
        parse_translation_with_config(&render(&literal_title), &source, &default_config).is_ok(),
        "fields with markdown off keep unmatched markup literal"
    );
}

#[test]
fn metadata_refresh_uses_effective_markdown_when_keeping_translations() {
    let config = refresh_config();
    let old_source = bundle_of(&[
        (MetadataFieldKey::Blurb, "[justify] Old."),
        (MetadataFieldKey::Cover("Tagline".into()), "[right] Old tag"),
    ]);
    let old_working = bundle_of(&[
        (MetadataFieldKey::Blurb, "[center] Vechi tradus."),
        (
            MetadataFieldKey::Cover("Tagline".into()),
            "[left] Tag translated",
        ),
    ]);
    let new_source = bundle_of(&[
        (MetadataFieldKey::Blurb, "[justify] New source."),
        (MetadataFieldKey::Cover("Tagline".into()), "[right] New tag"),
    ]);
    let refresh =
        merge_refresh_with_config(&old_source, &old_working, &new_source, &config).unwrap();
    assert_eq!(refresh.working.blurb(), Some("[center] Vechi tradus."));
    assert!(
        refresh
            .fields
            .iter()
            .any(|field| { field.key == MetadataFieldKey::Blurb && field.translation_kept })
    );
    assert_eq!(
        refresh.working.cover_field("Tagline"),
        Some("[right] New tag")
    );
    assert!(refresh.fields.iter().any(|field| {
        field.key == MetadataFieldKey::Cover("Tagline".into()) && !field.translation_kept
    }));
}

fn refresh_config() -> crate::utilities::cover_field_config::CoverFieldConfig {
    crate::utilities::cover_field_config::parse_cover_fields(
        "Tagline:\n  markdown: true\nBlurb:\n  markdown: false\n",
    )
    .unwrap()
}
