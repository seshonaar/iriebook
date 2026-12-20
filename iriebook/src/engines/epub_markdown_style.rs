//! Pandoc AST style application for EPUB import.
//!
//! This module is the Irie-facing half of EPUB style recovery: it consumes the pure style
//! facts from `epub_styles` and turns a Pandoc AST into editorial Markdown shape. It owns
//! emphasis application, poem-line splitting, front-matter header cleanup, image width
//! attributes, and the final image-attribute quote normalization.

use crate::engines::epub_styles::{EpubParagraphStyleKey, EpubStyleFacts, EpubTextStyle};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

static IMAGE_ATTRIBUTE_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{[^{}]*\}").expect("the image attribute block regex is valid"));

static DIMENSION_QUOTES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\b(width|height)\s*=\s*["']([^"']+)["']"#)
        .expect("the image dimension quote regex is valid")
});

/// Remove writer-added quotes around simple image dimensions.
///
/// Pandoc's Markdown writer emits `{width="29.297%"}`. The publication quote fixer treats
/// straight quotes as prose dialogue and would curl them, so imported Markdown keeps the
/// Irie convention `{width=29.297%}` instead.
pub fn normalize_image_attribute_quotes(markdown: &str) -> String {
    IMAGE_ATTRIBUTE_BLOCK
        .replace_all(markdown, |block: &regex::Captures<'_>| {
            DIMENSION_QUOTES
                .replace_all(&block[0], "$1=$2")
                .into_owned()
        })
        .into_owned()
}

/// Apply all source style facts to a block list in the order Irie needs.
pub(crate) fn apply_import_styles(
    blocks: Vec<Value>,
    styles: &EpubStyleFacts,
    document_path: &str,
) -> Vec<Value> {
    let blocks = blocks
        .into_iter()
        .map(|block| apply_inline_styles(block, styles))
        .collect();
    let blocks = split_italic_poem_paragraphs(blocks);
    let mut occurrences = std::collections::BTreeMap::new();
    let mut blocks = blocks
        .into_iter()
        .map(|block| apply_paragraph_styles(block, styles, document_path, &mut occurrences))
        .collect::<Vec<_>>();
    clear_header_attributes(&mut blocks);
    apply_image_styles(&mut blocks, styles);
    blocks
}

