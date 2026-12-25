//! Independent acceptance for per-field rich text and field-level cover styles.
//!
//! Exercises the public parser, sparse configuration, and merge-field seams:
//! field-level `text-transform` covers the whole effective value while
//! paragraph markers stay syntax and inline spans override/restore the base;
//! effective markdown mode follows per-field defaults and sparse deviations;
//! disabled fields stay literal; metadata defaults and overrides carry their
//! configured formatting into merge records.

use iriebook::utilities::cover_field_config::{
    CoverFieldConfig, CoverFieldFormatting, format_cover_fields, parse_cover_fields,
};
use iriebook::utilities::cover_metadata::CoverMergeFields;
use iriebook::utilities::cover_rich_text::{ParagraphAlignment, parse, parse_with_style};
use iriebook::utilities::cover_style::{CoverFieldStyle, TextTransform};
use iriebook::utilities::types::BookMetadata;

#[test]
fn field_base_transform_keeps_markers_and_restores_after_inline_span() {
    let style = CoverFieldStyle {
        text_transform: Some(TextTransform::Uppercase),
    };
    let rich = parse_with_style(
        "[center] first <span style=\"text-transform: lowercase\">small</span> LAST\n\
         [right] second **bold** and <span style=\"text-transform: capitalize\">capital words</span>",
        &style,
    )
    .unwrap();

    assert_eq!(
        rich.plain_text, "FIRST small LAST\nSECOND BOLD AND Capital Words",
        "the base transform must cover the whole field, inline spans override it, and paragraph markers stay untransformed"
    );
    assert_eq!(rich.paragraphs.len(), 2);
    assert_eq!(
        rich.paragraphs[0].alignment,
        Some(ParagraphAlignment::Center)
    );
    assert_eq!(
        rich.paragraphs[1].alignment,
        Some(ParagraphAlignment::Right)
    );
    assert_eq!(
        &rich.plain_text[rich.paragraphs[0].start_byte..rich.paragraphs[0].end_byte],
        "FIRST small LAST"
    );
    assert_eq!(
        &rich.plain_text[rich.paragraphs[1].start_byte..rich.paragraphs[1].end_byte],
        "SECOND BOLD AND Capital Words"
    );

    assert_eq!(
        rich.spans.len(),
        1,
        "text-transform changes characters before merge; only emphasis produces ranges"
    );
    let bold = &rich.spans[0];
    assert_eq!(
        &rich.plain_text[bold.start_byte..bold.end_byte],
        "BOLD",
        "span byte offsets must address the transformed text"
    );
    assert!(bold.bold && !bold.italic);
    assert!(bold.color.is_none() && bold.size_pt.is_none());

    // The default-style entry point stays literal for transforms.
    let plain = parse("first second").unwrap();
    assert_eq!(plain.plain_text, "first second");
    assert_eq!(
        parse_with_style("first second", &CoverFieldStyle::default())
            .unwrap()
            .plain_text,
        "first second"
    );

    // Paragraph numbering remains one-based when base formatting is active.
    let error = parse_with_style("ok\n[center] **open", &style).unwrap_err();
    assert_eq!(error.paragraph, 2, "{error}");
    assert!(error.message.contains("**bold**"), "{error}");
}

#[test]
fn effective_markdown_mode_is_per_field_and_sparse_config_preserves_it() {
    assert!(!CoverFieldFormatting::default_for("Title").uses_markdown());
    assert!(!CoverFieldFormatting::default_for("Tagline").uses_markdown());
    assert!(CoverFieldFormatting::default_for("Blurb").uses_markdown());

    let config = parse_cover_fields(
        "Title:\n  markdown: true\n  style:\n    text-transform: uppercase\n\
         Series:\n  style:\n    text-transform: capitalize\n\
         Blurb:\n  markdown: false\n\
         Tagline:\n  value: '**Tag** words'\n  markdown: true\n\
         Motto:\n  value: '**Motto** literal'\n",
    )
    .unwrap();

    let title = config.resolved_formatting("Title");
    assert!(title.uses_markdown());
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));

    let series = config.resolved_formatting("Series");
    assert!(
        series.uses_markdown(),
        "an active field transform requires effective markdown even without an explicit flag"
    );
    assert_eq!(series.style.text_transform, Some(TextTransform::Capitalize));

    assert!(!config.resolved_formatting("Blurb").uses_markdown());
    assert!(config.resolved_formatting("Tagline").uses_markdown());
    assert!(!config.resolved_formatting("Motto").uses_markdown());
    assert_eq!(
        config.get("Series").unwrap().markdown,
        None,
        "the effective markdown mode is derived, not copied into the sparse entry"
    );

    let deviations = config.formatting_deviations();
    let names: Vec<_> = deviations.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        ["Blurb", "Series", "Tagline", "Title"],
        "plain custom values at default formatting are not formatting deviations: {names:?}"
    );
    assert!(!deviations["Blurb"].uses_markdown());
    assert_eq!(
        deviations["Title"].style.text_transform,
        Some(TextTransform::Uppercase)
    );

    let formatted = format_cover_fields(&config).unwrap();
    assert!(
        formatted.contains("text-transform: uppercase"),
        "{formatted}"
    );
    assert!(
        formatted.contains("text-transform: capitalize"),
        "{formatted}"
    );
    assert!(formatted.contains("markdown: false"), "{formatted}");
    assert!(
        formatted.contains("markdown: true"),
        "explicit markdown-only deviations stay sparse and visible: {formatted}"
    );
    assert_eq!(
        parse_cover_fields(&formatted).unwrap(),
        config,
        "per-field formatting must round-trip without copying defaults"
    );
    assert!(!formatted.contains("Metadata"), "{formatted}");
    assert!(!formatted.contains("Motto: '**Motto**'"));

    // Refusal invariant remains: an active transform cannot sit beside
    // markdown disabled.
    let error = parse_cover_fields(
        "Tagline:\n  markdown: false\n  style:\n    text-transform: uppercase\n",
    )
    .unwrap_err();
    assert!(error.contains("cannot disable markdown"), "{error}");
}

