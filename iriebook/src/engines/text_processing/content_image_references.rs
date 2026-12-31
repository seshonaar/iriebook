//! Index authored content-image references and format Google Docs directives.
//!
//! The index is pure and does not touch the filesystem: it expands the Google Docs
//! directive convention and reads canonical Markdown image targets so the content-image
//! catalog can report which files a book's manuscript and satellites actually use.

use crate::engines::text_processing::google_docs_images::{
    GoogleDocsImageDirectiveExpander, rewrite_directive_paths,
};
use crate::engines::text_processing::image_references::{
    normalized_local_target, referenced_local_targets,
};
use crate::engines::traits::{ContentImageReferenceEngine, GoogleDocsImageDirectiveEngine};
use crate::utilities::content_image_layout::{
    CONTENT_IMAGE_FULL_PAGE_CLASS, CONTENT_IMAGE_FULL_PAGE_FIT_CLASS,
    CONTENT_IMAGE_PAGE_BREAK_CLASS, CONTENT_IMAGE_PRINTABLE_AREA_CLASS, ContentImageAnchor,
    ContentImageLayoutSettings, ContentImagePageContainer, ContentImagePageFill,
};
use crate::utilities::error::IrieBookError;
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag};
use regex::Regex;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::LazyLock;

/// Concrete reference index over authored text.
pub(crate) struct ContentImageReferenceIndex;

impl ContentImageReferenceEngine for ContentImageReferenceIndex {
    fn referenced_targets(&self, content: &str) -> Result<Vec<String>, IrieBookError> {
        let expanded = GoogleDocsImageDirectiveExpander.expand(content)?;
        Ok(referenced_local_targets(&expanded))
    }
}

/// Base Google Docs syntax for a content image path relative to the book folder.
pub(crate) fn format_image_directive(relative_path: &str) -> String {
    format_configured_image_directive(relative_path, &ContentImageLayoutSettings::default())
}

fn layout_attributes(layout: &ContentImageLayoutSettings) -> Vec<String> {
    let mut attributes = Vec::new();
    if let Some(width) = layout
        .width
        .as_deref()
        .map(str::trim)
        .filter(|width| !width.is_empty())
    {
        attributes.push(format!("width={width}"));
    }
    if let Some(height) = layout
        .height
        .as_deref()
        .map(str::trim)
        .filter(|height| !height.is_empty())
    {
        attributes.push(format!("height={height}"));
    }
    if layout.page_break {
        if layout.page_container == ContentImagePageContainer::PrintableArea
            && let Some(anchor) = layout
                .anchor
                .filter(|anchor| *anchor != ContentImageAnchor::Center)
        {
            attributes.push(format!("anchor={}", anchor.as_str()));
        }
        attributes.push(format!(".{CONTENT_IMAGE_PAGE_BREAK_CLASS}"));
        if layout.page_container == ContentImagePageContainer::FullPage {
            attributes.push(format!(".{CONTENT_IMAGE_FULL_PAGE_CLASS}"));
            if layout.page_fill == Some(ContentImagePageFill::Fit) {
                attributes.push(format!(".{CONTENT_IMAGE_FULL_PAGE_FIT_CLASS}"));
            }
        } else {
            attributes.push(format!(".{CONTENT_IMAGE_PRINTABLE_AREA_CLASS}"));
        }
    }
    attributes
}

/// Google Docs syntax configured with the image's stored description and layout attributes.
pub(crate) fn format_configured_image_directive(
    relative_path: &str,
    layout: &ContentImageLayoutSettings,
) -> String {
    let mut directive = match layout
        .description
        .as_deref()
        .map(str::trim)
        .filter(|description| !description.is_empty())
    {
        Some(description) => format!("[IMAGE: {relative_path} | {description}]"),
        None => format!("[IMAGE: {relative_path}]"),
    };

    let attributes = layout_attributes(layout);
    if !attributes.is_empty() {
        directive.push('{');
        directive.push_str(&attributes.join(" "));
        directive.push('}');
    }
    directive
}

