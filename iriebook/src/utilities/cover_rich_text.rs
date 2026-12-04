//! Pure parser for the cover's small rich-text dialect.
//!
//! The dialect is deliberately paragraph-oriented: every newline starts a new
//! paragraph, an optional marker chooses that paragraph's alignment, and
//! `**bold**` / `*italic*` choose emphasis inside it. The parser returns plain
//! merge text plus byte ranges so a renderer can apply the formatting after a
//! DesignCraft data merge. It knows nothing about field names; the enablement
//! policy below decides which fields use the dialect.

use std::fmt;

/// Merge fields that currently accept cover rich-text markup.
///
/// This is intentionally a policy list, not a parser branch. Adding another
/// field later only needs an entry here once the design targets are understood.
pub const RICH_TEXT_FIELDS: &[&str] = &["Blurb"];

pub fn is_rich_text_field(field: &str) -> bool {
    RICH_TEXT_FIELDS.contains(&field)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParagraphAlignment {
    Left,
    Center,
    Right,
    Justify,
}

impl ParagraphAlignment {
    fn parse(token: &str) -> Option<Self> {
        match token.to_ascii_lowercase().as_str() {
            "left" => Some(Self::Left),
            "center" => Some(Self::Center),
            "right" => Some(Self::Right),
            "justify" => Some(Self::Justify),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RichTextParagraph {
    /// Byte offset of the first text character in [`RichText::plain_text`].
    pub start_byte: usize,
    /// Byte offset just past the paragraph text, before the next newline.
    pub end_byte: usize,
    /// `None` leaves the design's paragraph style in charge.
    pub alignment: Option<ParagraphAlignment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RichTextSpan {
    /// Byte offset into [`RichText::plain_text`].
    pub start_byte: usize,
    /// Byte offset just past the emphasized text.
    pub end_byte: usize,
    pub bold: bool,
    pub italic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RichText {
    pub plain_text: String,
    pub paragraphs: Vec<RichTextParagraph>,
    pub spans: Vec<RichTextSpan>,
}

impl RichText {
    pub fn has_formatting(&self) -> bool {
        self.paragraphs
            .iter()
            .any(|paragraph| paragraph.alignment.is_some())
            || !self.spans.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RichTextError {
    /// One-based paragraph number in the source value.
    pub paragraph: usize,
    pub message: String,
}

impl RichTextError {
    fn new(paragraph: usize, message: impl Into<String>) -> Self {
        Self {
            paragraph,
            message: message.into(),
        }
    }
}

impl fmt::Display for RichTextError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "paragraph {}: {}", self.paragraph, self.message)
    }
}

impl std::error::Error for RichTextError {}

/// Parse a cover field value into plain merge text and formatting ranges.
pub fn parse(value: &str) -> Result<RichText, RichTextError> {
    let normalized = value.replace("\r\n", "\n").replace('\r', "\n");
    let mut plain = String::with_capacity(normalized.len());
    let mut paragraphs = Vec::new();
    let mut spans = Vec::new();

    for (index, raw_paragraph) in normalized.split('\n').enumerate() {
        let number = index + 1;
        if index > 0 {
            plain.push('\n');
        }
        let (alignment, content) = parse_alignment(raw_paragraph, number)?;
        let start_byte = plain.len();
        parse_emphasis(content, number, &mut plain, &mut spans)?;
        paragraphs.push(RichTextParagraph {
            start_byte,
            end_byte: plain.len(),
            alignment,
        });
    }

    Ok(RichText {
        plain_text: plain,
        paragraphs,
        spans: merge_adjacent_spans(spans),
    })
}

/// A paragraph marker is only recognized at the start of the paragraph, after
/// optional indentation, and only when it is followed by whitespace or the end
/// of the paragraph.
fn parse_alignment(
    paragraph: &str,
    number: usize,
) -> Result<(Option<ParagraphAlignment>, &str), RichTextError> {
    let trimmed = paragraph.trim_start_matches([' ', '\t']);
    if !trimmed.starts_with('[') || trimmed.starts_with("\\[") {
        return Ok((None, paragraph));
    }
    let Some(close) = trimmed.find(']') else {
        return Ok((None, paragraph));
    };
    let token = &trimmed[1..close];
    let after = &trimmed[close + 1..];
    if !(after.is_empty() || after.starts_with([' ', '\t'])) {
        // `[text](url)` and similar prose are not alignment directives.
        return Ok((None, paragraph));
    }
    let Some(alignment) = ParagraphAlignment::parse(token) else {
        return Err(RichTextError::new(
            number,
            format!(
                "unknown alignment marker [{token}]; use [left], [center], [right], or [justify]"
            ),
        ));
    };
    Ok((Some(alignment), after.trim_start_matches([' ', '\t'])))
}

fn parse_emphasis(
    text: &str,
    number: usize,
    plain: &mut String,
    spans: &mut Vec<RichTextSpan>,
) -> Result<(), RichTextError> {
    let characters: Vec<char> = text.chars().collect();
    let mut index = 0;
    let mut bold = false;
    let mut italic = false;
    let mut run_start = plain.len();

    while index < characters.len() {
        match characters[index] {
            '\\' => {
                if let Some(next) = characters.get(index + 1).copied()
                    && matches!(next, '\\' | '*' | '[' | ']')
                {
                    plain.push(next);
                    index += 2;
                    continue;
                }
                plain.push('\\');
                index += 1;
            }
            '*' if characters.get(index + 1) == Some(&'*') => {
                record_span(spans, run_start, plain.len(), bold, italic);
                bold = !bold;
                run_start = plain.len();
                index += 2;
            }
            '*' => {
                record_span(spans, run_start, plain.len(), bold, italic);
                italic = !italic;
                run_start = plain.len();
                index += 1;
            }
            character => {
                plain.push(character);
                index += 1;
            }
        }
    }

    if bold || italic {
        let marker = match (bold, italic) {
            (true, true) => "**bold** and *italic*",
            (true, false) => "**bold**",
            (false, true) => "*italic*",
            (false, false) => unreachable!(),
        };
        return Err(RichTextError::new(
            number,
            format!("unmatched {marker} marker; escape a literal asterisk as \\*"),
        ));
    }
    record_span(spans, run_start, plain.len(), bold, italic);
    Ok(())
}

fn record_span(
    spans: &mut Vec<RichTextSpan>,
    start_byte: usize,
    end_byte: usize,
    bold: bool,
    italic: bool,
) {
    if start_byte < end_byte && (bold || italic) {
        spans.push(RichTextSpan {
            start_byte,
            end_byte,
            bold,
            italic,
        });
    }
}

fn merge_adjacent_spans(spans: Vec<RichTextSpan>) -> Vec<RichTextSpan> {
    let mut merged: Vec<RichTextSpan> = Vec::with_capacity(spans.len());
    for span in spans {
        if let Some(previous) = merged.last_mut()
            && previous.end_byte == span.start_byte
            && previous.bold == span.bold
            && previous.italic == span.italic
        {
            previous.end_byte = span.end_byte;
            continue;
        }
        merged.push(span);
    }
    merged
}

#[cfg(test)]
#[path = "cover_rich_text_tests.rs"]
mod tests;
