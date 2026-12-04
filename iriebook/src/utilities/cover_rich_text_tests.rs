use super::*;

fn parsed(value: &str) -> RichText {
    parse(value).unwrap()
}

fn span_text<'a>(rich: &'a RichText, span: RichTextSpan) -> &'a str {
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
    assert_eq!(span_text(&rich, rich.spans[0]), "Bold");
    assert!(rich.spans[0].bold);
    assert!(!rich.spans[0].italic);
    assert_eq!(span_text(&rich, rich.spans[1]), "italic");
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
    assert_eq!(span_text(&rich, rich.spans[0]), "î");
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