/// Canonical Markdown image syntax used when publication injects a manifest-placed
/// image without a manuscript directive.
pub(crate) fn format_content_image_markdown(
    relative_path: &str,
    layout: &ContentImageLayoutSettings,
) -> String {
    let description = layout
        .description
        .as_deref()
        .map(str::trim)
        .filter(|description| !description.is_empty())
        .unwrap_or_default()
        .replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]");
    let destination = if relative_path.chars().any(|character| {
        character.is_ascii_whitespace() || matches!(character, '(' | ')' | '<' | '>')
    }) {
        format!("<{relative_path}>")
    } else {
        relative_path.to_string()
    };
    let attributes = layout_attributes(layout);
    if attributes.is_empty() {
        format!("![{description}]({destination})")
    } else {
        format!(
            "![{description}]({destination}){{{}}}",
            attributes.join(" ")
        )
    }
}

static REFERENCE_DEFINITION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?P<indent>[ \t]{0,3})\[(?P<label>(?:\\.|[^\]\\\r\n])+)\]:[ \t]*(?:<(?P<angle>[^>\r\n]*)>|(?P<plain>\S+))",
    )
    .expect("the Markdown reference-definition regex is valid")
});

/// Rewrite local content-image references when their stored relative path changes.
///
/// Google Docs directives, inline Markdown images, and Markdown reference definitions are
/// updated while preserving the rest of the text byte-for-byte. Fenced and inline code are
/// left untouched, as are remote images and images outside the replacement map.
pub(crate) fn rewrite_references(content: &str, replacements: &BTreeMap<String, String>) -> String {
    if replacements.is_empty() {
        return content.to_string();
    }
    let after_directives = rewrite_directive_paths(content, |raw_path| {
        let trimmed = raw_path.trim();
        let leading_len = raw_path.len() - raw_path.trim_start().len();
        let trailing_start = raw_path.trim_end().len();
        let normalized = normalized_local_target(trimmed)?;
        let new_path = replacements.get(&normalized)?;
        let rewritten = rewrite_path_extension(trimmed, &normalized, new_path)?;
        Some(format!(
            "{}{}{}",
            &raw_path[..leading_len],
            rewritten,
            &raw_path[trailing_start..]
        ))
    });
    let after_inline_images = rewrite_inline_markdown_images(&after_directives, replacements);
    rewrite_reference_definitions(&after_inline_images, replacements)
}

fn rewrite_path_extension(raw: &str, old_path: &str, new_path: &str) -> Option<String> {
    if old_path == new_path {
        return None;
    }
    let (old_prefix, old_extension) = old_path.rsplit_once('.')?;
    let (new_prefix, new_extension) = new_path.rsplit_once('.')?;
    if old_prefix != new_prefix {
        return None;
    }
    let split = raw.len().checked_sub(old_extension.len() + 1)?;
    if !raw.is_char_boundary(split) || raw.as_bytes().get(split) != Some(&b'.') {
        return None;
    }
    if !raw[split + 1..].eq_ignore_ascii_case(old_extension) {
        return None;
    }
    let mut rewritten =
        String::with_capacity(raw.len() - old_extension.len() + new_extension.len());
    rewritten.push_str(&raw[..split + 1]);
    rewritten.push_str(new_extension);
    Some(rewritten)
}

fn rewrite_inline_markdown_images(
    content: &str,
    replacements: &BTreeMap<String, String>,
) -> String {
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for (event, range) in Parser::new_ext(content, Options::empty()).into_offset_iter() {
        let Event::Start(Tag::Image {
            link_type: LinkType::Inline,
            dest_url,
            ..
        }) = event
        else {
            continue;
        };
        let Some(normalized) = normalized_local_target(dest_url.as_ref()) else {
            continue;
        };
        let Some(new_path) = replacements.get(&normalized) else {
            continue;
        };
        let span = &content[range.clone()];
        let Some(destination) = inline_destination_range(span) else {
            continue;
        };
        let raw_destination = &span[destination.clone()];
        let Some(rewritten) = rewrite_path_extension(raw_destination, &normalized, new_path) else {
            continue;
        };
        edits.push((
            (range.start + destination.start)..(range.start + destination.end),
            rewritten,
        ));
    }
    apply_edits(content, edits)
}

