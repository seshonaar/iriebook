use super::*;

fn parsed(value: &str) -> RichText {
    parse(value).unwrap()
}

fn span_text<'a>(rich: &'a RichText, span: &RichTextSpan) -> &'a str {
    &rich.plain_text[span.start_byte..span.end_byte]
}

#[test]
fn plain_text_is_unchanged() {
    let rich = parsed("A plain blurb.");
    assert_eq!(rich.plain_text, "A plain blurb.");
    assert_eq!(
        rich.paragraphs,
        [RichTextParagraph {
            start_byte: 0,
            end_byte: 14,
            alignment: None,
        }]
    );
    assert!(rich.spans.is_empty());
    assert!(!rich.has_formatting());
}

#[test]
fn each_paragraph_can_choose_its_alignment() {
    let rich = parsed("[left] One\n[center] Two\n[right] Three\n[justify] Four");
    assert_eq!(rich.plain_text, "One\nTwo\nThree\nFour");
    assert_eq!(
        rich.paragraphs
            .iter()
            .map(|paragraph| paragraph.alignment)
            .collect::<Vec<_>>(),
        [
            Some(ParagraphAlignment::Left),
            Some(ParagraphAlignment::Center),
            Some(ParagraphAlignment::Right),
            Some(ParagraphAlignment::Justify),
        ]
    );
    assert_eq!(rich.paragraphs[0].start_byte, 0);
    assert_eq!(rich.paragraphs[1].start_byte, 4);
    assert_eq!(rich.paragraphs[2].start_byte, 8);
    assert_eq!(rich.paragraphs[3].start_byte, 14);
}

#[test]
fn alignment_markers_are_case_insensitive_and_allow_indentation() {
    let rich = parsed("  [RIGHT] Text");
    assert_eq!(rich.plain_text, "Text");
    assert_eq!(
        rich.paragraphs[0].alignment,
        Some(ParagraphAlignment::Right)
    );
}

#[test]
fn a_marker_without_a_following_space_is_literal_prose() {
    let rich = parsed("[right]Text");
    assert_eq!(rich.plain_text, "[right]Text");
    assert_eq!(rich.paragraphs[0].alignment, None);
}

#[test]
fn a_bracket_at_the_start_that_is_not_a_directive_stays_literal() {
    let rich = parsed("[label](https://example.test) Text");
    assert_eq!(rich.plain_text, "[label](https://example.test) Text");
    assert_eq!(rich.paragraphs[0].alignment, None);
}

#[test]
fn an_unknown_alignment_marker_is_an_error_with_the_paragraph_number() {
    let error = parse("First\n[rigth] Second").unwrap_err();
    assert_eq!(error.paragraph, 2);
    assert!(error.message.contains("unknown alignment marker"));
    assert!(error.to_string().starts_with("paragraph 2:"));
}

#[test]
fn an_escaped_marker_stays_literal() {
    let rich = parsed(r"\[right] still prose");
    assert_eq!(rich.plain_text, "[right] still prose");
    assert_eq!(rich.paragraphs[0].alignment, None);
}

#[test]
fn bold_and_italic_are_byte_ranges_in_the_plain_text() {
    let rich = parsed("[right] **Bold** and *italic*");
    assert_eq!(rich.plain_text, "Bold and italic");
    assert_eq!(
        rich.paragraphs[0].alignment,
        Some(ParagraphAlignment::Right)
    );
    assert_eq!(rich.spans.len(), 2);
    assert_eq!(span_text(&rich, &rich.spans[0]), "Bold");
    assert!(rich.spans[0].bold);
    assert!(!rich.spans[0].italic);
    assert_eq!(span_text(&rich, &rich.spans[1]), "italic");
    assert!(!rich.spans[1].bold);
    assert!(rich.spans[1].italic);
}

#[test]
fn triple_markers_make_bold_italics() {
    let rich = parsed("***both***");
    assert_eq!(rich.plain_text, "both");
    assert_eq!(
        rich.spans,
        [RichTextSpan {
            start_byte: 0,
            end_byte: 4,
            bold: true,
            italic: true,
            color: None,
            size_pt: None,
        }]
    );
}

#[test]
fn adjacent_emphasis_with_the_same_flags_is_merged() {
    let rich = parsed("**a****b**");
    assert_eq!(rich.plain_text, "ab");
    assert_eq!(
        rich.spans,
        [RichTextSpan {
            start_byte: 0,
            end_byte: 2,
            bold: true,
            italic: false,
            color: None,
            size_pt: None,
        }]
    );
}