#[test]
fn merge_fields_carry_configured_formatting_for_metadata_defaults_and_overrides() {
    let config = parse_cover_fields(
        "Title:\n  markdown: true\n  style:\n    text-transform: uppercase\n\
         Author:\n  value: '[right] override <span style=\"text-transform: lowercase\">small</span>'\n  style:\n    text-transform: uppercase\n\
         Series:\n  markdown: true\n  style:\n    text-transform: lowercase\n\
         Blurb:\n  style:\n    text-transform: uppercase\n\
         Tagline:\n  value: '**Custom** tagline'\n  markdown: true\n\
         Motto:\n  value: '**Literal** custom'\n",
    )
    .unwrap();
    let metadata = BookMetadata {
        title: "Metadata **Title**".into(),
        author: "Metadata Author".into(),
        belongs_to_collection: Some("Metadata **Series**".into()),
        group_position: Some(7),
        ..BookMetadata::default()
    };
    let merge = CoverMergeFields::from_metadata_with_config(
        &metadata,
        Some("[center] Default **blurb**".into()),
        &config,
    );

    assert_eq!(
        merge.title, "Metadata **Title**",
        "the merge keeps the raw default; formatting applies when fields are parsed"
    );
    assert_eq!(
        merge.author,
        "[right] override <span style=\"text-transform: lowercase\">small</span>"
    );
    assert_eq!(merge.blurb.as_deref(), Some("[center] Default **blurb**"));
    assert_eq!(
        merge.extras.get("Tagline").map(String::as_str),
        Some("**Custom** tagline")
    );
    assert_eq!(
        merge.extras.get("Motto").map(String::as_str),
        Some("**Literal** custom")
    );

    let title = merge.field_formatting("Title");
    assert!(title.uses_markdown());
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));

    let author = merge.field_formatting("Author");
    assert!(
        author.uses_markdown(),
        "a field-level transform activates effective rich text for the override"
    );
    assert_eq!(author.style.text_transform, Some(TextTransform::Uppercase));

    let series = merge.field_formatting("Series");
    assert!(series.uses_markdown());
    assert_eq!(series.style.text_transform, Some(TextTransform::Lowercase));

    let blurb = merge.field_formatting("Blurb");
    assert!(blurb.uses_markdown(), "Blurb defaults to markdown on");
    assert_eq!(blurb.style.text_transform, Some(TextTransform::Uppercase));

    assert!(merge.field_formatting("Tagline").uses_markdown());
    assert!(
        !merge.field_formatting("Motto").uses_markdown(),
        "custom fields stay literal unless markdown is enabled"
    );
    assert!(
        !merge.field_formatting("SideVolume").uses_markdown(),
        "unconfigured standard fields stay literal by default"
    );

    // A formatting-only Blurb disable also reaches the merge record.
    let disabled = parse_cover_fields("Blurb:\n  markdown: false\n").unwrap();
    let literal = CoverMergeFields::from_metadata_with_config(
        &metadata,
        Some("[center] **open literal".into()),
        &disabled,
    );
    assert!(!literal.field_formatting("Blurb").uses_markdown());
    let config_from_empty: CoverFieldConfig = CoverFieldConfig::new();
    assert!(
        config_from_empty
            .resolved_formatting("Blurb")
            .uses_markdown()
    );
    assert!(
        !config_from_empty
            .resolved_formatting("Title")
            .uses_markdown()
    );
}
