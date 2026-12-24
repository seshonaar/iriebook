//! Pure parser for the cover's small rich-text dialect.
//!
//! The dialect is deliberately paragraph-oriented: every newline starts a new
//! paragraph, an optional marker chooses that paragraph's alignment, and
//! `**bold**` / `*italic*` choose emphasis inside it. Inline
//! `<span style="color: ...; font-size: ...; text-transform: ...">...</span>`
//! runs set colour, point size, and letter case using the inline-HTML form
//! that Markdown accepts. The parser
//! returns plain merge text plus byte ranges so a renderer can apply the
//! formatting after a DesignCraft data merge. It knows nothing about field
//! names; the enablement policy below decides which fields use the dialect.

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

#[derive(Debug, Clone, PartialEq)]
pub struct RichTextSpan {
    /// Byte offset into [`RichText::plain_text`].
    pub start_byte: usize,
    /// Byte offset just past the emphasized text.
    pub end_byte: usize,
    pub bold: bool,
    pub italic: bool,
    /// Normalized lowercase `#rrggbb`, when the span sets a colour.
    pub color: Option<String>,
    /// Font size in points, when the span sets one.
    pub size_pt: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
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
        parse_inline(content, number, &mut plain, &mut spans)?;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextTransform {
    None,
    Uppercase,
    Lowercase,
    Capitalize,
}

impl TextTransform {
    fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "uppercase" => Some(Self::Uppercase),
            "lowercase" => Some(Self::Lowercase),
            "capitalize" => Some(Self::Capitalize),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct SpanStyle {
    color: Option<String>,
    size_pt: Option<f64>,
    text_transform: Option<TextTransform>,
}

enum SpanTag {
    Open(SpanStyle),
    Close,
}

fn parse_inline(
    text: &str,
    number: usize,
    plain: &mut String,
    spans: &mut Vec<RichTextSpan>,
) -> Result<(), RichTextError> {
    let characters: Vec<char> = text.chars().collect();
    let mut index = 0;
    let mut bold = false;
    let mut italic = false;
    let mut active_color: Option<String> = None;
    let mut active_size: Option<f64> = None;
    let mut active_transform = TextTransform::None;
    let mut span_stack: Vec<(Option<String>, Option<f64>, TextTransform)> = Vec::new();
    let mut at_word_start = true;
    let mut run_start = plain.len();

    while index < characters.len() {
        match characters[index] {
            '\\' => {
                if let Some(next) = characters.get(index + 1).copied()
                    && matches!(next, '\\' | '*' | '[' | ']' | '<')
                {
                    push_styled_char(plain, next, active_transform, &mut at_word_start);
                    index += 2;
                    continue;
                }
                push_styled_char(plain, '\\', active_transform, &mut at_word_start);
                index += 1;
            }
            '<' => {
                if let Some((tag, next)) = parse_span_tag(&characters, index, number)? {
                    record_span(
                        spans,
                        run_start,
                        plain.len(),
                        bold,
                        italic,
                        active_color.as_deref(),
                        active_size,
                    );
                    match tag {
                        SpanTag::Open(style) => {
                            span_stack.push((active_color.clone(), active_size, active_transform));
                            if style.color.is_some() {
                                active_color = style.color;
                            }
                            if style.size_pt.is_some() {
                                active_size = style.size_pt;
                            }
                            if let Some(transform) = style.text_transform {
                                active_transform = transform;
                            }
                        }
                        SpanTag::Close => {
                            let (previous_color, previous_size, previous_transform) =
                                span_stack.pop().ok_or_else(|| {
                                    RichTextError::new(
                                        number,
                                        "closing </span> has no matching <span>",
                                    )
                                })?;
                            active_color = previous_color;
                            active_size = previous_size;
                            active_transform = previous_transform;
                        }
                    }
                    run_start = plain.len();
                    index = next;
                    continue;
                }
                push_styled_char(plain, '<', active_transform, &mut at_word_start);
                index += 1;
            }
            '*' if characters.get(index + 1) == Some(&'*') => {
                record_span(
                    spans,
                    run_start,
                    plain.len(),
                    bold,
                    italic,
                    active_color.as_deref(),
                    active_size,
                );
                bold = !bold;
                run_start = plain.len();
                index += 2;
            }
            '*' => {
                record_span(
                    spans,
                    run_start,
                    plain.len(),
                    bold,
                    italic,
                    active_color.as_deref(),
                    active_size,
                );
                italic = !italic;
                run_start = plain.len();
                index += 1;
            }
            character => {
                push_styled_char(plain, character, active_transform, &mut at_word_start);
                index += 1;
            }
        }
    }

    if !span_stack.is_empty() {
        return Err(RichTextError::new(
            number,
            "unclosed <span> tag; close it with </span>",
        ));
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
    record_span(
        spans,
        run_start,
        plain.len(),
        bold,
        italic,
        active_color.as_deref(),
        active_size,
    );
    Ok(())
}

fn starts_with_ignore_ascii_case(characters: &[char], start: usize, needle: &str) -> bool {
    let needle: Vec<char> = needle.chars().collect();
    characters
        .get(start..start + needle.len())
        .is_some_and(|slice| {
            slice
                .iter()
                .zip(&needle)
                .all(|(left, right)| left.eq_ignore_ascii_case(right))
        })
}

fn parse_span_tag(
    characters: &[char],
    index: usize,
    number: usize,
) -> Result<Option<(SpanTag, usize)>, RichTextError> {
    if characters.get(index) != Some(&'<') {
        return Ok(None);
    }
    let mut cursor = index + 1;
    let closing = if characters.get(cursor) == Some(&'/') {
        cursor += 1;
        true
    } else {
        false
    };
    if !starts_with_ignore_ascii_case(characters, cursor, "span") {
        return Ok(None);
    }
    cursor += 4;
    let next_is_tag = characters
        .get(cursor)
        .is_some_and(|character| *character == '>' || character.is_whitespace());
    if !next_is_tag {
        return Ok(None);
    }
    if closing {
        while matches!(characters.get(cursor), Some(character) if character.is_whitespace()) {
            cursor += 1;
        }
        if characters.get(cursor) != Some(&'>') {
            return Err(RichTextError::new(
                number,
                "</span> must not have attributes",
            ));
        }
        return Ok(Some((SpanTag::Close, cursor + 1)));
    }

    let mut style: Option<SpanStyle> = None;
    loop {
        while matches!(characters.get(cursor), Some(character) if character.is_whitespace()) {
            cursor += 1;
        }
        match characters.get(cursor) {
            Some('>') => {
                cursor += 1;
                break;
            }
            None => {
                return Err(RichTextError::new(number, "unclosed <span> tag"));
            }
            _ => {}
        }
        let name_start = cursor;
        while let Some(character) = characters.get(cursor) {
            if character.is_whitespace() || *character == '=' || *character == '>' {
                break;
            }
            cursor += 1;
        }
        let name: String = characters[name_start..cursor]
            .iter()
            .collect::<String>()
            .to_ascii_lowercase();
        if name.is_empty() {
            return Err(RichTextError::new(number, "malformed <span> attribute"));
        }
        while matches!(characters.get(cursor), Some(character) if character.is_whitespace()) {
            cursor += 1;
        }
        if characters.get(cursor) != Some(&'=') {
            return Err(RichTextError::new(
                number,
                format!("<span> attribute {name:?} needs a quoted value"),
            ));
        }
        cursor += 1;
        while matches!(characters.get(cursor), Some(character) if character.is_whitespace()) {
            cursor += 1;
        }
        let quote = match characters.get(cursor) {
            Some('"') => '"',
            Some('\'') => '\'',
            _ => {
                return Err(RichTextError::new(
                    number,
                    format!("<span> attribute {name:?} needs a quoted value"),
                ));
            }
        };
        cursor += 1;
        let value_start = cursor;
        while let Some(character) = characters.get(cursor) {
            if *character == quote {
                break;
            }
            cursor += 1;
        }
        if characters.get(cursor) != Some(&quote) {
            return Err(RichTextError::new(
                number,
                format!("<span> attribute {name:?} has an unclosed quote"),
            ));
        }
        let value: String = characters[value_start..cursor].iter().collect();
        cursor += 1;
        if name != "style" {
            return Err(RichTextError::new(
                number,
                format!("unsupported <span> attribute {name:?}; use style=\"...\""),
            ));
        }
        if style.is_some() {
            return Err(RichTextError::new(
                number,
                "duplicate <span> style attribute",
            ));
        }
        style = Some(parse_span_style(&value, number)?);
    }
    let style = style.ok_or_else(|| {
        RichTextError::new(
            number,
            "<span> needs a style attribute with color, font-size, or text-transform",
        )
    })?;
    Ok(Some((SpanTag::Open(style), cursor)))
}

fn parse_span_style(value: &str, number: usize) -> Result<SpanStyle, RichTextError> {
    let mut color = None;
    let mut size_pt = None;
    let mut text_transform = None;
    for declaration in value.split(';') {
        let declaration = declaration.trim();
        if declaration.is_empty() {
            continue;
        }
        let Some((property, raw_value)) = declaration.split_once(':') else {
            return Err(RichTextError::new(
                number,
                format!("malformed span style {declaration:?}; expected property: value"),
            ));
        };
        let property = property.trim().to_ascii_lowercase();
        let raw_value = raw_value.trim();
        if raw_value.is_empty() {
            return Err(RichTextError::new(
                number,
                format!("span style property {property:?} needs a value"),
            ));
        }
        match property.as_str() {
            "color" => {
                if color.is_some() {
                    return Err(RichTextError::new(
                        number,
                        "span style repeats the color property",
                    ));
                }
                color = Some(parse_color(raw_value, number)?);
            }
            "font-size" => {
                if size_pt.is_some() {
                    return Err(RichTextError::new(
                        number,
                        "span style repeats the font-size property",
                    ));
                }
                size_pt = Some(parse_font_size(raw_value, number)?);
            }
            "text-transform" => {
                if text_transform.is_some() {
                    return Err(RichTextError::new(
                        number,
                        "span style repeats the text-transform property",
                    ));
                }
                text_transform = Some(parse_text_transform(raw_value, number)?);
            }
            _ => {
                return Err(RichTextError::new(
                    number,
                    format!(
                        "unsupported span style property {property:?}; use color, font-size, or text-transform"
                    ),
                ));
            }
        }
    }
    if color.is_none() && size_pt.is_none() && text_transform.is_none() {
        return Err(RichTextError::new(
            number,
            "span style must set color, font-size, or text-transform",
        ));
    }
    Ok(SpanStyle {
        color,
        size_pt,
        text_transform,
    })
}

fn parse_text_transform(value: &str, number: usize) -> Result<TextTransform, RichTextError> {
    TextTransform::parse(value).ok_or_else(|| {
        RichTextError::new(
            number,
            format!(
                "unsupported text-transform {value:?}; use none, uppercase, lowercase, or capitalize"
            ),
        )
    })
}

fn push_styled_char(
    plain: &mut String,
    character: char,
    transform: TextTransform,
    at_word_start: &mut bool,
) {
    match transform {
        TextTransform::None => plain.push(character),
        TextTransform::Uppercase => plain.extend(character.to_uppercase()),
        TextTransform::Lowercase => plain.extend(character.to_lowercase()),
        TextTransform::Capitalize => {
            if *at_word_start && character.is_alphabetic() {
                plain.extend(character.to_uppercase());
            } else {
                plain.push(character);
            }
        }
    }
    if character.is_alphanumeric() {
        *at_word_start = false;
    } else if character != '\'' && character != '\u{2019}' {
        *at_word_start = true;
    }
}

fn parse_color(value: &str, number: usize) -> Result<String, RichTextError> {
    let lower = value.trim().to_ascii_lowercase();
    if let Some(hex) = lower.strip_prefix('#') {
        let chars: Vec<char> = hex.chars().collect();
        if chars.len() == 3 && chars.iter().all(char::is_ascii_hexdigit) {
            return Ok(format!("#{0}{0}{1}{1}{2}{2}", chars[0], chars[1], chars[2]));
        }
        if chars.len() == 6 && chars.iter().all(char::is_ascii_hexdigit) {
            return Ok(format!("#{hex}"));
        }
        return Err(RichTextError::new(
            number,
            format!("color {value:?} must be #rgb or #rrggbb"),
        ));
    }
    if let Some(hex) = named_css_color(&lower) {
        return Ok(hex.to_string());
    }
    Err(RichTextError::new(
        number,
        format!("unsupported color {value:?}; use #rgb, #rrggbb, or a common CSS color name"),
    ))
}

fn named_css_color(name: &str) -> Option<&'static str> {
    Some(match name {
        "black" => "#000000",
        "white" => "#ffffff",
        "red" => "#ff0000",
        "green" => "#008000",
        "blue" => "#0000ff",
        "yellow" => "#ffff00",
        "cyan" | "aqua" => "#00ffff",
        "magenta" | "fuchsia" => "#ff00ff",
        "gray" | "grey" => "#808080",
        "silver" => "#c0c0c0",
        "maroon" => "#800000",
        "olive" => "#808000",
        "lime" => "#00ff00",
        "teal" => "#008080",
        "navy" => "#000080",
        "purple" => "#800080",
        "orange" => "#ffa500",
        "pink" => "#ffc0cb",
        "brown" => "#a52a2a",
        "gold" => "#ffd700",
        "ivory" => "#fffff0",
        _ => return None,
    })
}

fn parse_font_size(value: &str, number: usize) -> Result<f64, RichTextError> {
    let lower = value.trim().to_ascii_lowercase();
    let Some(number_part) = lower.strip_suffix("pt") else {
        return Err(RichTextError::new(
            number,
            format!("font-size {value:?} must be a number followed by pt, for example 16pt"),
        ));
    };
    let size: f64 = number_part.trim().parse().map_err(|_| {
        RichTextError::new(
            number,
            format!("font-size {value:?} must be a number followed by pt, for example 16pt"),
        )
    })?;
    if !size.is_finite() || !(0.1..=1296.0).contains(&size) {
        return Err(RichTextError::new(
            number,
            format!("font-size {value:?} must be between 0.1pt and 1296pt"),
        ));
    }
    Ok(size)
}

fn record_span(
    spans: &mut Vec<RichTextSpan>,
    start_byte: usize,
    end_byte: usize,
    bold: bool,
    italic: bool,
    color: Option<&str>,
    size_pt: Option<f64>,
) {
    if start_byte < end_byte && (bold || italic || color.is_some() || size_pt.is_some()) {
        spans.push(RichTextSpan {
            start_byte,
            end_byte,
            bold,
            italic,
            color: color.map(str::to_owned),
            size_pt,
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
            && previous.color == span.color
            && previous.size_pt == span.size_pt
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
