//! Independent acceptance for blurb rich-text colour and size inline spans.
//!
//! Exercises the public cover rich-text parser contract and translation
//! metadata compatibility without touching production code.

use iriebook::utilities::{
    cover_rich_text::{ParagraphAlignment, parse},
    translation_metadata::{
        MetadataBundle, MetadataField, MetadataFieldKey, parse_translation, render,
    },
};
use std::collections::BTreeMap;

fn span_slices(
    rich: &iriebook::utilities::cover_rich_text::RichText,
) -> Vec<(&str, bool, bool, Option<&str>, Option<f64>)> {
    rich.spans
        .iter()
        .map(|span| {
            (
                &rich.plain_text[span.start_byte..span.end_byte],
                span.bold,
                span.italic,
                span.color.as_deref(),
                span.size_pt,
            )
        })
        .collect()
}

#[test]
fn inline_spans_parse_colors_sizes_nesting_emphasis_and_escapes() {
    let rich = parse(
        "[justify] Început <span style=\"color: #FBC83C; font-size: 18pt\">auriu **gros** text</span> și \
         <span style='COLOR: Red; Font-Size: 12.5pt'>roșu <span style=\"color: navy\">marin</span> sfârșit</span> final",
    )
    .unwrap();

    assert_eq!(
        rich.plain_text,
        "Început auriu gros text și roșu marin sfârșit final"
    );
    assert_eq!(rich.paragraphs.len(), 1);
    assert_eq!(
        rich.paragraphs[0].alignment,
        Some(ParagraphAlignment::Justify)
    );
    assert_eq!(rich.paragraphs[0].start_byte, 0);
    assert_eq!(rich.paragraphs[0].end_byte, rich.plain_text.len());

    // Byte offsets index the UTF-8 plain text, including Romanian diacritics.
    let expected: BTreeMap<&str, (bool, bool, Option<&str>, Option<f64>)> = BTreeMap::from([
        ("auriu ", (false, false, Some("#fbc83c"), Some(18.0))),
        ("gros", (true, false, Some("#fbc83c"), Some(18.0))),
        (" text", (false, false, Some("#fbc83c"), Some(18.0))),
        ("roșu ", (false, false, Some("#ff0000"), Some(12.5))),
        ("marin", (false, false, Some("#000080"), Some(12.5))),
        (" sfârșit", (false, false, Some("#ff0000"), Some(12.5))),
    ]);
    let slices = span_slices(&rich);
    assert_eq!(slices.len(), expected.len(), "{slices:?}");
    for (text, bold, italic, color, size) in slices {
        assert_eq!(
            (bold, italic, color, size),
            *expected
                .get(text)
                .unwrap_or_else(|| panic!("unexpected span {text:?}")),
            "style for {text:?}"
        );
    }
    assert!(
        !rich.plain_text.contains('<') && !rich.plain_text.contains('>'),
        "markup must be stripped from plain text"
    );

    // Boundary sizes and case-insensitive common CSS names are accepted.
    let bounds = parse(
        "<span style=\"font-size: 0.1pt; color: Gold\">tiny gold</span>\
         <span style=\"color: aqua; font-size: 1296pt\">huge aqua</span>",
    )
    .unwrap();
    assert_eq!(bounds.plain_text, "tiny goldhuge aqua");
    assert_eq!(
        span_slices(&bounds),
        vec![
            ("tiny gold", false, false, Some("#ffd700"), Some(0.1)),
            ("huge aqua", false, false, Some("#00ffff"), Some(1296.0)),
        ]
    );

    // Emphasis and spans combine in either order, including bold-italic.
    let combined = parse(
        "**<span style=\"color:#112233;font-size:14pt\">bold span</span>** \
         <span style=\"color: #445566\">***both***</span>",
    )
    .unwrap();
    assert_eq!(combined.plain_text, "bold span both");
    assert_eq!(
        span_slices(&combined),
        vec![
            ("bold span", true, false, Some("#112233"), Some(14.0)),
            ("both", true, true, Some("#445566"), None),
        ]
    );

    // Normalized identical adjacent spans merge.
    let merged =
        parse("<span style=\"color:#f00\">a</span><span style=\"color: #FF0000\">b</span>")
            .unwrap();
    assert_eq!(merged.plain_text, "ab");
    assert_eq!(
        span_slices(&merged),
        vec![("ab", false, false, Some("#ff0000"), None)]
    );

    // Escaped tags stay literal and create no formatting.
    let escaped = parse(r#"a \<span style="color:red">literal\</span> b"#).unwrap();
    assert_eq!(
        escaped.plain_text,
        "a <span style=\"color:red\">literal</span> b"
    );
    assert!(escaped.spans.is_empty());
    assert!(!escaped.has_formatting());
}

#[test]
fn malformed_or_unsupported_span_markup_fails_with_its_paragraph_number() {
    let cases: &[(&str, usize, &str)] = &[
        (
            "ok\nsecond\n<span style=\"font-weight: bold\">x</span>",
            3,
            "font-weight",
        ),
        ("ok\n<span style=\"color: #12345\">x</span>", 2, "color"),
        ("ok\n<span style=\"font-size: 14\">x</span>", 2, "pt"),
        ("<span style=\"font-size: 0.09pt\">x</span>", 1, "font-size"),
        (
            "<span style=\"font-size: 1296.1pt\">x</span>",
            1,
            "font-size",
        ),
        (
            "<span style=\"color: red; color: blue\">x</span>",
            1,
            "repeats",
        ),
        (
            "<span style=\"color: red; font-size: 12pt; font-size: 14pt\">x</span>",
            1,
            "repeats",
        ),
        ("<span>x</span>", 1, "style"),
        ("<span style=\"\">x</span>", 1, "style"),
        ("<span style=\"color:\">x</span>", 1, "needs a value"),
        ("<span style=\"color: red>x</span>", 1, "unclosed quote"),
        ("<span style=\"color: red\"", 1, "unclosed"),
        ("a</span>b", 1, "</span>"),
        ("a</span style=\"color:red\">b", 1, "</span>"),
        ("<span style=\"color: red\">a", 1, "unclosed"),
        (
            "<span style=\"color: red\" style=\"font-size: 10pt\">x</span>",
            1,
            "duplicate",
        ),
        (
            "<span style=\"color: red\" class=\"x\">x</span>",
            1,
            "unsupported",
        ),
        ("<span style=\"color: #ggg\">x</span>", 1, "color"),
        ("<span style=\"color: notacolor\">x</span>", 1, "color"),
        ("ok\n<span style=\"margin: 4pt\">x</span>", 2, "unsupported"),
    ];
    for (input, paragraph, needle) in cases {
        let error = parse(input).unwrap_err();
        assert_eq!(
            error.paragraph, *paragraph,
            "paragraph number for {input:?}: {error}"
        );
        assert!(
            error.message.contains(needle),
            "error for {input:?} should mention {needle:?}: {error}"
        );
        assert!(
            error
                .to_string()
                .starts_with(&format!("paragraph {paragraph}: ")),
            "display for {input:?} must name the paragraph: {error}"
        );
    }
}

fn metadata_bundle() -> MetadataBundle {
    MetadataBundle::new(vec![
        MetadataField {
            key: MetadataFieldKey::Title,
            value: "Titlu sursă".into(),
        },
        MetadataField {
            key: MetadataFieldKey::Author,
            value: "Autor sursă".into(),
        },
        MetadataField {
            key: MetadataFieldKey::Blurb,
            value: "[justify] Un **călăreț** pornește.\n[right] Sfârșitul listei.".into(),
        },
    ])
    .unwrap()
}

#[test]
fn translation_metadata_accepts_moved_valid_spans_and_refuses_malformed_ones() {
    let source = metadata_bundle();
    let source_rendered = render(&source);

    let translated = source_rendered.replace(
        "[justify] Un **călăreț** pornește.\n[right] Sfârșitul listei.",
        "[justify] Începe <span style=\"color: #FBC83C; font-size: 18pt\">**un călăreț** \
         galben</span> acum.\n[right] <span style='color: navy'>Sfârșit</span> nou.",
    );
    let parsed = parse_translation(&translated, &source).unwrap();
    let blurb = parsed.blurb().unwrap();
    assert!(blurb.contains("<span style=\"color: #FBC83C; font-size: 18pt\">"));
    let rich = parse(blurb).unwrap();
    assert_eq!(
        rich.plain_text,
        "Începe un călăreț galben acum.\nSfârșit nou."
    );
    assert_eq!(
        span_slices(&rich),
        vec![
            ("un călăreț", true, false, Some("#fbc83c"), Some(18.0)),
            (" galben", false, false, Some("#fbc83c"), Some(18.0)),
            ("Sfârșit", false, false, Some("#000080"), None),
        ]
    );

    // Bracket markers still belong to the source order and are not hidden by
    // otherwise valid spans.
    let changed_markers = source_rendered.replace(
        "[justify] Un **călăreț** pornește.",
        "[center] Un <span style=\"color: #fbc83c\">**călăreț**</span> pornește.",
    );
    let error = parse_translation(&changed_markers, &source)
        .unwrap_err()
        .to_string();
    assert!(error.contains("square-bracket"), "{error}");

    // Malformed color/size spans fail translation acceptance with the field and
    // paragraph number.
    let bad_color = source_rendered.replace(
        "[justify] Un **călăreț** pornește.",
        "[justify] Un <span style=\"color: not-a-color\">**călăreț**</span> pornește.",
    );
    let error = parse_translation(&bad_color, &source)
        .unwrap_err()
        .to_string();
    assert!(error.contains("Back-cover blurb"), "{error}");
    assert!(error.contains("paragraph 1"), "{error}");

    let bad_size = source_rendered.replace(
        "[right] Sfârșitul listei.",
        "[right] <span style=\"font-size: 0pt\">Sfârșitul</span> listei.",
    );
    let error = parse_translation(&bad_size, &source)
        .unwrap_err()
        .to_string();
    assert!(error.contains("Back-cover blurb"), "{error}");
    assert!(error.contains("paragraph 2"), "{error}");
}
