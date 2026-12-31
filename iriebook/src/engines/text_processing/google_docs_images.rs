//! Expand the text-only Google Docs image convention into canonical Markdown.
//!
//! Authors write a directive in the Doc, for example:
//!
//! ```text
//! [IMAGE: images/map.png | The old city]{width=60%}
//! ```
//!
//! Google Docs escapes Markdown punctuation on export, so the parser also accepts
//! `\[IMAGE: ...\]`, `\|`, and escaped attribute braces. The renderer never depends on
//! images embedded in the Google Doc itself.
//!
//! The expander is deliberately pure: it does not check filesystem existence or path
//! safety. The sync manager runs `ImageReferenceValidationEngine` on the expanded
//! Markdown before writing the manuscript.

use crate::engines::traits::GoogleDocsImageDirectiveEngine;
use crate::utilities::error::IrieBookError;
use regex::{Captures, Regex};
use std::sync::LazyLock;

/// Concrete Google Docs image-directive expander.
pub(crate) struct GoogleDocsImageDirectiveExpander;

static DIRECTIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        (?P<open>\\?\[)
        [ \t]*
        (?i:IMAGE)
        [ \t]*\\?:[ \t]*
        (?P<path>[^\]\r\n|]+?)
        [ \t]*
        (?:
            \\?\|[ \t]*
            (?P<description>[^\]\r\n]*?)
            [ \t]*
        )?
        (?P<close>\\?\])
        (?P<attributes>[ \t]*\\?\{[^\r\n}]*\\?\})?
        ",
    )
    .expect("the Google Docs image directive regex is valid")
});

impl GoogleDocsImageDirectiveEngine for GoogleDocsImageDirectiveExpander {
    fn expand(&self, markdown: &str) -> Result<String, IrieBookError> {
        let mut expanded = String::with_capacity(markdown.len());
        let mut fence: Option<&'static str> = None;

        for line in markdown.split_inclusive('\n') {
            let trimmed = line.trim_start();
            let fence_marker = if trimmed.starts_with("```") {
                Some("```")
            } else if trimmed.starts_with("~~~") {
                Some("~~~")
            } else {
                None
            };

            if let Some(active) = fence {
                expanded.push_str(line);
                if trimmed.starts_with(active) {
                    fence = None;
                }
                continue;
            }

            if let Some(marker) = fence_marker {
                fence = Some(marker);
                expanded.push_str(line);
                continue;
            }

            expanded.push_str(&expand_line(line)?);
        }

        Ok(expanded)
    }
}

/// Rewrite the image path inside Google Docs directives outside fenced code blocks.
///
/// Every other byte of the source line, including spacing, escapes, description, and
/// attribute block, is preserved. The callback returns the replacement path when the
/// directive path should change.
pub(crate) fn rewrite_directive_paths(
    content: &str,
    mut rewrite_path: impl FnMut(&str) -> Option<String>,
) -> String {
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
        rewritten.push_str(&rewrite_directive_line(line, &mut rewrite_path));
    }
    rewritten
}

fn rewrite_directive_line(
    line: &str,
    rewrite_path: &mut impl FnMut(&str) -> Option<String>,
) -> String {
    let code_ranges = inline_code_ranges(line);
    let mut result = String::with_capacity(line.len());
    let mut last = 0usize;
    for captures in DIRECTIVE.captures_iter(line) {
        let Some(path) = captures.name("path") else {
            continue;
        };
        if code_ranges
            .iter()
            .any(|range| range.start <= path.start() && path.end() <= range.end)
        {
            continue;
        }
        let Some(replacement) = rewrite_path(path.as_str()) else {
            continue;
        };
        result.push_str(&line[last..path.start()]);
        result.push_str(&replacement);
        last = path.end();
    }
    result.push_str(&line[last..]);
    result
}

fn inline_code_ranges(line: &str) -> Vec<std::ops::Range<usize>> {
    let bytes = line.as_bytes();
    let mut ranges = Vec::new();
    let mut cursor = 0usize;
    while cursor < bytes.len() {
        if bytes[cursor] != b'`' {
            cursor += 1;
            continue;
        }
        let start = cursor;
        let mut opening = 0usize;
        while cursor < bytes.len() && bytes[cursor] == b'`' {
            opening += 1;
            cursor += 1;
        }
        let mut search = cursor;
        let mut closing = None;
        while search < bytes.len() {
            if bytes[search] != b'`' {
                search += 1;
                continue;
            }
            let mut run = 0usize;
            while search < bytes.len() && bytes[search] == b'`' {
                run += 1;
                search += 1;
            }
            if run == opening {
                closing = Some(search);
                break;
            }
        }
        if let Some(end) = closing {
            ranges.push(start..end);
            cursor = end;
        }
    }
    ranges
}

