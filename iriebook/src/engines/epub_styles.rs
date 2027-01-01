//! Pure CSS-to-Irie style semantics for EPUB import.
//!
//! Pandoc's EPUB reader preserves classes on inline `Span`s but not on `Para` blocks.
//! Many EPUBs style italics and poetry entirely through CSS classes, so the import pipeline
//! needs a source-side style pass. This module reads raw stylesheet/document facts and
//! derives a small, policy-focused map:
//!
//! - which classes mean italic or bold;
//! - which normalized paragraph text is italic or bold;
//! - which image classes carry a width.
//!
//! It does not invoke tools, touch the filesystem, or transform Pandoc JSON.

use crate::resource_access::epub_package::EpubPackage;
use quick_xml::Reader;
use quick_xml::events::{BytesRef, BytesText, Event};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct EpubTextStyle {
    pub italic: bool,
    pub bold: bool,
}

/// Identity for a source paragraph style.
///
/// Text alone is not enough: repeated dialogue and short lines occur in real books. The
/// document path plus the per-document occurrence index keeps the mapping collision-safe.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct EpubParagraphStyleKey {
    pub document_path: String,
    pub text: String,
    pub occurrence: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct EpubStyleFacts {
    pub italic_classes: BTreeSet<String>,
    pub bold_classes: BTreeSet<String>,
    pub paragraph_styles: BTreeMap<EpubParagraphStyleKey, EpubTextStyle>,
    /// Image class -> CSS width value (for example `29.297%`).
    pub image_widths: BTreeMap<String, String>,
}

pub(crate) struct EpubStyleSemantics;

impl EpubStyleSemantics {
    pub fn analyze(package: &EpubPackage) -> EpubStyleFacts {
        let mut facts = EpubStyleFacts::default();
        for stylesheet in &package.stylesheets {
            apply_stylesheet(&mut facts, &stylesheet.css);
        }
        for document in &package.content_documents {
            collect_paragraph_styles(
                &mut facts.paragraph_styles,
                &document.path,
                &document.xhtml,
                &facts.italic_classes,
                &facts.bold_classes,
            );
        }
        facts
    }
}

static RULE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)([^{}]+)\{([^{}]*)\}").expect("the EPUB CSS rule regex is valid")
});

static CLASS_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z_][A-Za-z0-9_-]*$").expect("the EPUB CSS class regex is valid")
});

static WIDTH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|;)\s*width\s*:\s*([^;]+)").expect("the EPUB CSS width regex is valid")
});

fn apply_stylesheet(facts: &mut EpubStyleFacts, css: &str) {
    let css = strip_css_comments(css);
    for rule in RULE.captures_iter(&css) {
        let selectors = rule.get(1).map(|value| value.as_str()).unwrap_or_default();
        let body = rule.get(2).map(|value| value.as_str()).unwrap_or_default();
        let italic =
            body.contains("font-style") && (body.contains("italic") || body.contains("oblique"));
        let bold = body.contains("font-weight")
            && (body.contains("bold") || has_numeric_bold_weight(body));
        let width = WIDTH
            .captures(body)
            .and_then(|captures| captures.get(1))
            .map(|value| {
                value
                    .as_str()
                    .trim()
                    .trim_end_matches('!')
                    .trim()
                    .to_string()
            })
            .filter(|value| !value.is_empty());

        for selector in selectors.split(',') {
            let Some(class) = selector.trim().strip_prefix('.') else {
                continue;
            };
            if !CLASS_NAME.is_match(class) {
                continue;
            }
            if italic {
                facts.italic_classes.insert(class.to_string());
            }
            if bold {
                facts.bold_classes.insert(class.to_string());
            }
            if let Some(width) = &width {
                facts.image_widths.insert(class.to_string(), width.clone());
            }
        }
    }
}

fn strip_css_comments(css: &str) -> String {
    let mut result = String::with_capacity(css.len());
    let mut chars = css.char_indices().peekable();
    while let Some((_, ch)) = chars.next() {
        if ch == '/' && chars.peek().is_some_and(|(_, next)| *next == '*') {
            chars.next();
            while let Some((_, inner)) = chars.next() {
                if inner == '*' && chars.peek().is_some_and(|(_, next)| *next == '/') {
                    chars.next();
                    break;
                }
            }
        } else {
            result.push(ch);
        }
    }
    result
}

