use super::*;
use crate::utilities::cover_field_config::parse_cover_fields;
use crate::utilities::cover_metadata::CoverMergeFields;
use crate::utilities::cover_template::TemplatePlaceholderRole;
use crate::utilities::types::BookMetadata;
use serde_json::Value;

fn span_text<'a>(
    rich: &'a RichText,
    span: &'a crate::utilities::cover_rich_text::RichTextSpan,
) -> &'a str {
    &rich.plain_text[span.start_byte..span.end_byte]
}

#[test]
fn field_markdown_uses_effective_standard_and_custom_settings() {
    let config = parse_cover_fields(
        "Title:\n  markdown: true\n\
         Series:\n  markdown: true\n  style:\n    text-transform: uppercase\n\
         Tagline:\n  value: '[center] **Tag** words'\n  markdown: true\n\
         Blurb:\n  markdown: false\n\
         Motto: '**Motto** literal'\n",
    )
    .unwrap();
    let merge = CoverMergeFields::new("**Mixed** title", "Author")
        .with_series("[right] **Series**")
        .with_blurb("[right] **open")
        .with_cover_config(&config);

    let prepared = prepare_merge(&merge).unwrap();
    let row = &prepared.row["rows"][0];
    assert_eq!(row["Title"], "Mixed title");
    assert_eq!(row["Series"], "SERIES");
    assert_eq!(row["Tagline"], "Tag words");
    assert_eq!(
        row["Blurb"], "[right] **open",
        "disabled markdown must keep the value literal"
    );
    assert_eq!(
        row["Motto"], "**Motto** literal",
        "custom fields stay literal unless markdown is explicitly enabled"
    );
    assert!(!prepared.rich_text.contains_key("Blurb"));
    assert!(!prepared.rich_text.contains_key("Motto"));

    let title = prepared.rich_text.get("Title").unwrap();
    assert_eq!(title.plain_text, "Mixed title");
    assert_eq!(title.spans.len(), 1);
    assert!(title.spans[0].bold);
    assert_eq!(span_text(title, &title.spans[0]), "Mixed");

    let series = prepared.rich_text.get("Series").unwrap();
    assert_eq!(
        series.paragraphs[0].alignment,
        Some(ParagraphAlignment::Right)
    );
    assert_eq!(series.spans.len(), 1);
    assert!(series.spans[0].bold);
    assert_eq!(span_text(series, &series.spans[0]), "SERIES");

    let tagline = prepared.rich_text.get("Tagline").unwrap();
    assert_eq!(
        tagline.paragraphs[0].alignment,
        Some(ParagraphAlignment::Center)
    );
    assert_eq!(tagline.spans.len(), 1);
    assert_eq!(span_text(tagline, &tagline.spans[0]), "Tag");
}

#[test]
fn metadata_defaults_follow_field_toggles_and_base_style() {
    let metadata = BookMetadata {
        title: "Mixed **Title**".to_string(),
        author: "Author".to_string(),
        ..BookMetadata::default()
    };
    let config = parse_cover_fields(
        "Title:\n  markdown: true\n  style:\n    text-transform: uppercase\n\
         Author:\n  style:\n    text-transform: uppercase\n\
         Blurb:\n  markdown: false\n",
    )
    .unwrap();
    let merge = CoverMergeFields::from_metadata_with_config(
        &metadata,
        Some("[center] **Blurb** default".to_string()),
        &config,
    );

    let prepared = prepare_merge(&merge).unwrap();
    let row = &prepared.row["rows"][0];
    assert_eq!(row["Title"], "MIXED TITLE");
    assert_eq!(
        row["Author"], "AUTHOR",
        "an active field transform applies to the metadata default too"
    );
    assert_eq!(row["Blurb"], "[center] **Blurb** default");

    let title = prepared.rich_text.get("Title").unwrap();
    assert!(title.paragraphs[0].alignment.is_none());
    assert_eq!(title.spans.len(), 1);
    assert!(title.spans[0].bold);
    assert_eq!(span_text(title, &title.spans[0]), "TITLE");
    assert!(!prepared.rich_text.contains_key("Author"));
    assert!(!prepared.rich_text.contains_key("Blurb"));
}