fn apply_inline_styles(mut block: Value, styles: &EpubStyleFacts) -> Value {
    match block.get("t").and_then(Value::as_str) {
        Some("Para" | "Plain") => {
            if let Some(inlines) = block.get_mut("c").and_then(Value::as_array_mut) {
                rewrite_inlines(inlines, styles);
            }
        }
        Some("Header") => {
            if let Some(inlines) = nested_array_mut(&mut block, &[2]) {
                rewrite_inlines(inlines, styles);
            }
        }
        Some("Div" | "BlockQuote") => {
            let path: &[usize] = if block.get("t").and_then(Value::as_str) == Some("Div") {
                &[1]
            } else {
                &[]
            };
            if let Some(children) = nested_array_mut(&mut block, path) {
                rewrite_blocks(children, styles);
            }
        }
        Some("BulletList") => {
            if let Some(items) = block.get_mut("c").and_then(Value::as_array_mut) {
                for item in items {
                    if let Some(children) = item.as_array_mut() {
                        rewrite_blocks(children, styles);
                    }
                }
            }
        }
        Some("OrderedList") => {
            if let Some(items) = nested_array_mut(&mut block, &[1]) {
                for item in items {
                    if let Some(children) = item.as_array_mut() {
                        rewrite_blocks(children, styles);
                    }
                }
            }
        }
        Some("Figure") => {
            if let Some(children) = nested_array_mut(&mut block, &[2]) {
                rewrite_blocks(children, styles);
            }
        }
        Some("LineBlock") => {
            if let Some(lines) = block.get_mut("c").and_then(Value::as_array_mut) {
                for line in lines {
                    if let Some(inlines) = line.as_array_mut() {
                        rewrite_inlines(inlines, styles);
                    }
                }
            }
        }
        Some("DefinitionList") => {
            if let Some(items) = block.get_mut("c").and_then(Value::as_array_mut) {
                for item in items {
                    if let Some(parts) = item.as_array_mut() {
                        if let Some(term) = parts.first_mut().and_then(Value::as_array_mut) {
                            rewrite_inlines(term, styles);
                        }
                        if let Some(definitions) = parts.get_mut(1).and_then(Value::as_array_mut) {
                            for definition in definitions {
                                if let Some(children) = definition.as_array_mut() {
                                    rewrite_blocks(children, styles);
                                }
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }
    block
}

fn rewrite_blocks(blocks: &mut Vec<Value>, styles: &EpubStyleFacts) {
    let old = std::mem::take(blocks);
    *blocks = old
        .into_iter()
        .map(|block| apply_inline_styles(block, styles))
        .collect();
}

fn rewrite_inlines(inlines: &mut [Value], styles: &EpubStyleFacts) {
    for slot in inlines.iter_mut() {
        let value = std::mem::take(slot);
        *slot = rewrite_inline(value, styles);
    }
}

fn rewrite_inline(mut value: Value, styles: &EpubStyleFacts) -> Value {
    match value.get("t").and_then(Value::as_str) {
        Some("Span") => {
            let mut id = String::new();
            let mut italic = false;
            let mut bold = false;
            if let Some(attribute) = value
                .get("c")
                .and_then(|c| c.get(0))
                .and_then(Value::as_array)
            {
                id = attribute
                    .first()
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if let Some(classes) = attribute.get(1).and_then(Value::as_array) {
                    for class in classes.iter().filter_map(Value::as_str) {
                        italic |= styles.italic_classes.contains(class);
                        bold |= styles.bold_classes.contains(class);
                    }
                }
            }
            let mut content = value
                .get_mut("c")
                .and_then(|c| c.get_mut(1))
                .map(std::mem::take)
                .and_then(|value| value.as_array().cloned())
                .unwrap_or_default();
            rewrite_inlines(&mut content, styles);
            if !italic && !bold {
                // Preserve an anchor id while dropping CSS classes. A plain, attribute-free
                // span writes as plain text, so only carry an id when there is one.
                let attribute = if id.is_empty() {
                    json!(["", [], []])
                } else {
                    json!([id, [], []])
                };
                return json!({"t": "Span", "c": [attribute, content]});
            }
            let mut styled = content;
            if bold {
                styled = vec![json!({"t": "Strong", "c": styled})];
            }
            if italic {
                styled = vec![json!({"t": "Emph", "c": styled})];
            }
            let styled = styled
                .into_iter()
                .next()
                .unwrap_or_else(|| json!({"t": "Str", "c": ""}));
            if id.is_empty() {
                styled
            } else {
                json!({"t": "Span", "c": [[id, [], []], [styled]]})
            }
        }
        Some("Emph" | "Strong" | "SmallCaps" | "Strikeout" | "Superscript" | "Subscript") => {
            if let Some(content) = value.get_mut("c").and_then(Value::as_array_mut) {
                rewrite_inlines(content, styles);
            }
            value
        }
        Some("Link") => {
            if let Some(attribute) = value
                .get_mut("c")
                .and_then(|c| c.get_mut(0))
                .and_then(Value::as_array_mut)
            {
                let id = attribute
                    .first()
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                *attribute = vec![json!(id), json!([]), json!([])];
            }
            if let Some(content) = nested_array_mut(&mut value, &[1]) {
                rewrite_inlines(content, styles);
            }
            value
        }
        Some("Image") => {
            if let Some(alt) = nested_array_mut(&mut value, &[1]) {
                rewrite_inlines(alt, styles);
            }
            value
        }
        Some("Note") => {
            if let Some(children) = value.get_mut("c").and_then(Value::as_array_mut) {
                rewrite_blocks(children, styles);
            }
            value
        }
        _ => value,
    }
}

fn split_italic_poem_paragraphs(blocks: Vec<Value>) -> Vec<Value> {
    let mut result = Vec::new();
    for mut block in blocks {
        if matches!(
            block.get("t").and_then(Value::as_str),
            Some("Para" | "Plain")
        ) && let Some(inlines) = block.get_mut("c").and_then(Value::as_array_mut)
        {
            let lines = split_at_line_breaks(inlines);
            if lines.len() > 1
                && lines
                    .iter()
                    .all(|line| !line.is_empty() && line_is_italic(line, false))
            {
                for line in lines {
                    result.push(json!({"t": "Para", "c": line}));
                }
                continue;
            }
        }

        recurse_block_children(&mut block, &mut |children| {
            let old = std::mem::take(children);
            *children = split_italic_poem_paragraphs(old);
        });
        result.push(block);
    }
    result
}

fn split_at_line_breaks(inlines: &[Value]) -> Vec<Vec<Value>> {
    let mut lines = vec![Vec::new()];
    for inline in inlines {
        if inline.get("t").and_then(Value::as_str) == Some("LineBreak") {
            lines.push(Vec::new());
        } else {
            lines
                .last_mut()
                .expect("the line list always has one line")
                .push(inline.clone());
        }
    }
    lines
}

fn apply_paragraph_styles(
    mut block: Value,
    styles: &EpubStyleFacts,
    document_path: &str,
    occurrences: &mut std::collections::BTreeMap<String, usize>,
) -> Value {
    if matches!(
        block.get("t").and_then(Value::as_str),
        Some("Para" | "Plain")
    ) && let Some(inlines) = block.get_mut("c").and_then(Value::as_array_mut)
    {
        let text = normalize_text(&plain_text(inlines));
        if !text.is_empty() {
            let occurrence = occurrences.entry(text.clone()).or_default();
            let key = EpubParagraphStyleKey {
                document_path: document_path.to_string(),
                text,
                occurrence: *occurrence,
            };
            *occurrence += 1;
            if let Some(style) = styles.paragraph_styles.get(&key) {
                apply_text_style(inlines, *style);
            }
        }
    }

    recurse_block_children(&mut block, &mut |children| {
        let old = std::mem::take(children);
        *children = old
            .into_iter()
            .map(|child| apply_paragraph_styles(child, styles, document_path, occurrences))
            .collect();
    });
    block
}

fn apply_text_style(inlines: &mut Vec<Value>, style: EpubTextStyle) {
    if style.bold && !line_is_bold(inlines, false) {
        let content = std::mem::take(inlines);
        *inlines = vec![json!({"t": "Strong", "c": content})];
    }
    if style.italic && !line_is_italic(inlines, false) {
        let content = std::mem::take(inlines);
        *inlines = vec![json!({"t": "Emph", "c": content})];
    }
}

fn plain_text(inlines: &[Value]) -> String {
    let mut text = String::new();
    for inline in inlines {
        text.push_str(&inline_plain_text(inline));
    }
    text
}

fn inline_plain_text(value: &Value) -> String {
    match value.get("t").and_then(Value::as_str) {
        Some("Str" | "Code" | "Math") => value
            .get("c")
            .and_then(|content| {
                content
                    .as_str()
                    .or_else(|| content.get(1).and_then(Value::as_str))
            })
            .unwrap_or_default()
            .to_string(),
        Some("Space" | "SoftBreak" | "LineBreak") => " ".into(),
        Some("Emph" | "Strong" | "SmallCaps" | "Strikeout" | "Superscript" | "Subscript") => value
            .get("c")
            .and_then(Value::as_array)
            .map(|content| plain_text(content))
            .unwrap_or_default(),
        Some("Span") => value
            .get("c")
            .and_then(|c| c.get(1))
            .and_then(Value::as_array)
            .map(|content| plain_text(content))
            .unwrap_or_default(),
        Some("Link") => value
            .get("c")
            .and_then(|c| c.get(1))
            .and_then(Value::as_array)
            .map(|content| plain_text(content))
            .unwrap_or_default(),
        Some("Image") => value
            .get("c")
            .and_then(|c| c.get(1))
            .and_then(Value::as_array)
            .map(|content| plain_text(content))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn normalize_text(text: &str) -> String {
    text.replace(['\u{a0}', '\n', '\r', '\t'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn line_is_italic(inlines: &[Value], in_emph: bool) -> bool {
    inlines
        .iter()
        .all(|inline| inline_style_matches(inline, in_emph, "Emph"))
}

fn line_is_bold(inlines: &[Value], in_strong: bool) -> bool {
    inlines
        .iter()
        .all(|inline| inline_style_matches(inline, in_strong, "Strong"))
}

fn inline_style_matches(value: &Value, active: bool, style: &str) -> bool {
    match value.get("t").and_then(Value::as_str) {
        Some("Str" | "Code" | "Math") => active,
        Some("Space" | "SoftBreak" | "LineBreak") => true,
        Some(kind) if kind == style => {
            value
                .get("c")
                .and_then(Value::as_array)
                .is_none_or(|content| {
                    content
                        .iter()
                        .all(|child| inline_style_matches(child, true, style))
                })
        }
        Some("Emph" | "Strong" | "SmallCaps" | "Strikeout" | "Superscript" | "Subscript") => value
            .get("c")
            .and_then(Value::as_array)
            .is_none_or(|content| {
                content
                    .iter()
                    .all(|child| inline_style_matches(child, active, style))
            }),
        Some("Span") => value
            .get("c")
            .and_then(|c| c.get(1))
            .and_then(Value::as_array)
            .is_none_or(|content| {
                content
                    .iter()
                    .all(|child| inline_style_matches(child, active, style))
            }),
        Some("Link") => value
            .get("c")
            .and_then(|c| c.get(1))
            .and_then(Value::as_array)
            .is_none_or(|content| {
                content
                    .iter()
                    .all(|child| inline_style_matches(child, active, style))
            }),
        Some("Image" | "Note") => false,
        _ => true,
    }
}

fn clear_header_attributes(blocks: &mut [Value]) {
    for block in blocks {
        if block.get("t").and_then(Value::as_str) == Some("Header")
            && let Some(attribute) = block.get_mut("c").and_then(|c| c.get_mut(1))
        {
            let id = attribute
                .get(0)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            *attribute = json!([id, [], []]);
        }
        recurse_block_children(block, &mut |children| clear_header_attributes(children));
    }
}

fn apply_image_styles(blocks: &mut [Value], styles: &EpubStyleFacts) {
    for block in blocks {
        walk_images_mut(block, &mut |image| {
            let width = image
                .get("c")
                .and_then(|c| c.get(0))
                .and_then(|attr| attr.get(1))
                .and_then(Value::as_array)
                .and_then(|classes| {
                    classes
                        .iter()
                        .filter_map(Value::as_str)
                        .find_map(|class| styles.image_widths.get(class))
                })
                .cloned();
            if let Some(attribute) = image.get_mut("c").and_then(|c| c.get_mut(0)) {
                attribute[1] = json!([]);
                attribute[2] = match width.as_deref() {
                    Some("100%") | None => json!([]),
                    Some(width) => json!([["width", width]]),
                };
            }
        });
    }
}

fn nested_array_mut<'a>(value: &'a mut Value, path: &[usize]) -> Option<&'a mut Vec<Value>> {
    let mut current = value.get_mut("c")?;
    for index in path {
        current = current.get_mut(*index)?;
    }
    current.as_array_mut()
}

fn recurse_block_children(block: &mut Value, visit: &mut impl FnMut(&mut Vec<Value>)) {
    match block.get("t").and_then(Value::as_str) {
        Some("Div" | "BlockQuote") => {
            let path: &[usize] = if block.get("t").and_then(Value::as_str) == Some("Div") {
                &[1]
            } else {
                &[]
            };
            if let Some(children) = nested_array_mut(block, path) {
                visit(children);
            }
        }
        Some("BulletList") => {
            if let Some(items) = block.get_mut("c").and_then(Value::as_array_mut) {
                for item in items {
                    if let Some(children) = item.as_array_mut() {
                        visit(children);
                    }
                }
            }
        }
        Some("OrderedList") => {
            if let Some(items) = nested_array_mut(block, &[1]) {
                for item in items {
                    if let Some(children) = item.as_array_mut() {
                        visit(children);
                    }
                }
            }
        }
        Some("Figure") => {
            if let Some(children) = nested_array_mut(block, &[2]) {
                visit(children);
            }
        }
        _ => {}
    }
}

fn walk_images_mut(value: &mut Value, visit: &mut impl FnMut(&mut Value)) {
    if value.get("t").and_then(Value::as_str) == Some("Image") {
        visit(value);
    }
    if let Some(children) = value.get_mut("c") {
        match children {
            Value::Array(values) => {
                for child in values {
                    walk_images_mut(child, visit);
                }
            }
            Value::Object(_) => walk_images_mut(children, visit),
            _ => {}
        }
    }
}