fn has_numeric_bold_weight(body: &str) -> bool {
    let Some(value) = body.split("font-weight").nth(1) else {
        return false;
    };
    let Some(value) = value.split(':').nth(1) else {
        return false;
    };
    let weight = value
        .split([';', '}'])
        .next()
        .unwrap_or_default()
        .trim()
        .parse::<u16>()
        .ok();
    weight.is_some_and(|weight| weight >= 600)
}

fn collect_paragraph_styles(
    paragraphs: &mut BTreeMap<EpubParagraphStyleKey, EpubTextStyle>,
    document_path: &str,
    xhtml: &str,
    italic_classes: &BTreeSet<String>,
    bold_classes: &BTreeSet<String>,
) {
    let mut reader = Reader::from_str(xhtml);
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();
    let mut stack: Vec<(String, EpubTextStyle)> = Vec::new();
    let mut paragraph: Option<(EpubTextStyle, String)> = None;
    let mut occurrences: BTreeMap<String, usize> = BTreeMap::new();

    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(event)) => {
                let name = local_name(event.local_name().as_ref());
                let style = style_for_element(&event, &stack, italic_classes, bold_classes);
                if name == "p" && paragraph.is_none() {
                    paragraph = Some((style, String::new()));
                }
                if matches!(name.as_str(), "p" | "div") {
                    stack.push((name, style));
                }
            }
            Ok(Event::Empty(event)) => {
                if local_name(event.local_name().as_ref()) == "br"
                    && let Some((_, text)) = paragraph.as_mut()
                {
                    text.push('\n');
                }
            }
            Ok(Event::Text(event)) => {
                if let Some((_, text)) = paragraph.as_mut() {
                    text.push_str(&decode_text(&event));
                }
            }
            Ok(Event::GeneralRef(event)) => {
                if let (Some((_, text)), Some(value)) = (paragraph.as_mut(), ref_value(&event)) {
                    text.push_str(&value);
                }
            }
            Ok(Event::End(event)) => {
                let name = local_name(event.local_name().as_ref());
                if name == "p"
                    && let Some((style, text)) = paragraph.take()
                {
                    let text = normalize_text(&text);
                    if !text.is_empty() {
                        let occurrence = occurrences.entry(text.clone()).or_default();
                        let key = EpubParagraphStyleKey {
                            document_path: document_path.to_string(),
                            text,
                            occurrence: *occurrence,
                        };
                        *occurrence += 1;
                        if style.italic || style.bold {
                            paragraphs.entry(key).or_insert(style);
                        }
                    }
                }
                if matches!(name.as_str(), "p" | "div") {
                    stack.pop();
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        buffer.clear();
    }
}

fn style_for_element(
    event: &quick_xml::events::BytesStart<'_>,
    stack: &[(String, EpubTextStyle)],
    italic_classes: &BTreeSet<String>,
    bold_classes: &BTreeSet<String>,
) -> EpubTextStyle {
    let mut style = stack.last().map(|(_, style)| *style).unwrap_or_default();
    if let Some(classes) = event
        .attributes()
        .flatten()
        .find(|attribute| attribute.key.local_name().as_ref() == "class")
        .and_then(|attribute| {
            attribute
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()
        })
    {
        for class in classes.split_ascii_whitespace() {
            if italic_classes.contains(class) {
                style.italic = true;
            }
            if bold_classes.contains(class) {
                style.bold = true;
            }
        }
    }
    style
}

fn local_name(name: &str) -> String {
    name.to_ascii_lowercase()
}

fn decode_text(event: &BytesText<'_>) -> String {
    let decoded = event.as_ref();
    quick_xml::escape::unescape(decoded)
        .map(|value| value.into_owned())
        .unwrap_or_else(|_| decoded.replace("&nbsp;", " ").replace("&shy;", ""))
}

fn ref_value(event: &BytesRef<'_>) -> Option<String> {
    if let Ok(Some(character)) = event.resolve_char_ref() {
        return Some(character.to_string());
    }
    let name = event.as_ref();
    match name {
        "amp" => Some("&".into()),
        "lt" => Some("<".into()),
        "gt" => Some(">".into()),
        "quot" => Some("\"".into()),
        "apos" => Some("'".into()),
        "nbsp" => Some(" ".into()),
        _ => None,
    }
}