fn expand_line(line: &str) -> Result<String, IrieBookError> {
    let mut result = String::with_capacity(line.len());
    let mut last = 0usize;

    for captures in DIRECTIVE.captures_iter(line) {
        let matched = captures.get(0).expect("the whole directive matched");
        result.push_str(&line[last..matched.start()]);
        result.push_str(&render_directive(&captures));
        last = matched.end();
    }
    result.push_str(&line[last..]);
    Ok(result)
}

fn render_directive(captures: &Captures<'_>) -> String {
    let path = captures
        .name("path")
        .map(|value| value.as_str().trim())
        .unwrap_or_default();
    let description = captures
        .name("description")
        .map(|value| unescape_google_docs_escapes(value.as_str().trim()))
        .unwrap_or_default();
    let attributes = captures
        .name("attributes")
        .map(|value| normalize_attributes(value.as_str()))
        .unwrap_or_default();

    format!(
        "![{}]({}){}",
        escape_alt(&description),
        markdown_destination(path),
        attributes
    )
}

fn markdown_destination(path: &str) -> String {
    if path
        .chars()
        .any(|ch| ch.is_ascii_whitespace() || matches!(ch, '(' | ')' | '<' | '>'))
    {
        format!("<{path}>")
    } else {
        path.to_string()
    }
}

fn escape_alt(description: &str) -> String {
    description
        .replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]")
}

fn normalize_attributes(raw: &str) -> String {
    let trimmed = raw.trim();
    let unescaped = unescape_google_docs_escapes(trimmed);
    if unescaped.starts_with('{') && unescaped.ends_with('}') {
        unescaped
    } else {
        String::new()
    }
}

fn unescape_google_docs_escapes(value: &str) -> String {
    value
        .replace("\\|", "|")
        .replace("\\{", "{")
        .replace("\\}", "}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expand(input: &str) -> String {
        GoogleDocsImageDirectiveExpander.expand(input).unwrap()
    }

    #[test]
    fn expands_a_basic_image_directive() {
        assert_eq!(expand("[IMAGE: images/map.png]\n"), "![](images/map.png)\n");
    }

    #[test]
    fn expands_a_description_into_alt_text() {
        assert_eq!(
            expand("[IMAGE: images/map.png | The old city]\n"),
            "![The old city](images/map.png)\n"
        );
    }

    #[test]
    fn expands_google_docs_escaped_brackets_and_pipe() {
        assert_eq!(
            expand("\\[IMAGE: images/map.png \\| The old city\\]\n"),
            "![The old city](images/map.png)\n"
        );
    }

    #[test]
    fn passes_an_attribute_block_through_as_markdown() {
        assert_eq!(
            expand("[IMAGE: images/map.png | The old city]{width=60%}\n"),
            "![The old city](images/map.png){width=60%}\n"
        );
    }

    #[test]
    fn unescapes_google_docs_attribute_braces() {
        assert_eq!(
            expand("\\[IMAGE: images/map.png\\]\\{width=60%\\}\n"),
            "![](images/map.png){width=60%}\n"
        );
    }

    #[test]
    fn expands_inline_and_multiple_directives() {
        assert_eq!(
            expand("Before [IMAGE: images/a.png] and [IMAGE: images/b.png | B] after\n"),
            "Before ![](images/a.png) and ![B](images/b.png) after\n"
        );
    }

    #[test]
    fn uses_an_angle_destination_for_a_path_with_spaces() {
        assert_eq!(
            expand("[IMAGE: images/the old city.png]\n"),
            "![](<images/the old city.png>)\n"
        );
    }

    #[test]
    fn preserves_description_text_without_google_docs_escaping_the_space() {
        assert_eq!(
            expand("[IMAGE: images/map.png | A map of the old city]\n"),
            "![A map of the old city](images/map.png)\n"
        );
    }

    #[test]
    fn ignores_directive_like_text_inside_a_fenced_code_block() {
        let input = "```markdown\n[IMAGE: images/map.png]\n```\n";
        assert_eq!(expand(input), input);
    }

    #[test]
    fn preserves_crlf_line_endings() {
        assert_eq!(
            expand("[IMAGE: images/map.png]\r\nNext\r\n"),
            "![](images/map.png)\r\nNext\r\n"
        );
    }

    #[test]
    fn leaves_non_directive_text_unchanged() {
        let input = "A normal paragraph with [brackets] and IMAGE: text.\n";
        assert_eq!(expand(input), input);
    }
}