#[test]
fn byte_offsets_cover_romanian_diacritics() {
    let rich = parsed("[justify] ă**î**ș");
    assert_eq!(rich.plain_text, "ăîș");
    assert_eq!(rich.spans.len(), 1);
    assert_eq!(rich.spans[0].start_byte, 2);
    assert_eq!(rich.spans[0].end_byte, 4);
    assert_eq!(span_text(&rich, &rich.spans[0]), "î");
}

#[test]
fn escaped_asterisks_stay_literal() {
    let rich = parsed(r"\*literal\*");
    assert_eq!(rich.plain_text, "*literal*");
    assert!(rich.spans.is_empty());
    assert!(!rich.has_formatting());
}

#[test]
fn unmatched_emphasis_is_an_error_with_the_paragraph_number() {
    let bold = parse("First\n**bold").unwrap_err();
    assert_eq!(bold.paragraph, 2);
    assert!(bold.message.contains("unmatched **bold**"));

    let italic = parse("First\n\n*italic").unwrap_err();
    assert_eq!(italic.paragraph, 3);
    assert!(italic.message.contains("unmatched *italic*"));
}

#[test]
fn blank_paragraphs_keep_their_offsets() {
    let rich = parsed("[justify] One\n\n[right] Two");
    assert_eq!(rich.plain_text, "One\n\nTwo");
    assert_eq!(rich.paragraphs.len(), 3);
    assert_eq!(rich.paragraphs[1].start_byte, 4);
    assert_eq!(rich.paragraphs[1].end_byte, 4);
    assert_eq!(rich.paragraphs[1].alignment, None);
    assert_eq!(rich.paragraphs[2].start_byte, 5);
    assert_eq!(
        rich.paragraphs[2].alignment,
        Some(ParagraphAlignment::Right)
    );
}

#[test]
fn crlf_line_endings_become_paragraph_breaks() {
    let rich = parsed("[right] One\r\nTwo\rThree");
    assert_eq!(rich.plain_text, "One\nTwo\nThree");
    assert_eq!(
        rich.paragraphs
            .iter()
            .map(|paragraph| paragraph.alignment)
            .collect::<Vec<_>>(),
        [Some(ParagraphAlignment::Right), None, None]
    );
}

#[test]
fn a_trailing_newline_keeps_an_empty_final_paragraph() {
    let rich = parsed("[left] One\n");
    assert_eq!(rich.plain_text, "One\n");
    assert_eq!(rich.paragraphs.len(), 2);
    assert_eq!(rich.paragraphs[1].start_byte, 4);
    assert_eq!(rich.paragraphs[1].end_byte, 4);
}

#[test]
fn empty_input_is_one_empty_paragraph() {
    let rich = parsed("");
    assert_eq!(rich.plain_text, "");
    assert_eq!(
        rich.paragraphs,
        [RichTextParagraph {
            start_byte: 0,
            end_byte: 0,
            alignment: None,
        }]
    );
    assert!(!rich.has_formatting());
}

#[test]
fn explicit_alignment_counts_as_formatting() {
    let rich = parsed("[left] Text");
    assert!(rich.has_formatting());
}

#[test]
fn span_sets_color_and_font_size_by_byte_range() {
    let rich =
        parsed("[justify] A <span style=\"color: #FBC83C; font-size: 18pt\">gold big</span> line");
    assert_eq!(rich.plain_text, "A gold big line");
    assert_eq!(
        rich.spans,
        [RichTextSpan {
            start_byte: 2,
            end_byte: 10,
            bold: false,
            italic: false,
            color: Some("#fbc83c".into()),
            size_pt: Some(18.0),
        }]
    );
    assert_eq!(span_text(&rich, &rich.spans[0]), "gold big");
}

#[test]
fn span_accepts_single_quotes_and_css_color_names() {
    let rich = parsed("a <span style='font-size:12.5pt;color:red'>hot</span> b");
    assert_eq!(rich.plain_text, "a hot b");
    assert_eq!(
        rich.spans,
        [RichTextSpan {
            start_byte: 2,
            end_byte: 5,
            bold: false,
            italic: false,
            color: Some("#ff0000".into()),
            size_pt: Some(12.5),
        }]
    );
}