#[test]
fn field_base_style_preserves_paragraph_markers_and_inline_override_restore() {
    let config = parse_cover_fields(
        "Tagline:\n  value: '[center] one <span style=\"text-transform: lowercase\">TWO</span> THREE'\n  markdown: true\n  style:\n    text-transform: uppercase\n",
    )
    .unwrap();
    let merge = CoverMergeFields::new("Title", "Author").with_cover_config(&config);

    let prepared = prepare_merge(&merge).unwrap();
    let row = &prepared.row["rows"][0];
    assert_eq!(row["Tagline"], "ONE two THREE");
    let rich = prepared.rich_text.get("Tagline").unwrap();
    assert_eq!(
        rich.paragraphs[0].alignment,
        Some(ParagraphAlignment::Center)
    );
}

#[test]
fn disabled_markdown_keeps_invalid_markup_literal_and_enabled_reports_field_errors() {
    let disabled = parse_cover_fields("Blurb:\n  markdown: false\n").unwrap();
    let literal = CoverMergeFields::new("Title **open", "Author")
        .with_blurb("[right] **open")
        .with_cover_config(&disabled);
    let prepared = prepare_merge(&literal).unwrap();
    let row = &prepared.row["rows"][0];
    assert_eq!(row["Title"], "Title **open");
    assert_eq!(row["Blurb"], "[right] **open");
    assert!(prepared.rich_text.is_empty());

    let enabled = parse_cover_fields("Title:\n  markdown: true\n").unwrap();
    let invalid = CoverMergeFields::new("**open", "Author").with_cover_config(&enabled);
    let error = prepare_merge(&invalid).unwrap_err();
    assert!(
        error.to_string().contains("Title formatting: paragraph 1"),
        "{error}"
    );
}

#[test]
fn rich_text_commands_target_a_non_blurb_field_with_placeholder_offset() {
    let rich = parse_rich_text("[right] **Bold** title").unwrap();
    let placeholders = [TemplatePlaceholderFact {
        field: "Title".to_string(),
        role: TemplatePlaceholderRole::Text,
        anchor: TemplatePlaceholderAnchor::Text {
            story: 7,
            start: 20,
            end: 31,
        },
    }];
    let commands = rich_text_commands(
        &placeholders,
        &BTreeMap::from([("Title".to_string(), rich)]),
        0,
    )
    .unwrap();

    assert!(
        commands
            .iter()
            .any(|command| command == "type.align={\"align\":\"right\"}")
    );
    assert!(
        commands
            .iter()
            .any(|command| command == "type.bold={\"on\":true}")
    );
    let inspect_selection = |expected: &str| {
        commands.iter().any(|command| {
            command
                .strip_prefix("text.select=")
                .and_then(|json| serde_json::from_str::<Value>(json).ok())
                .is_some_and(|value| {
                    value["story"] == 7
                        && format!("{}..{}", value["anchor"], value["focus"]) == expected
                })
        })
    };
    assert!(inspect_selection("20..20"), "{commands:?}");
    assert!(inspect_selection("20..24"), "{commands:?}");
}

#[test]
fn field_level_transform_combines_with_emphasis_and_inline_color() {
    let config = parse_cover_fields(
        "Tagline:\n  value: '**loud** <span style=\"color: #ff0000\">red</span> word'\n  markdown: true\n  style:\n    text-transform: uppercase\n",
    )
    .unwrap();
    let merge = CoverMergeFields::new("Title", "Author").with_cover_config(&config);

    let prepared = prepare_merge(&merge).unwrap();
    let row = &prepared.row["rows"][0];
    assert_eq!(row["Tagline"], "LOUD RED WORD");
    let rich = prepared.rich_text.get("Tagline").unwrap();
    assert_eq!(rich.spans.len(), 2);
    assert!(rich.spans[0].bold);
    assert_eq!(span_text(rich, &rich.spans[0]), "LOUD");
    assert_eq!(rich.spans[1].color.as_deref(), Some("#ff0000"));
    assert_eq!(span_text(rich, &rich.spans[1]), "RED");
}
