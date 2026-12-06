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
            key: MetadataFieldKey::Cover("VolumeDisplay".into()),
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
    assert!(rendered.contains("## Cover text: VolumeDisplay\n\nCARTEA I\n"));
    let parsed = parse(&rendered).unwrap();
    assert_eq!(parsed, bundle());
}

#[test]
fn translation_keeps_the_source_field_order_and_values() {
    let source = bundle();
    let translated = render(&source).replace("CARTEA I", "BOOK I");
    let parsed = parse_translation(&translated, &source).unwrap();
    assert_eq!(parsed.cover_field("VolumeDisplay"), Some("BOOK I"));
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
