//! Independent acceptance for blurb rich-text text-transform inline spans.
//!
//! Exercises the public parser contract: case resolution in merged plain text,
//! nested inheritance/override/restore, combining with colour/size/emphasis,
//! UTF-8 byte offsets after Unicode case expansion, malformed paragraph
//! diagnostics, and translation metadata compatibility.

use iriebook::utilities::{
    cover_rich_text::{RichText, parse},
    translation_metadata::{
        MetadataBundle, MetadataField, MetadataFieldKey, parse_translation, render,
    },
};

fn span_slices(rich: &RichText) -> Vec<(&str, bool, bool, Option<&str>, Option<f64>)> {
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
fn text_transform_values_case_escape_and_capitalize_rules() {
    let rich = parse(
        "<span style=\"text-transform: uppercase\">cafe \\* au lait</span> \
         <span style='TEXT-TRANSFORM: LowerCase'>MiXeD Ăî</span> \
         <span style=\"text-transform: capitalize\">hello-world it's 1st 'quoted'</span>",
    )
    .unwrap();
    assert_eq!(
        rich.plain_text,
        "CAFE * AU LAIT mixed ăî Hello-World It's 1st 'Quoted'"
    );
    assert!(
        rich.spans.is_empty(),
        "transform-only spans must not emit styling spans: {:?}",
        rich.spans
    );
    assert!(
        !rich.has_formatting(),
        "transform-only spans need no formatting commands"
    );

    // Capitalize uppercases the first letter of each word and preserves the
    // remaining authored characters; `none` leaves text exactly as written.
    let preserved = parse(
        "<span style=\"text-transform: capitalize\">hELLO wORLD</span> \
         <span style=\"text-transform: none\">KeepCase</span>",
    )
    .unwrap();
    assert_eq!(preserved.plain_text, "HELLO WORLD KeepCase");
    assert!(preserved.spans.is_empty());

    // A paragraph alignment still reports formatting even when case is the only
    // inline style.
    let aligned = parse("[center] <span style=\"text-transform: uppercase\">quiet</span>").unwrap();
    assert_eq!(aligned.plain_text, "QUIET");
    assert!(aligned.has_formatting());
}

#[test]
fn nested_text_transform_inherits_overrides_restores_and_combines_with_styles() {
    let nested = parse(
        "<span style=\"text-transform: lowercase\">One \
         <span style=\"text-transform: uppercase\">Two \
         <span style=\"text-transform: none\">Three</span> Four</span> Five</span>",
    )
    .unwrap();
    assert_eq!(nested.plain_text, "one TWO Three FOUR five");
    assert!(nested.spans.is_empty());

    // Unicode case expansion (`ß` -> `SS`) resolves before span byte offsets are
    // recorded, so colour, size, bold, and italic still cover the right text.
    let combined = parse(
        "**<span style=\"color:#fbc83c; font-size:14pt; text-transform:uppercase\">straße</span>** \
         *<span style=\"text-transform:lowercase\">ITALIC LOUD</span>* \
         <span style=\"color:#0000ff\">blue</span>",
    )
    .unwrap();
    assert_eq!(combined.plain_text, "STRASSE italic loud blue");
    assert_eq!(
        span_slices(&combined),
        vec![
            ("STRASSE", true, false, Some("#fbc83c"), Some(14.0)),
            ("italic loud", false, true, None, None),
            ("blue", false, false, Some("#0000ff"), None),
        ]
    );
    assert_eq!(
        combined.spans[0].end_byte, 7,
        "expanded uppercase length determines the styled byte range"
    );
    assert_eq!(
        combined.spans[2].start_byte, 20,
        "later span offsets track the case-transformed plain text"
    );
}

#[test]
fn malformed_or_repeated_text_transform_fails_with_paragraph_number() {
    let cases: &[(&str, usize, &[&str])] = &[
        (
            "ok\n<span style=\"text-transform: full-width\">x</span>",
            2,
            &["text-transform", "uppercase"],
        ),
        (
            "ok\nsecond\n<span style=\"text-transform: uppercase; text-transform: lowercase\">x</span>",
            3,
            &["text-transform", "repeats"],
        ),
        (
            "<span style=\"text-transform:\">x</span>",
            1,
            &["text-transform", "needs a value"],
        ),
        (
            "<span text-transform>x</span>",
            1,
            &["text-transform", "quoted value"],
        ),
        (
            "<span style=\"text-transform: 'uppercase'\">x</span>",
            1,
            &["text-transform", "unsupported"],
        ),
        (
            "ok\n<span style=\"color: red; text-transform: sideways\">x</span>",
            2,
            &["text-transform", "unsupported"],
        ),
        (
            "<span style=\"text-transform: uppercase; margin: 1pt\">x</span>",
            1,
            &["margin", "unsupported"],
        ),
    ];
    for (input, paragraph, needles) in cases {
        let error = parse(input).unwrap_err();
        assert_eq!(
            error.paragraph, *paragraph,
            "paragraph number for {input:?}: {error}"
        );
        for needle in *needles {
            assert!(
                error.message.contains(needle),
                "error for {input:?} should mention {needle:?}: {error}"
            );
        }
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
            key: MetadataFieldKey::Blurb,
            value: "[justify] Un **călăreț** pornește.\n[right] Sfârșitul listei.".into(),
        },
    ])
    .unwrap()
}

#[test]
fn translation_metadata_accepts_moved_transform_spans_and_refuses_malformed() {
    let source = metadata_bundle();
    let source_rendered = render(&source);
    let translated = source_rendered.replace(
        "[justify] Un **călăreț** pornește.\n[right] Sfârșitul listei.",
        "[justify] <span style=\"text-transform: uppercase; color: #fbc83c\">**un călăreț**</span> \
         pleacă.\n[right] <span style=\"text-transform: lowercase\">LOUD \
         <span style=\"text-transform: none\">KeepCase</span> END</span>",
    );
    let parsed = parse_translation(&translated, &source).unwrap();
    let blurb = parsed.blurb().unwrap();
    let rich = parse(blurb).unwrap();
    assert_eq!(rich.plain_text, "UN CĂLĂREȚ pleacă.\nloud KeepCase end");
    assert_eq!(
        span_slices(&rich),
        vec![("UN CĂLĂREȚ", true, false, Some("#fbc83c"), None)]
    );

    let changed_marker = source_rendered.replace(
        "[justify] Un **călăreț** pornește.",
        "[center] Un <span style=\"text-transform: uppercase\">**călăreț**</span> pornește.",
    );
    let error = parse_translation(&changed_marker, &source)
        .unwrap_err()
        .to_string();
    assert!(error.contains("square-bracket"), "{error}");

    let bad_transform = source_rendered.replace(
        "[right] Sfârșitul listei.",
        "[right] <span style=\"text-transform: shout\">Sfârșitul</span> listei.",
    );
    let error = parse_translation(&bad_transform, &source)
        .unwrap_err()
        .to_string();
    assert!(error.contains("Back-cover blurb"), "{error}");
    assert!(error.contains("paragraph 2"), "{error}");
    assert!(error.contains("text-transform"), "{error}");

    let repeated = source_rendered.replace(
        "[justify] Un **călăreț** pornește.",
        "[justify] Un <span style=\"text-transform: uppercase; text-transform: none\">\
         **călăreț**</span> pornește.",
    );
    let error = parse_translation(&repeated, &source)
        .unwrap_err()
        .to_string();
    assert!(error.contains("Back-cover blurb"), "{error}");
    assert!(error.contains("paragraph 1"), "{error}");
    assert!(error.contains("repeats"), "{error}");
}