#[test]
fn nested_spans_override_and_restore_style() {
    let rich = parsed(
        "x <span style=\"color: #ff0000; font-size: 20pt\">red \
         <span style=\"color:#0000ff; font-size:12pt\">blue</span> red</span> z",
    );
    assert_eq!(rich.plain_text, "x red blue red z");
    assert_eq!(
        rich.spans,
        [
            RichTextSpan {
                start_byte: 2,
                end_byte: 6,
                bold: false,
                italic: false,
                color: Some("#ff0000".into()),
                size_pt: Some(20.0),
            },
            RichTextSpan {
                start_byte: 6,
                end_byte: 10,
                bold: false,
                italic: false,
                color: Some("#0000ff".into()),
                size_pt: Some(12.0),
            },
            RichTextSpan {
                start_byte: 10,
                end_byte: 14,
                bold: false,
                italic: false,
                color: Some("#ff0000".into()),
                size_pt: Some(20.0),
            },
        ]
    );
}

#[test]
fn emphasis_combines_with_span_color_and_size() {
    let rich = parsed("**<span style=\"color:#fbc83c;font-size:14pt\">bold gold</span>**");
    assert_eq!(rich.plain_text, "bold gold");
    assert_eq!(
        rich.spans,
        [RichTextSpan {
            start_byte: 0,
            end_byte: 9,
            bold: true,
            italic: false,
            color: Some("#fbc83c".into()),
            size_pt: Some(14.0),
        }]
    );
}

#[test]
fn adjacent_identical_spans_merge() {
    let rich =
        parsed("<span style=\"color:#ff0000\">a</span><span style=\"color:#ff0000\">b</span>");
    assert_eq!(rich.plain_text, "ab");
    assert_eq!(
        rich.spans,
        [RichTextSpan {
            start_byte: 0,
            end_byte: 2,
            bold: false,
            italic: false,
            color: Some("#ff0000".into()),
            size_pt: None,
        }]
    );
}