fn inline_destination_range(span: &str) -> Option<Range<usize>> {
    let bytes = span.as_bytes();
    if !bytes.starts_with(b"![") {
        return None;
    }
    let mut cursor = 2usize;
    let mut bracket_depth = 0usize;
    let mut closed_alt = false;
    while cursor < bytes.len() {
        match bytes[cursor] {
            b'\\' => cursor += 2,
            b'[' => {
                bracket_depth += 1;
                cursor += 1;
            }
            b']' if bracket_depth == 0 => {
                cursor += 1;
                closed_alt = true;
                break;
            }
            b']' => {
                bracket_depth -= 1;
                cursor += 1;
            }
            _ => cursor += 1,
        }
    }
    if !closed_alt || bytes.get(cursor) != Some(&b'(') {
        return None;
    }
    cursor += 1;
    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    if cursor >= bytes.len() {
        return None;
    }
    if bytes[cursor] == b'<' {
        let start = cursor + 1;
        let mut end = start;
        while end < bytes.len() {
            match bytes[end] {
                b'\\' => end += 2,
                b'>' => return (end > start).then_some(start..end),
                _ => end += 1,
            }
        }
        return None;
    }
    let start = cursor;
    let mut paren_depth = 0usize;
    while cursor < bytes.len() {
        match bytes[cursor] {
            b'\\' => cursor += 2,
            b'(' => {
                paren_depth += 1;
                cursor += 1;
            }
            b')' if paren_depth == 0 => {
                return (cursor > start).then_some(start..cursor);
            }
            b')' => {
                paren_depth -= 1;
                cursor += 1;
            }
            b if b.is_ascii_whitespace() && paren_depth == 0 => {
                return (cursor > start).then_some(start..cursor);
            }
            _ => cursor += 1,
        }
    }
    None
}

fn rewrite_reference_definitions(content: &str, replacements: &BTreeMap<String, String>) -> String {
    let mut rewritten = String::with_capacity(content.len());
    let mut fence: Option<&'static str> = None;
    for line in content.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let fence_marker = if trimmed.starts_with("```") {
            Some("```")
        } else if trimmed.starts_with("~~~") {
            Some("~~~")
        } else {
            None
        };
        if let Some(active) = fence {
            rewritten.push_str(line);
            if trimmed.starts_with(active) {
                fence = None;
            }
            continue;
        }
        if let Some(marker) = fence_marker {
            fence = Some(marker);
            rewritten.push_str(line);
            continue;
        }
        let Some(captures) = REFERENCE_DEFINITION.captures(line) else {
            rewritten.push_str(line);
            continue;
        };
        let destination = captures
            .name("angle")
            .or_else(|| captures.name("plain"))
            .expect("the definition regex captures one destination");
        let Some(normalized) = normalized_local_target(destination.as_str()) else {
            rewritten.push_str(line);
            continue;
        };
        let Some(new_path) = replacements.get(&normalized) else {
            rewritten.push_str(line);
            continue;
        };
        let Some(new_destination) =
            rewrite_path_extension(destination.as_str(), &normalized, new_path)
        else {
            rewritten.push_str(line);
            continue;
        };
        rewritten.push_str(&line[..destination.start()]);
        rewritten.push_str(&new_destination);
        rewritten.push_str(&line[destination.end()..]);
    }
    rewritten
}

fn apply_edits(content: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    if edits.is_empty() {
        return content.to_string();
    }
    edits.sort_by_key(|(range, _)| range.start);
    let mut rewritten = content.to_string();
    for (range, replacement) in edits.into_iter().rev() {
        rewritten.replace_range(range, &replacement);
    }
    rewritten
}

#[cfg(test)]
#[path = "content_image_references_tests.rs"]
mod tests;