fn normalize_text(text: &str) -> String {
    text.replace(['\u{a0}', '\n', '\r', '\t'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource_access::epub_package::{EpubContentDocument, EpubStylesheet};

    fn paragraph_style(
        facts: &EpubStyleFacts,
        document_path: &str,
        text: &str,
        occurrence: usize,
    ) -> Option<EpubTextStyle> {
        facts
            .paragraph_styles
            .get(&EpubParagraphStyleKey {
                document_path: document_path.to_string(),
                text: text.to_string(),
                occurrence,
            })
            .copied()
    }

    fn package(css: &str, documents: &[&str]) -> EpubPackage {
        EpubPackage {
            stylesheets: vec![EpubStylesheet {
                path: "styles/style.css".into(),
                css: css.into(),
            }],
            content_documents: documents
                .iter()
                .enumerate()
                .map(|(index, xhtml)| EpubContentDocument {
                    path: format!("text/ch{index}.xhtml"),
                    xhtml: (*xhtml).into(),
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn extracts_emphasis_and_image_width_classes() {
        let facts = EpubStyleSemantics::analyze(&package(
            r#"
            .speech { font-style: italic; }
            .loud { font-weight: 700; }
            .diary { font-style: oblique; font-weight: bold; }
            .ornament { width: 29.297%; }
            .hero { width: 100%; }
            .not-a-match span { font-style: italic; }
            "#,
            &[],
        ));

        assert!(facts.italic_classes.contains("speech"));
        assert!(facts.italic_classes.contains("diary"));
        assert!(facts.bold_classes.contains("loud"));
        assert!(facts.bold_classes.contains("diary"));
        assert_eq!(
            facts.image_widths.get("ornament").map(String::as_str),
            Some("29.297%")
        );
        assert_eq!(
            facts.image_widths.get("hero").map(String::as_str),
            Some("100%")
        );
        assert!(!facts.italic_classes.contains("not-a-match"));
    }

    #[test]
    fn maps_normalized_paragraph_text_to_inherited_styles() {
        let facts = EpubStyleSemantics::analyze(&package(
            r#"
            .body { font-style: italic; }
            .speech { font-style: italic; }
            .loud { font-weight: bold; }
            "#,
            &[r#"<html><body>
                    <div class="body"><p>One <span>paragraph</span>.</p></div>
                    <p class="speech">  Two
                        lines.  </p>
                    <p class="loud">A loud paragraph.</p>
                    <p>Plain.</p>
                </body></html>"#],
        ));

        assert_eq!(
            paragraph_style(&facts, "text/ch0.xhtml", "One paragraph.", 0),
            Some(EpubTextStyle {
                italic: true,
                bold: false
            })
        );
        assert_eq!(
            paragraph_style(&facts, "text/ch0.xhtml", "Two lines.", 0),
            Some(EpubTextStyle {
                italic: true,
                bold: false
            })
        );
        assert_eq!(
            paragraph_style(&facts, "text/ch0.xhtml", "A loud paragraph.", 0),
            Some(EpubTextStyle {
                italic: false,
                bold: true
            })
        );
        assert_eq!(paragraph_style(&facts, "text/ch0.xhtml", "Plain.", 0), None);
    }

    #[test]
    fn uses_document_path_and_occurrence_to_disambiguate_repeated_paragraphs() {
        let facts = EpubStyleSemantics::analyze(&package(
            ".italic { font-style: italic; }",
            &[
                r#"<html><body><p class="italic">Same line.</p><p>Same line.</p></body></html>"#,
                r#"<html><body><p class="italic">Same line.</p></body></html>"#,
            ],
        ));

        assert_eq!(
            paragraph_style(&facts, "text/ch0.xhtml", "Same line.", 0),
            Some(EpubTextStyle {
                italic: true,
                bold: false
            })
        );
        assert_eq!(
            paragraph_style(&facts, "text/ch0.xhtml", "Same line.", 1),
            None
        );
        assert_eq!(
            paragraph_style(&facts, "text/ch1.xhtml", "Same line.", 0),
            Some(EpubTextStyle {
                italic: true,
                bold: false
            })
        );
    }

    #[test]
    fn decodes_entities_and_ignores_malformed_documents() {
        let facts = EpubStyleSemantics::analyze(&package(
            ".italic { font-style: italic; }",
            &[
                r#"<html><body><p class="italic">A &amp; B&nbsp;C</p></body></html>"#,
                "<html><body><p class='italic'>broken",
            ],
        ));

        assert!(paragraph_style(&facts, "text/ch0.xhtml", "A & B C", 0).is_some());
    }
}