#[test]
fn escaped_span_tag_stays_literal() {
    let rich = parsed(r#"a \<span style="color:red">literal\</span> b"#);
    assert_eq!(
        rich.plain_text,
        "a <span style=\"color:red\">literal</span> b"
    );
    assert!(rich.spans.is_empty());
    assert!(!rich.has_formatting());
}

#[test]
fn text_transform_uppercases_and_lowercases_the_staged_text() {
    let upper =
        parsed("[center] <span style=\"text-transform: uppercase\">cafe \\* au lait</span>");
    assert_eq!(upper.plain_text, "CAFE * AU LAIT");
    assert!(upper.spans.is_empty());
    assert!(upper.has_formatting());

    let lower = parsed("<span style='text-transform:LOWERCASE'>MiXeD Ăî</span>");
    assert_eq!(lower.plain_text, "mixed ăî");
}

#[test]
fn text_transform_capitalize_starts_each_word_at_its_first_letter() {
    let rich =
        parsed("<span style=\"text-transform: capitalize\">hello-world it's 1st 'quoted'</span>");
    assert_eq!(rich.plain_text, "Hello-World It's 1st 'Quoted'");
}

#[test]
fn nested_text_transform_overrides_and_restores() {
    let rich = parsed(
        "<span style=\"text-transform: lowercase\">ONE <span style=\"text-transform: uppercase\">two <span style=\"text-transform: none\">Three</span> four</span> five</span>",
    );
    assert_eq!(rich.plain_text, "one TWO Three FOUR five");
}

#[test]
fn text_transform_combines_with_color_size_and_emphasis() {
    let rich = parsed(
        "**<span style=\"color:#fbc83c;font-size:14pt;text-transform:uppercase\">gold bold</span>**",
    );
    assert_eq!(rich.plain_text, "GOLD BOLD");
    assert_eq!(
        rich.spans,
        [RichTextSpan {
            start_byte: 0,
            end_byte: 9,
            bold: true,
            italic: false,
            color: Some("#fbc83c".into()),
            size_pt: Some(14.0),
        }]
    );
}

#[test]
fn escaped_span_tag_is_literal_text_under_text_transform() {
    let rich = parsed("<span style=\"text-transform: uppercase\">\\<span literal</span>");
    assert_eq!(rich.plain_text, "<SPAN LITERAL");
}

#[test]
fn malformed_text_transform_spans_are_errors_with_paragraph_number() {
    let bad = parse("ok\n<span style=\"text-transform: full-width\">x</span>").unwrap_err();
    assert_eq!(bad.paragraph, 2);
    assert!(bad.message.contains("text-transform"), "{bad}");
    assert!(bad.message.contains("uppercase"), "{bad}");

    let repeated =
        parse("<span style=\"text-transform: uppercase; text-transform: lowercase\">x</span>")
            .unwrap_err();
    assert_eq!(repeated.paragraph, 1);
    assert!(repeated.message.contains("repeats"), "{repeated}");

    let empty = parse("<span style=\"color: ; text-transform: uppercase\">x</span>").unwrap_err();
    assert!(empty.message.contains("color"), "{empty}");
}

#[test]
fn malformed_spans_are_errors_with_paragraph_number() {
    let unknown = parse("ok\n<span style=\"font-weight: bold\">x</span>").unwrap_err();
    assert_eq!(unknown.paragraph, 2);
    assert!(unknown.message.contains("font-weight"), "{unknown}");

    let bad_color = parse("<span style=\"color: pinkish\">x</span>").unwrap_err();
    assert_eq!(bad_color.paragraph, 1);
    assert!(bad_color.message.contains("color"), "{bad_color}");

    let bad_size = parse("<span style=\"font-size: 14\">x</span>").unwrap_err();
    assert_eq!(bad_size.paragraph, 1);
    assert!(bad_size.message.contains("font-size"), "{bad_size}");
    assert!(bad_size.message.contains("pt"), "{bad_size}");

    let too_big = parse("<span style=\"font-size: 2000pt\">x</span>").unwrap_err();
    assert!(too_big.message.contains("font-size"), "{too_big}");

    let missing_style = parse("<span>x</span>").unwrap_err();
    assert!(missing_style.message.contains("style"), "{missing_style}");

    let extra_close = parse("a</span>b").unwrap_err();
    assert!(extra_close.message.contains("</span>"), "{extra_close}");

    let unclosed = parse("a<span style=\"color:#ff0000\">b").unwrap_err();
    assert!(unclosed.message.contains("unclosed"), "{unclosed}");
}

#[test]
fn field_base_transform_applies_across_the_field_without_transforming_markers() {
    let style = CoverFieldStyle {
        text_transform: Some(TextTransform::Uppercase),
    };
    let rich = parse_with_style("[center] mixed first\n**second** line", &style).unwrap();
    assert_eq!(rich.plain_text, "MIXED FIRST\nSECOND LINE");
    assert_eq!(
        rich.paragraphs[0].alignment,
        Some(ParagraphAlignment::Center)
    );
    assert_eq!(rich.spans.len(), 1);
    assert!(rich.spans[0].bold);
    assert_eq!(span_text(&rich, &rich.spans[0]), "SECOND");
}

#[test]
fn inline_text_transform_overrides_and_restores_the_field_base_style() {
    let style = CoverFieldStyle {
        text_transform: Some(TextTransform::Uppercase),
    };
    let rich = parse_with_style(
        "one <span style=\"text-transform: lowercase\">TWO</span> THREE <span style=\"text-transform: none\">four</span> five",
        &style,
    )
    .unwrap();
    assert_eq!(rich.plain_text, "ONE two THREE four FIVE");
    assert!(rich.spans.is_empty());
}

#[test]
fn field_base_transform_keeps_emphasis_and_color_byte_offsets() {
    let style = CoverFieldStyle {
        text_transform: Some(TextTransform::Uppercase),
    };
    let rich = parse_with_style(
        "**loud** <span style=\"color: #ff0000\">red</span> word",
        &style,
    )
    .unwrap();
    assert_eq!(rich.plain_text, "LOUD RED WORD");
    assert_eq!(rich.spans.len(), 2);
    assert!(rich.spans[0].bold);
    assert_eq!(span_text(&rich, &rich.spans[0]), "LOUD");
    assert_eq!(rich.spans[1].color.as_deref(), Some("#ff0000"));
    assert_eq!(span_text(&rich, &rich.spans[1]), "RED");
}

#[test]
fn field_base_capitalize_starts_each_word_and_handles_escaped_markers() {
    let style = CoverFieldStyle {
        text_transform: Some(TextTransform::Capitalize),
    };
    let rich = parse_with_style("hello-world it's 1st", &style).unwrap();
    assert_eq!(rich.plain_text, "Hello-World It's 1st");
    let escaped = parse_with_style(r"\[right] literal", &style).unwrap();
    assert_eq!(escaped.plain_text, "[Right] Literal");
    assert_eq!(escaped.paragraphs[0].alignment, None);
}
