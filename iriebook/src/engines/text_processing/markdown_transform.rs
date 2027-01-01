//! Markdown transformation logic for ebook formatting
//!
//! Transforms markdown structure to prepare for EPUB generation:
//! - Splits chapter headings with numbers or dashes
//! - Handles scene breaks (blank lines)
//! - Converts newlines to paragraph breaks
//! - Cleans up formatting artifacts

use crate::engines::text_processing::content_image_references::format_content_image_markdown;
use crate::engines::traits::{MarkdownTransformEngine, PreviousBooksOutcome};
use crate::utilities::content_image_layout::{
    CONTENT_IMAGE_PAGE_CLASS, CONTENT_IMAGE_SLOT_MARKER_PREFIX, ContentImageLayoutSettings,
    ContentImagePlacement,
};
use crate::utilities::error::IrieBookError;
use crate::utilities::publication_language::{
    PreviousBooksLabels, PublicationLabels, tested_previous_books_labels,
};
use crate::utilities::types::{
    BookMetadata, BookRevisionInfo, CopyrightRenderingConfig, SeriesBook,
};
use chrono::Datelike;
use nom::{
    IResult, Parser,
    branch::alt,
    bytes::complete::{tag, take_until},
    combinator::rest,
    sequence::preceded,
};
use regex::Regex;
use std::collections::BTreeMap;
use std::path::Path;

const PREVIOUS_BOOKS_TEMPLATE_FILE: &str = "previous-books-template.md";
const DEFAULT_PREVIOUS_BOOKS_TEMPLATE: &str = "{{#single_previous_book}}\n# {{previous_books_heading_singular}} {.previous-books-page .unnumbered .unlisted}\n{{/single_previous_book}}\n{{#multiple_previous_books}}\n# {{previous_books_heading_plural}} {.previous-books-page .unnumbered .unlisted}\n{{/multiple_previous_books}}\n\n<div class=\"previous-books-list\">\n\n{{#books}}\n<p class=\"previous-book-entry\"><span class=\"previous-book-number\">{{roman}}.</span> <span class=\"previous-book-title\"><em>{{title}}</em></span></p>\n{{/books}}\n\n</div>\n";

fn render_pdf_only_copyright_block(config: &CopyrightRenderingConfig) -> Option<String> {
    match config {
        CopyrightRenderingConfig::Standard => None,
        CopyrightRenderingConfig::BibliotecaNationalaRomaniei {
            author_heading,
            title,
            title_suffix,
            isbn,
            catalog_number,
        } => {
            if author_heading.trim().is_empty() || title.trim().is_empty() || isbn.trim().is_empty()
            {
                return None;
            }

            let catalog_line = match catalog_number.trim().is_empty() {
                true => String::new(),
                false => format!(
                    r#"{{\fontsize{{11.2}}{{13.4}}\selectfont {}\par}}"#,
                    escape_latex_text(catalog_number)
                ),
            };

            Some(format!(
                r#"

```{{=latex}}
\par\vfill
\noindent\begin{{minipage}}{{\linewidth}}
\noindent\fboxsep=2pt\fbox{{\fbox{{%
\begin{{minipage}}{{0.96\linewidth}}
{{\fontsize{{11.2}}{{13.4}}\selectfont\bfseries Descrierea CIP a Bibliotecii Naționale a României\par}}
{{\fontsize{{11.2}}{{13.4}}\selectfont\bfseries {}\par}}
\hspace*{{1.5em}}{{\fontsize{{11.2}}{{13.4}}\selectfont\bfseries {}}}{{\fontsize{{11.2}}{{13.4}}\selectfont {}\par}}
{{\fontsize{{11.2}}{{13.4}}\selectfont ISBN {}\par}}
{}
\end{{minipage}}% 
}}}}
\par\vspace{{0.6em}}
{{\fontsize{{10}}{{12}}\selectfont Responsabilitatea pentru conținut și tehnoredactare aparține exclusiv autorului.\par}}
\end{{minipage}}
```
"#,
                escape_latex_text(author_heading),
                escape_latex_text(title),
                escape_latex_text(title_suffix),
                escape_latex_text(isbn),
                catalog_line
            ))
        }
    }
}

fn escape_latex_text(value: &str) -> String {
    value
        .chars()
        .map(|ch| match ch {
            '&' => r#"\&"#.to_string(),
            '%' => r#"\%"#.to_string(),
            '$' => r#"\$"#.to_string(),
            '#' => r#"\#"#.to_string(),
            '_' => r#"\_"#.to_string(),
            '{' => r#"\{"#.to_string(),
            '}' => r#"\}"#.to_string(),
            '~' => r#"\textasciitilde{}"#.to_string(),
            '^' => r#"\textasciicircum{}"#.to_string(),
            '\\' => r#"\textbackslash{}"#.to_string(),
            _ => ch.to_string(),
        })
        .collect()
}

/// Token representing a single line with metadata
#[derive(Debug, Clone, PartialEq)]
struct Token {
    content: String,
    line_number: usize,
    kind: TokenKind,
}

/// Classification of token types based on line content
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::enum_variant_names)]
enum TokenKind {
    H2Line,           // Lines starting with "## "
    H1Line,           // Lines starting with "# "
    H3Line,           // Lines starting with "### "
    ItalicLine,       // Lines matching *text*
    SceneBreakMarker, // A line containing a scene break marker (\# or \#content#)
    BlankLine,        // Empty or whitespace-only
    TextLine,         // Everything else
}

/// AST node representing different content types in the markdown document
#[derive(Debug, Clone, PartialEq)]
enum ContentItem {
    Chapter {
        title: String,
        subtitle: Option<String>,
    },
    Header {
        level: u8,
        text: String,
    },
    Paragraph(String),
    ItalicLine(String),
    SceneBreak(Option<String>),
    BlankLine,
    Dedication(String), // H3 that is entirely italic (dedication page)
    ContentImagePage {
        markdown: String,
        slot: &'static str,
    }, // Manifest-owned content image page
}

/// Canonical chapter landmarks derived from the same transform used by publication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentImageManuscriptStructure {
    pub chapters: Vec<String>,
    pub has_dedication: bool,
}

/// Represents a parsed chapter number with its prefix
/// e.g., "Chapter 5" -> ChapterNumber { prefix: "Chapter", number: 5 }
#[derive(Debug, Clone, PartialEq)]
struct ChapterNumber {
    prefix: String,
    number: u32,
}

/// Extract chapter number and prefix from a title string
/// Returns None for titles without numbers (Prologue, Epilogue, etc.)
fn extract_chapter_number(title: &str) -> Option<ChapterNumber> {
    let words: Vec<&str> = title.split_whitespace().collect();

    match words.len() {
        0 => None,
        1 => {
            // Single word - check if it's just a number
            words[0].parse::<u32>().ok().map(|n| ChapterNumber {
                prefix: String::new(),
                number: n,
            })
        }
        _ => {
            // Last word should be the number
            let last = words.last()?;
            match last.parse::<u32>() {
                Ok(number) => {
                    let prefix = words[..words.len() - 1].join(" ");
                    Some(ChapterNumber { prefix, number })
                }
                Err(_) => None, // No number found - e.g., "Prologue"
            }
        }
    }
}

/// Calculate Levenshtein edit distance between two strings
/// Returns the minimum number of single-character edits (insertions, deletions, substitutions)
/// needed to transform one string into the other
fn levenshtein_distance(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let m = a_chars.len();
    let n = b_chars.len();

    // Edge cases
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }

    // Use two rows for space efficiency
    let mut prev_row: Vec<usize> = (0..=n).collect();
    let mut curr_row: Vec<usize> = vec![0; n + 1];

    for i in 1..=m {
        curr_row[0] = i;
        for j in 1..=n {
            let cost = if a_chars[i - 1] == b_chars[j - 1] {
                0
            } else {
                1
            };
            curr_row[j] = (prev_row[j] + 1) // deletion
                .min(curr_row[j - 1] + 1) // insertion
                .min(prev_row[j - 1] + cost); // substitution
        }
        std::mem::swap(&mut prev_row, &mut curr_row);
    }

    prev_row[n]
}

/// Check if two prefixes are similar enough to be considered the same series
/// Uses case-insensitive comparison and allows small edit distance for typo tolerance
fn prefixes_match(a: &str, b: &str) -> bool {
    let a_lower = a.to_lowercase();
    let b_lower = b.to_lowercase();

    // Exact match (case-insensitive)
    if a_lower == b_lower {
        return true;
    }

    // Allow edit distance for typo tolerance
    levenshtein_distance(&a_lower, &b_lower) <= FUZZY_PREFIX_MAX_EDIT_DISTANCE
}

/// Get or create a counter for a prefix, returning the next number and incrementing
/// Uses fuzzy matching to find existing series with similar prefixes
fn get_or_create_counter(counters: &mut Vec<(String, u32)>, prefix: &str) -> (String, u32) {
    // Find existing series with matching prefix (fuzzy)
    for (existing_prefix, count) in counters.iter_mut() {
        if prefixes_match(existing_prefix, prefix) {
            let num = *count;
            *count += 1;
            // Return the canonical (first seen) prefix for consistency
            return (existing_prefix.clone(), num);
        }
    }
    // New series - start at 1, store 2 as next
    counters.push((prefix.to_string(), 2));
    (prefix.to_string(), 1)
}

/// Renumber all chapters sequentially per series
/// Each unique prefix (e.g., "Chapter", "Capitolul", "Epilog") maintains its own counter
/// Non-numbered chapters (Prologue, Epilogue, etc.) are preserved as-is
/// Fuzzy matching handles minor typos in prefixes (e.g., "Capitol" and "Capitolul" are same series)
fn renumber_chapters(items: Vec<ContentItem>) -> Vec<ContentItem> {
    // Map from canonical prefix → next number
    let mut series_counters: Vec<(String, u32)> = Vec::new();

    items
        .into_iter()
        .map(|item| match item {
            ContentItem::Chapter { title, subtitle } => {
                match extract_chapter_number(&title) {
                    Some(parsed) => {
                        // Find or create counter for this prefix
                        let (canonical_prefix, next_number) =
                            get_or_create_counter(&mut series_counters, &parsed.prefix);
                        // Build new title with canonical prefix and new number
                        let new_title = if canonical_prefix.is_empty() {
                            next_number.to_string()
                        } else {
                            format!("{} {}", canonical_prefix, next_number)
                        };
                        ContentItem::Chapter {
                            title: new_title,
                            subtitle,
                        }
                    }
                    None => {
                        // Non-numbered chapter (Prologue, etc.) - keep as-is
                        ContentItem::Chapter { title, subtitle }
                    }
                }
            }
            other => other, // Non-chapter items pass through unchanged
        })
        .collect()
}

/// Concrete implementation of the MarkdownTransformEngine trait
pub struct MarkdownTransformer;

impl MarkdownTransformEngine for MarkdownTransformer {
    fn transform(&self, content: &str) -> Result<String, IrieBookError> {
        self.transform_with_default_scene_break(content, None)
    }

    fn transform_with_default_scene_break(
        &self,
        content: &str,
        default_scene_break: Option<&str>,
    ) -> Result<String, IrieBookError> {
        Ok(transform_impl(content, default_scene_break))
    }

    fn transform_with_content_image_placements(
        &self,
        content: &str,
        default_scene_break: Option<&str>,
        entries: &BTreeMap<String, ContentImageLayoutSettings>,
    ) -> Result<String, IrieBookError> {
        transform_with_content_image_placements(content, default_scene_break, entries)
    }

    fn generate_copyright_page(
        &self,
        book_folder: &Path,
        metadata: &BookMetadata,
        revision_info: Option<&BookRevisionInfo>,
    ) -> Result<Option<String>, IrieBookError> {
        let copyright_path = book_folder.join("copyright.txt");

        if !copyright_path.exists() {
            return Ok(None);
        }

        let disclaimer_text =
            std::fs::read_to_string(&copyright_path).map_err(|e| IrieBookError::FileRead {
                path: copyright_path.to_string_lossy().to_string(),
                source: e,
            })?;

        let author = &metadata.author;
        let year = chrono::Utc::now().year();

        // Extract rights text, stripping the © YEAR prefix if present (since we show that separately)
        let rights_text = metadata
            .rights
            .as_ref()
            .map(|r| {
                // Strip leading "© YYYY " or "© YYYY-" pattern
                let re = regex::Regex::new(r"^©\s*\d{4}\s*-?\s*").unwrap();
                re.replace(r, "").to_string()
            })
            .unwrap_or_default();

        let isbn_line = if let Some(text) = metadata.identifier_display_text() {
            format!(r#"<p class="copyright-isbn">{}</p>"#, text)
        } else {
            String::new()
        };

        let revision_line = if let Some(info) = revision_info {
            format!(
                r#"<p class="copyright-isbn">IrieBook revision: {} ({})</p>"#,
                info.short_hash, info.commit_date
            )
        } else {
            String::new()
        };

        let copyright_page = format!(
            r#"# {{.copyright-page .unnumbered .unlisted}}

<div class="copyright">
<p class="copyright-owner">© {} {}</p>
<p class="copyright-rights">{}</p>
<div class="copyright-disclaimer">{}</div>
{}
{}
</div>
"#,
            year, author, rights_text, disclaimer_text, isbn_line, revision_line
        );

        Ok(Some(copyright_page))
    }

    fn generate_pdf_only_copyright_block(
        &self,
        copyright_config: &CopyrightRenderingConfig,
    ) -> Option<String> {
        render_pdf_only_copyright_block(copyright_config)
    }

    fn generate_previous_books_page(
        &self,
        book_folder: &Path,
        labels: PublicationLabels,
        previous_books: &[SeriesBook],
    ) -> Result<PreviousBooksOutcome, IrieBookError> {
        self.generate_previous_books_page_with_heading(book_folder, labels, None, previous_books)
    }

    fn generate_previous_books_page_with_heading(
        &self,
        book_folder: &Path,
        labels: PublicationLabels,
        heading_override: Option<&str>,
        previous_books: &[SeriesBook],
    ) -> Result<PreviousBooksOutcome, IrieBookError> {
        if previous_books.is_empty() {
            return Ok(PreviousBooksOutcome::NotNeeded);
        }

        let heading_override = heading_override
            .map(str::trim)
            .filter(|heading| !heading.is_empty());
        let has_labels = labels.previous_books.is_some() || heading_override.is_some();
        let template_path = book_folder.join(PREVIOUS_BOOKS_TEMPLATE_FILE);
        if !template_path.exists() {
            if !has_labels {
                return Ok(PreviousBooksOutcome::SkippedNoLabels);
            }
            std::fs::write(&template_path, DEFAULT_PREVIOUS_BOOKS_TEMPLATE).map_err(|source| {
                IrieBookError::FileWrite {
                    path: template_path.to_string_lossy().to_string(),
                    source,
                }
            })?;
        }

        let template =
            std::fs::read_to_string(&template_path).map_err(|source| IrieBookError::FileRead {
                path: template_path.to_string_lossy().to_string(),
                source,
            })?;

        // The generated default keeps placeholders so a later language change is applied
        // at render time. A user-edited template is still rendered, not overwritten.
        let generated_default = is_generated_default(&template);
        if generated_default && !has_labels {
            return Ok(PreviousBooksOutcome::SkippedNoLabels);
        }
        let template = if generated_default {
            DEFAULT_PREVIOUS_BOOKS_TEMPLATE
        } else {
            template.as_str()
        };

        Ok(PreviousBooksOutcome::Rendered(
            render_previous_books_template(template, labels, heading_override, previous_books),
        ))
    }
}

/// Detect the current placeholder default and the exact legacy generated defaults that
/// froze one tested language's headings into the file. Arbitrary custom heading text is
/// intentionally not normalized into a match.
fn is_generated_default(template: &str) -> bool {
    template == DEFAULT_PREVIOUS_BOOKS_TEMPLATE
        || tested_previous_books_labels()
            .iter()
            .any(|labels| template == legacy_generated_default(*labels).as_str())
}

fn legacy_generated_default(labels: PreviousBooksLabels) -> String {
    DEFAULT_PREVIOUS_BOOKS_TEMPLATE
        .replace("{{previous_books_heading_singular}}", labels.singular)
        .replace("{{previous_books_heading_plural}}", labels.plural)
}

fn render_previous_books_template(
    template: &str,
    labels: PublicationLabels,
    heading_override: Option<&str>,
    previous_books: &[SeriesBook],
) -> String {
    let (singular, plural) = match heading_override {
        Some(heading) => (heading.to_owned(), heading.to_owned()),
        None => labels
            .previous_books
            .map(|labels| (labels.singular.to_owned(), labels.plural.to_owned()))
            .unwrap_or_default(),
    };
    let template = template
        .replace("{{previous_books_heading_singular}}", &singular)
        .replace("{{previous_books_heading_plural}}", &plural);
    let template = render_previous_books_conditionals(&template, previous_books.len());
    let Some(block_start) = template.find("{{#books}}") else {
        return template;
    };
    let Some(relative_block_end) = template[block_start..].find("{{/books}}") else {
        return template;
    };

    let block_content_start = block_start + "{{#books}}".len();
    let block_end = block_start + relative_block_end;
    let block = &template[block_content_start..block_end];
    let rendered_books = previous_books
        .iter()
        .map(|book| render_previous_book_block(block, book))
        .collect::<Vec<_>>()
        .join("");

    format!(
        "{}{}{}",
        &template[..block_start],
        rendered_books,
        &template[block_end + "{{/books}}".len()..]
    )
}

fn render_previous_books_conditionals(template: &str, count: usize) -> String {
    let rendered = render_conditional_section(template, "single_previous_book", count == 1);
    render_conditional_section(&rendered, "multiple_previous_books", count > 1)
}

fn render_conditional_section(template: &str, section_name: &str, include: bool) -> String {
    let start_marker = format!("{{{{#{section_name}}}}}");
    let end_marker = format!("{{{{/{section_name}}}}}");
    let mut rendered = String::new();
    let mut rest = template;

    while let Some(start) = rest.find(&start_marker) {
        rendered.push_str(&rest[..start]);
        let after_start = &rest[start + start_marker.len()..];
        let Some(end) = after_start.find(&end_marker) else {
            rendered.push_str(&rest[start..]);
            return rendered;
        };

        if include {
            rendered.push_str(&after_start[..end]);
        }
        rest = &after_start[end + end_marker.len()..];
    }

    rendered.push_str(rest);
    rendered
}

fn render_previous_book_block(template: &str, book: &SeriesBook) -> String {
    template
        .replace("{{roman}}", &book.roman_position)
        .replace("{{position}}", &book.position.to_string())
        .replace("{{title}}", &book.title)
        .replace("{{author}}", &book.author)
}

/// Extract prefix and optional number from the beginning
/// Cleans escaped dashes first (same as clean_subtitle does)
fn extract_prefix_with_number(s: &str) -> Option<String> {
    // Clean escaped dashes first (same as clean_subtitle does)
    // Also handle trailing backslash (when dash is separated by parser)
    let cleaned = s
        .trim()
        .replace("\\-", "")
        .replace("\\–", "")
        .replace("\\—", "");
    let trimmed = cleaned.trim().trim_end_matches('\\').trim();

    let words: Vec<&str> = trimmed.split_whitespace().collect();

    if words.len() >= 2 {
        let last_word = words.last()?;
        if last_word.parse::<u32>().is_ok() {
            let prefix = words[..words.len() - 1].join(" ");
            return Some(format!("{} {}", prefix, last_word));
        }
    }

    Some(trimmed.to_string())
}

/// Clean subtitle text by removing escaped dashes and normalizing whitespace
fn clean_subtitle(s: &str) -> String {
    s.trim()
        .replace("\\-", "")
        .replace("\\–", "")
        .replace("\\—", "")
        .trim_matches(|c: char| c == '-' || c == '–' || c == '—')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Check if text looks like a paragraph rather than a subtitle
fn should_keep_as_subtitle(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    let looks_like_paragraph =
        text.contains(',') || text.contains('.') || text.contains('!') || text.contains('?');
    !looks_like_paragraph
}

/// Check if a line is italicized (markdown format: *text*)
fn is_italic_line(line: &str) -> bool {
    let trimmed = line.trim();
    // Line is italicized if it starts with * and ends with *
    // Must have content between the asterisks (length > 2)
    trimmed.starts_with('*') && trimmed.ends_with('*') && trimmed.len() > 2
}

/// Parse chapter heading with Unicode en-dash (–) separator
fn parse_unicode_endash(input: &str) -> IResult<&str, (&str, &str)> {
    let (remaining, (prefix, subtitle)) =
        (take_until(" – "), preceded(tag(" – "), rest)).parse(input)?;

    Ok((remaining, (prefix, subtitle)))
}

/// Parse chapter heading with Unicode em-dash (—) separator
fn parse_unicode_emdash(input: &str) -> IResult<&str, (&str, &str)> {
    let (remaining, (prefix, subtitle)) =
        (take_until(" — "), preceded(tag(" — "), rest)).parse(input)?;

    Ok((remaining, (prefix, subtitle)))
}

/// Parse chapter heading with hyphen and spaces separator
fn parse_hyphen_with_spaces(input: &str) -> IResult<&str, (&str, &str)> {
    let (remaining, (prefix, subtitle)) =
        (take_until(" - "), preceded(tag(" - "), rest)).parse(input)?;

    Ok((remaining, (prefix, subtitle)))
}

/// Parse chapter heading with hyphen (no spaces)
fn parse_hyphen_no_spaces(input: &str) -> IResult<&str, (&str, &str)> {
    let (remaining, (prefix, subtitle)) =
        (take_until("-"), preceded(tag("-"), rest)).parse(input)?;

    Ok((remaining, (prefix, subtitle)))
}

/// Parse chapter heading using nom combinators
/// Tries patterns in order: en-dash, em-dash, hyphen with spaces, hyphen no spaces
fn parse_chapter_with_dash(input: &str) -> IResult<&str, (&str, &str)> {
    alt((
        parse_unicode_endash,
        parse_unicode_emdash,
        parse_hyphen_with_spaces,
        parse_hyphen_no_spaces,
    ))
    .parse(input)
}

/// Parse chapter heading content and extract title and optional subtitle
/// Returns (title, Some(subtitle)) if a subtitle is found and valid, or (title, None) otherwise
fn parse_chapter_content(rest: &str) -> (String, Option<String>) {
    // Try to parse with dash patterns
    if let Ok((_, (prefix, subtitle))) = parse_chapter_with_dash(rest) {
        // Try to extract prefix with number
        if let Some(title) = extract_prefix_with_number(prefix) {
            let processed_subtitle = clean_subtitle(subtitle);
            if should_keep_as_subtitle(&processed_subtitle) {
                return (title, Some(processed_subtitle));
            }

            // Subtitle rejected, check if empty (e.g., "Chapter 1 -")
            if processed_subtitle.is_empty() {
                return (title, None);
            }
        }
    }

    // Try space-separated pattern: "Chapter 1 The Beginning"
    let words: Vec<&str> = rest.split_whitespace().collect();
    if words.len() >= 3 && words[1].parse::<u32>().is_ok() {
        let prefix = format!("{} {}", words[0], words[1]);
        let subtitle_clean = clean_subtitle(&words[2..].join(" "));

        if should_keep_as_subtitle(&subtitle_clean) {
            return (prefix, Some(subtitle_clean));
        }
    }

    // No valid pattern found, return the whole thing as title
    (rest.to_string(), None)
}

/// Heading text carrying an explicit anchor or attribute block marks a structural
/// heading (for example imported EPUB sections) and must not be read as a subtitle.
fn has_explicit_heading_identity(text: &str) -> bool {
    text.contains("{#")
}

/// Extract a chapter subtitle from an H3 immediately following its H2 heading.
/// Italics wrapping the whole heading are presentation only and are stripped.
fn paired_h3_subtitle(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || has_explicit_heading_identity(trimmed) {
        return None;
    }

    let stripped = if trimmed.starts_with('*') && trimmed.ends_with('*') && trimmed.len() > 2 {
        trimmed[1..trimmed.len() - 1].trim()
    } else {
        trimmed
    };
    let cleaned = clean_subtitle(stripped);
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

/// Tokenize the input content into classified tokens with line numbers
fn tokenize(content: &str) -> Vec<Token> {
    // Normalize line endings
    let content = content.replace("\r\n", "\n");

    content
        .lines()
        .enumerate()
        .map(|(idx, line)| {
            let kind = if is_scene_break_marker(line) {
                TokenKind::SceneBreakMarker
            } else if line.starts_with("### ") {
                TokenKind::H3Line
            } else if line.starts_with("## ") {
                TokenKind::H2Line
            } else if line.starts_with("# ") {
                TokenKind::H1Line
            } else if line.trim().is_empty() {
                TokenKind::BlankLine
            } else if is_italic_line(line) {
                TokenKind::ItalicLine
            } else {
                TokenKind::TextLine
            };

            Token {
                content: line.to_string(),
                line_number: idx + 1,
                kind,
            }
        })
        .collect()
}

fn is_scene_break_marker(line: &str) -> bool {
    parse_scene_break_marker(line).is_some()
}

fn parse_scene_break_marker(line: &str) -> Option<Option<String>> {
    let trimmed = line.trim();

    if trimmed == r"\#" {
        return Some(None);
    }

    let marker = trimmed
        .strip_prefix(r"\#")
        .or_else(|| trimmed.strip_prefix('#'))?;
    marker
        .strip_suffix(r"\#")
        .or_else(|| marker.strip_suffix('#'))
        .filter(|content| !content.is_empty())
        .map(|content| Some(content.to_string()))
}

fn escape_html_text(value: &str) -> String {
    value
        .chars()
        .map(|ch| match ch {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            '\'' => "&#39;".to_string(),
            _ => ch.to_string(),
        })
        .collect()
}

/// Parse tokens into ContentItems (AST)
fn parse_tokens(tokens: Vec<Token>) -> Vec<ContentItem> {
    let mut items = Vec::new();
    let mut i = 0;

    while i < tokens.len() {
        let token = &tokens[i];

        match token.kind {
            TokenKind::H2Line => {
                // Parse chapter heading: "## Chapter 1 - Subtitle"
                let rest = &token.content[3..]; // Skip "## "
                let (title, mut subtitle) = parse_chapter_content(rest);
                let mut consumed = 1;

                // An H3 immediately following the chapter heading (blank lines allowed)
                // is the subtitle when the heading does not already carry a dash subtitle.
                if subtitle.is_none() {
                    let mut next = i + 1;
                    while next < tokens.len() && matches!(tokens[next].kind, TokenKind::BlankLine) {
                        next += 1;
                    }
                    if next < tokens.len() && tokens[next].kind == TokenKind::H3Line {
                        let h3_text = tokens[next]
                            .content
                            .strip_prefix("### ")
                            .unwrap_or(&tokens[next].content);
                        if let Some(paired_subtitle) = paired_h3_subtitle(h3_text) {
                            subtitle = Some(paired_subtitle);
                            consumed = next - i + 1;
                        }
                    }
                }

                items.push(ContentItem::Chapter { title, subtitle });
                i += consumed;
            }
            TokenKind::H1Line => {
                // H1 header
                let text = token.content[2..].to_string(); // Skip "# "
                items.push(ContentItem::Header { level: 1, text });
                i += 1;
            }
            TokenKind::H3Line => {
                // H3 header
                let text = token.content[4..].to_string(); // Skip "### "
                // Check if entire content is italic (*text*) -> dedication page
                if is_italic_line(&text) {
                    // Strip the asterisks for clean dedication text
                    let inner = text.trim().trim_matches('*').to_string();
                    items.push(ContentItem::Dedication(inner));
                } else {
                    items.push(ContentItem::Header { level: 3, text });
                }
                i += 1;
            }
            TokenKind::BlankLine => {
                // Group consecutive blank lines into a single BlankLine item
                while i < tokens.len() && matches!(tokens[i].kind, TokenKind::BlankLine) {
                    i += 1;
                }
                items.push(ContentItem::BlankLine);
            }
            TokenKind::ItalicLine => {
                items.push(ContentItem::ItalicLine(token.content.clone()));
                i += 1;
            }
            TokenKind::SceneBreakMarker => {
                items.push(ContentItem::SceneBreak(
                    parse_scene_break_marker(&token.content).flatten(),
                ));
                i += 1;
            }
            TokenKind::TextLine => {
                items.push(ContentItem::Paragraph(token.content.clone()));
                i += 1;
            }
        }
    }

    items
}

/// Check if a ContentItem is a header or chapter
fn is_header_or_chapter(item: &ContentItem) -> bool {
    matches!(
        item,
        ContentItem::Chapter { .. } | ContentItem::Header { .. }
    )
}

/// Check if a ContentItem is normal prose (paragraph or blank)
fn is_normal_prose(item: &ContentItem) -> bool {
    matches!(item, ContentItem::Paragraph(_))
}

/// Check if a ContentItem is an italic line
fn is_italic_content(item: &ContentItem) -> bool {
    matches!(item, ContentItem::ItalicLine(_))
}

/// Minimum consecutive text lines required on both sides of a blank line for scene break
pub const CHUNKY_PARAGRAPH_THRESHOLD: usize = 10;

/// Maximum Levenshtein edit distance for two chapter prefixes to count as the same series
/// (typo tolerance, e.g. "Capitol" vs "Capitolul")
pub const FUZZY_PREFIX_MAX_EDIT_DISTANCE: usize = 2;

/// Count consecutive text lines (paragraphs) backwards from index (exclusive)
/// Stops at any non-paragraph item (blank line, header, italic, etc.)
fn count_chunk_lines_before(items: &[ContentItem], index: usize) -> usize {
    let mut count = 0;
    let mut i = index;
    while i > 0 {
        i -= 1;
        if matches!(items[i], ContentItem::Paragraph(_)) {
            count += 1;
        } else {
            break;
        }
    }
    count
}

/// Count consecutive text lines (paragraphs) forwards from index (exclusive)
/// Stops at any non-paragraph item (blank line, header, italic, etc.)
fn count_chunk_lines_after(items: &[ContentItem], index: usize) -> usize {
    let mut count = 0;
    let mut i = index + 1;
    while i < items.len() {
        if matches!(items[i], ContentItem::Paragraph(_)) {
            count += 1;
            i += 1;
        } else {
            break;
        }
    }
    count
}

/// Transform ContentItems by applying business rules
fn transform_items(items: Vec<ContentItem>) -> Vec<ContentItem> {
    let mut result = Vec::new();
    let mut i = 0;

    while i < items.len() {
        let item = &items[i];

        match item {
            ContentItem::BlankLine => {
                // Check if we should convert this blank line to a scene break
                let prev_item = if i > 0 { Some(&items[i - 1]) } else { None };
                let next_item = if i + 1 < items.len() {
                    Some(&items[i + 1])
                } else {
                    None
                };

                // Add scene break if both surrounding items are normal prose
                // (not italic, not header, not blank) AND both chunks are "chunky" (20+ lines)
                let should_add_scene_break = match (prev_item, next_item) {
                    (Some(prev), Some(next)) => {
                        is_normal_prose(prev)
                            && is_normal_prose(next)
                            && !is_italic_content(prev)
                            && !is_italic_content(next)
                            && count_chunk_lines_before(&items, i) >= CHUNKY_PARAGRAPH_THRESHOLD
                            && count_chunk_lines_after(&items, i) >= CHUNKY_PARAGRAPH_THRESHOLD
                    }
                    _ => false,
                };

                if should_add_scene_break {
                    result.push(ContentItem::SceneBreak(None));
                } else {
                    result.push(ContentItem::BlankLine);
                }

                i += 1;
            }
            ContentItem::SceneBreak(_) => {
                // Remove scene breaks adjacent to headers/chapters
                let prev_is_header = i > 0 && is_header_or_chapter(&items[i - 1]);
                let next_is_header = i + 1 < items.len() && is_header_or_chapter(&items[i + 1]);

                if !prev_is_header && !next_is_header {
                    result.push(item.clone());
                }

                i += 1;
            }
            _ => {
                result.push(item.clone());
                i += 1;
            }
        }
    }

    result
}

/// Check if two consecutive items need paragraph spacing
fn needs_paragraph_spacing(current: &ContentItem, next: &ContentItem) -> bool {
    // Add paragraph spacing between prose/italic items when there's no blank/scene break
    matches!(
        (current, next),
        (ContentItem::Paragraph(_), ContentItem::Paragraph(_))
            | (ContentItem::Paragraph(_), ContentItem::ItalicLine(_))
            | (ContentItem::ItalicLine(_), ContentItem::Paragraph(_))
            | (ContentItem::ItalicLine(_), ContentItem::ItalicLine(_))
    )
}

/// Merge consecutive Dedication items (optionally separated by BlankLine) into one
fn merge_dedications(items: Vec<ContentItem>) -> Vec<ContentItem> {
    let mut merged = Vec::new();
    let mut i = 0;
    while i < items.len() {
        if let ContentItem::Dedication(text) = &items[i] {
            let mut parts = vec![text.clone()];
            let mut j = i + 1;
            while j < items.len() {
                match &items[j] {
                    ContentItem::Dedication(t) => {
                        parts.push(t.clone());
                        j += 1;
                    }
                    ContentItem::BlankLine => {
                        if j + 1 < items.len() && matches!(items[j + 1], ContentItem::Dedication(_))
                        {
                            j += 1;
                        } else {
                            break;
                        }
                    }
                    _ => break,
                }
            }
            let combined = parts.join("</em></p>\n<p><em>");
            merged.push(ContentItem::Dedication(combined));
            i = j;
        } else {
            merged.push(items[i].clone());
            i += 1;
        }
    }
    merged
}

/// Render ContentItems back to markdown string
fn render_items(items: Vec<ContentItem>, default_scene_break: Option<&str>) -> String {
    let default_scene_break = default_scene_break
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let items = merge_dedications(items);
    let mut lines = Vec::new();

    for (i, item) in items.iter().enumerate() {
        match item {
            ContentItem::Chapter { title, subtitle } => {
                // Add proper spacing before chapter if previous item is not blank
                if i > 0
                    && !matches!(
                        items[i - 1],
                        ContentItem::BlankLine | ContentItem::SceneBreak(_)
                    )
                {
                    lines.push(String::new());
                    lines.push(String::new()); // Add 2 blank lines before chapter
                }

                lines.push(format!("# {}", title));
                if let Some(sub) = subtitle {
                    lines.push(format!("<p class=\"subtitle\">{}</p>", sub));
                }
            }
            ContentItem::Header { level, text } => {
                // Add proper spacing before header if previous item is not blank
                if i > 0
                    && !matches!(
                        items[i - 1],
                        ContentItem::BlankLine | ContentItem::SceneBreak(_)
                    )
                {
                    lines.push(String::new());
                    lines.push(String::new()); // Add 2 blank lines before header
                }

                let hashes = "#".repeat(*level as usize);
                lines.push(format!("{} {}", hashes, text));
            }
            ContentItem::Paragraph(text) => {
                lines.push(text.clone());
            }
            ContentItem::ItalicLine(text) => {
                lines.push(text.clone());
            }
            ContentItem::SceneBreak(content) => {
                lines.push(String::new()); // Blank line before scene break (for Pandoc to close preceding paragraph)
                if let Some(content) = content.as_deref().or(default_scene_break) {
                    lines.push(format!(
                        "<div class='scene-break custom-scene-break'>{}</div>",
                        escape_html_text(content)
                    ));
                } else {
                    lines.push("<div class='scene-break'></div>".to_string());
                }
                lines.push(String::new()); // Blank line after scene break
            }
            ContentItem::BlankLine => {
                lines.push(String::new());
            }
            ContentItem::Dedication(text) => {
                // Dedication page: needs its own section for proper page break
                // The H1 with .unlisted won't appear in ToC, .unnumbered removes chapter number
                lines.push(String::new());
                lines.push("# {.dedication-page .unnumbered .unlisted}".to_string());
                lines.push(String::new());
                lines.push(format!(
                    "<div class=\"dedication\"><p><em>{}</em></p></div>",
                    text
                ));
            }
            ContentItem::ContentImagePage { markdown, slot } => {
                lines.push(String::new());
                lines.push(format!(
                    "# {{.{CONTENT_IMAGE_PAGE_CLASS} .unnumbered .unlisted}}"
                ));
                lines.push(String::new());
                lines.push(format!(
                    "<!-- {CONTENT_IMAGE_SLOT_MARKER_PREFIX} {slot} -->"
                ));
                lines.push(String::new());
                lines.push(markdown.clone());
                lines.push(String::new());
            }
        }

        // Add paragraph spacing if needed
        if i + 1 < items.len() {
            let next = &items[i + 1];

            if needs_paragraph_spacing(item, next) {
                lines.push(String::new()); // Add blank line between paragraphs
            }
        }
    }

    // Ensure proper spacing before headers (at least 2 blank lines)
    let spacing_re = Regex::new(r"(?m)([^\n])\n\n(#|##|###)").unwrap();
    let with_spacing = lines.join("\n");
    let result = spacing_re.replace_all(&with_spacing, "$1\n\n\n$2");

    result.to_string()
}

/// Implementation of the markdown transformation logic (infallible)
///
/// This uses a 5-stage parser pipeline:
/// 1. Lexer: Tokenize input into classified tokens
/// 2. Parser: Convert tokens to AST (ContentItems) using nom combinators
/// 3. Renumber: Consolidate chapter numbers sequentially
/// 4. Transformer: Apply business rules (scene breaks, spacing)
/// 5. Renderer: Convert AST back to markdown string
fn canonical_items(content: &str) -> Vec<ContentItem> {
    let tokens = tokenize(content);
    let items = parse_tokens(tokens);
    let items = renumber_chapters(items);
    let items = transform_items(items);
    merge_dedications(items)
}

fn normalize_chapter_title_for_match(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(['\u{2018}', '\u{2019}'], "'")
        .replace(['\u{201c}', '\u{201d}'], "\"")
        .replace(['\u{2013}', '\u{2014}'], "-")
}

fn manuscript_structure_from_items(items: &[ContentItem]) -> ContentImageManuscriptStructure {
    let mut chapters = Vec::new();
    let mut has_dedication = false;
    for item in items {
        match item {
            ContentItem::Chapter { title, .. } => chapters.push(title.clone()),
            ContentItem::Dedication(_) => has_dedication = true,
            _ => {}
        }
    }
    ContentImageManuscriptStructure {
        chapters,
        has_dedication,
    }
}

/// Return the published chapter titles (including unnumbered openings such as
/// Prologue) and whether the manuscript contains a dedication page.
pub fn content_image_manuscript_structure(content: &str) -> ContentImageManuscriptStructure {
    let content = strip_leading_markdown_h1(content);
    manuscript_structure_from_items(&canonical_items(&content))
}

/// Validate that a stored placement target still exists in the manuscript structure.
pub fn validate_content_image_placement(
    relative_path: &str,
    placement: &ContentImagePlacement,
    structure: &ContentImageManuscriptStructure,
) -> Result<(), IrieBookError> {
    match placement {
        ContentImagePlacement::AfterDedication => {
            if !structure.has_dedication {
                return Err(IrieBookError::ContentImage(format!(
                    "Content image '{relative_path}' is placed after the dedication, but the manuscript has no dedication page"
                )));
            }
            Ok(())
        }
        ContentImagePlacement::BeforeChapter { chapter, title } => {
            let Some(index) = chapter.checked_sub(1).map(|value| value as usize) else {
                return Err(IrieBookError::ContentImage(format!(
                    "Content image '{relative_path}' has an invalid chapter placement chapter 0"
                )));
            };
            let Some(actual_title) = structure.chapters.get(index) else {
                return Err(IrieBookError::ContentImage(format!(
                    "Content image '{relative_path}' is placed before chapter {chapter}, but the manuscript has {} chapters",
                    structure.chapters.len()
                )));
            };
            if normalize_chapter_title_for_match(actual_title)
                != normalize_chapter_title_for_match(title)
            {
                return Err(IrieBookError::ContentImage(format!(
                    "Content image '{relative_path}' was placed before chapter {chapter} '{title}', but that chapter is now '{actual_title}'"
                )));
            }
            Ok(())
        }
    }
}

fn transform_impl(content: &str, default_scene_break: Option<&str>) -> String {
    render_items(canonical_items(content), default_scene_break)
}

/// Transform a manuscript and inject manifest-placed content image pages at their
/// semantic slots (after dedication, or immediately before a selected chapter).
pub fn transform_with_content_image_placements(
    content: &str,
    default_scene_break: Option<&str>,
    entries: &BTreeMap<String, ContentImageLayoutSettings>,
) -> Result<String, IrieBookError> {
    let mut items = canonical_items(content);
    let slots: Vec<(&String, &ContentImageLayoutSettings, &ContentImagePlacement)> = entries
        .iter()
        .filter_map(|(relative_path, settings)| {
            settings
                .placement
                .as_ref()
                .map(|placement| (relative_path, settings, placement))
        })
        .collect();
    if slots.is_empty() {
        return Ok(render_items(items, default_scene_break));
    }

    let structure = manuscript_structure_from_items(&items);
    let chapter_indices: Vec<usize> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| matches!(item, ContentItem::Chapter { .. }).then_some(index))
        .collect();
    let dedication_index = items
        .iter()
        .position(|item| matches!(item, ContentItem::Dedication(_)));
    let mut occupied_slots: Vec<&ContentImagePlacement> = Vec::new();
    let mut resolved: Vec<(usize, u8, String, &'static str)> = Vec::new();

    for (relative_path, settings, placement) in slots {
        if occupied_slots
            .iter()
            .any(|existing| existing.occupies_same_slot(placement))
        {
            return Err(IrieBookError::ContentImage(format!(
                "Content image '{relative_path}' uses a page placement that is already assigned to another image"
            )));
        }
        occupied_slots.push(placement);
        let normalized = settings.normalized()?;
        let normalized_placement = normalized
            .placement
            .as_ref()
            .expect("normalized slot settings retain their placement");
        validate_content_image_placement(relative_path, normalized_placement, &structure)?;
        let markdown = format_content_image_markdown(relative_path, &normalized);
        match normalized_placement {
            ContentImagePlacement::AfterDedication => {
                let index = dedication_index.expect("validated dedication exists");
                resolved.push((index + 1, 0, markdown, "after-dedication"));
            }
            ContentImagePlacement::BeforeChapter { chapter, .. } => {
                let index = chapter_indices[(*chapter - 1) as usize];
                resolved.push((index, 1, markdown, "before-chapter"));
            }
        }
    }

    resolved.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)));
    for (index, _, markdown, slot) in resolved.into_iter().rev() {
        items.insert(index, ContentItem::ContentImagePage { markdown, slot });
    }
    Ok(render_items(items, default_scene_break))
}

pub(crate) fn strip_leading_markdown_h1(markdown: &str) -> String {
    let Some((first_line, rest)) = markdown.split_once('\n') else {
        return if is_markdown_h1(markdown) {
            String::new()
        } else {
            markdown.to_string()
        };
    };

    if !is_markdown_h1(first_line) {
        return markdown.to_string();
    }

    strip_one_leading_blank_line(rest).to_string()
}

fn is_markdown_h1(line: &str) -> bool {
    let line = line.trim_end_matches('\r');
    line.starts_with("# ") && !line.starts_with("##")
}

fn strip_one_leading_blank_line(markdown: &str) -> &str {
    let Some(blank_line_end) = markdown.find('\n').map(|index| index + 1) else {
        return markdown;
    };

    if markdown[..blank_line_end].trim().is_empty() {
        &markdown[blank_line_end..]
    } else {
        markdown
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utilities::publication_language::PublicationLanguageProfile;
    use crate::utilities::types::{CopyrightRenderingConfig, Identifier};
    use std::fs;
    use tempfile::TempDir;

    fn labels_for(language: &str) -> PublicationLabels {
        PublicationLanguageProfile::resolve(None, Some(language))
            .profile
            .labels()
    }

    fn rendered(outcome: PreviousBooksOutcome) -> String {
        match outcome {
            PreviousBooksOutcome::Rendered(page) => page,
            other => panic!("expected rendered previous-books page, got {other:?}"),
        }
    }

    fn legacy_generated_template(language: &str) -> String {
        let labels = labels_for(language).previous_books.unwrap();
        DEFAULT_PREVIOUS_BOOKS_TEMPLATE
            .replace("{{previous_books_heading_singular}}", labels.singular)
            .replace("{{previous_books_heading_plural}}", labels.plural)
    }

    // ==========================================
    // Chapter Renumbering Tests (TDD)
    // ==========================================

    #[test]
    fn extract_chapter_number_basic() {
        let result = extract_chapter_number("Chapter 5");
        assert!(result.is_some());
        let parsed = result.unwrap();
        assert_eq!(parsed.prefix, "Chapter");
        assert_eq!(parsed.number, 5);
    }

    #[test]
    fn extract_chapter_number_romanian() {
        let result = extract_chapter_number("Capitolul 3");
        assert!(result.is_some());
        let parsed = result.unwrap();
        assert_eq!(parsed.prefix, "Capitolul");
        assert_eq!(parsed.number, 3);
    }

    #[test]
    fn extract_chapter_number_part() {
        let result = extract_chapter_number("Part 10");
        assert!(result.is_some());
        let parsed = result.unwrap();
        assert_eq!(parsed.prefix, "Part");
        assert_eq!(parsed.number, 10);
    }

    #[test]
    fn extract_chapter_number_multi_word_prefix() {
        let result = extract_chapter_number("Book One Chapter 7");
        assert!(result.is_some());
        let parsed = result.unwrap();
        assert_eq!(parsed.prefix, "Book One Chapter");
        assert_eq!(parsed.number, 7);
    }

    #[test]
    fn extract_chapter_number_no_number_prologue() {
        let result = extract_chapter_number("Prologue");
        assert!(result.is_none());
    }

    #[test]
    fn extract_chapter_number_no_number_epilogue() {
        let result = extract_chapter_number("Epilogue");
        assert!(result.is_none());
    }

    #[test]
    fn extract_chapter_number_just_number() {
        let result = extract_chapter_number("42");
        assert!(result.is_some());
        let parsed = result.unwrap();
        assert_eq!(parsed.prefix, "");
        assert_eq!(parsed.number, 42);
    }

    fn assert_chapter_title(item: &ContentItem, expected_title: &str) {
        match item {
            ContentItem::Chapter { title, .. } => {
                assert_eq!(title, expected_title);
            }
            _ => panic!("Expected Chapter, got {:?}", item),
        }
    }

    #[test]
    fn renumber_chapters_sequential_input() {
        let items = vec![
            ContentItem::Chapter {
                title: "Chapter 1".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Chapter 2".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Chapter 3".to_string(),
                subtitle: None,
            },
        ];

        let result = renumber_chapters(items);

        assert_chapter_title(&result[0], "Chapter 1");
        assert_chapter_title(&result[1], "Chapter 2");
        assert_chapter_title(&result[2], "Chapter 3");
    }

    #[test]
    fn renumber_chapters_gaps_in_numbering() {
        let items = vec![
            ContentItem::Chapter {
                title: "Chapter 1".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Chapter 3".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Chapter 5".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Chapter 7".to_string(),
                subtitle: None,
            },
        ];

        let result = renumber_chapters(items);

        assert_chapter_title(&result[0], "Chapter 1");
        assert_chapter_title(&result[1], "Chapter 2");
        assert_chapter_title(&result[2], "Chapter 3");
        assert_chapter_title(&result[3], "Chapter 4");
    }

    #[test]
    fn renumber_chapters_duplicates() {
        let items = vec![
            ContentItem::Chapter {
                title: "Chapter 1".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Chapter 2".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Chapter 2".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Chapter 4".to_string(),
                subtitle: None,
            },
        ];

        let result = renumber_chapters(items);

        assert_chapter_title(&result[0], "Chapter 1");
        assert_chapter_title(&result[1], "Chapter 2");
        assert_chapter_title(&result[2], "Chapter 3");
        assert_chapter_title(&result[3], "Chapter 4");
    }

    #[test]
    fn renumber_chapters_skips_prologue() {
        let items = vec![
            ContentItem::Chapter {
                title: "Prologue".to_string(),
                subtitle: Some("The Start".to_string()),
            },
            ContentItem::Chapter {
                title: "Chapter 5".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Chapter 10".to_string(),
                subtitle: None,
            },
        ];

        let result = renumber_chapters(items);

        assert_chapter_title(&result[0], "Prologue");
        assert_chapter_title(&result[1], "Chapter 1");
        assert_chapter_title(&result[2], "Chapter 2");
    }

    #[test]
    fn renumber_chapters_skips_epilogue() {
        let items = vec![
            ContentItem::Chapter {
                title: "Chapter 3".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Chapter 7".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Epilogue".to_string(),
                subtitle: None,
            },
        ];

        let result = renumber_chapters(items);

        assert_chapter_title(&result[0], "Chapter 1");
        assert_chapter_title(&result[1], "Chapter 2");
        assert_chapter_title(&result[2], "Epilogue");
    }

    #[test]
    fn renumber_chapters_mixed_with_non_chapter_items() {
        let items = vec![
            ContentItem::Chapter {
                title: "Chapter 5".to_string(),
                subtitle: None,
            },
            ContentItem::Paragraph("Some text".to_string()),
            ContentItem::BlankLine,
            ContentItem::Chapter {
                title: "Chapter 10".to_string(),
                subtitle: None,
            },
        ];

        let result = renumber_chapters(items);

        assert_chapter_title(&result[0], "Chapter 1");
        assert!(matches!(result[1], ContentItem::Paragraph(_)));
        assert!(matches!(result[2], ContentItem::BlankLine));
        assert_chapter_title(&result[3], "Chapter 2");
    }

    #[test]
    fn renumber_chapters_preserves_subtitles() {
        let items = vec![
            ContentItem::Chapter {
                title: "Chapter 5".to_string(),
                subtitle: Some("The Beginning".to_string()),
            },
            ContentItem::Chapter {
                title: "Chapter 10".to_string(),
                subtitle: Some("The Middle".to_string()),
            },
        ];

        let result = renumber_chapters(items);

        match &result[0] {
            ContentItem::Chapter { title, subtitle } => {
                assert_eq!(title, "Chapter 1");
                assert_eq!(subtitle.as_deref(), Some("The Beginning"));
            }
            _ => panic!("Expected Chapter"),
        }

        match &result[1] {
            ContentItem::Chapter { title, subtitle } => {
                assert_eq!(title, "Chapter 2");
                assert_eq!(subtitle.as_deref(), Some("The Middle"));
            }
            _ => panic!("Expected Chapter"),
        }
    }

    #[test]
    fn renumber_chapters_romanian_prefix() {
        let items = vec![
            ContentItem::Chapter {
                title: "Capitolul 3".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Capitolul 7".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Capitolul 15".to_string(),
                subtitle: None,
            },
        ];

        let result = renumber_chapters(items);

        assert_chapter_title(&result[0], "Capitolul 1");
        assert_chapter_title(&result[1], "Capitolul 2");
        assert_chapter_title(&result[2], "Capitolul 3");
    }

    // ==========================================
    // Multi-Series Renumbering Tests (TDD)
    // ==========================================

    #[test]
    fn levenshtein_distance_identical() {
        assert_eq!(levenshtein_distance("hello", "hello"), 0);
    }

    #[test]
    fn levenshtein_distance_one_char_diff() {
        assert_eq!(levenshtein_distance("hello", "hallo"), 1);
    }

    #[test]
    fn levenshtein_distance_suffix_added() {
        // "Capitol" vs "Capitolul" - 2 chars added
        assert_eq!(levenshtein_distance("capitol", "capitolul"), 2);
    }

    #[test]
    fn levenshtein_distance_completely_different() {
        assert!(levenshtein_distance("chapter", "epilog") > 2);
    }

    #[test]
    fn prefixes_match_exact() {
        assert!(prefixes_match("Chapter", "Chapter"));
    }

    #[test]
    fn prefixes_match_case_insensitive() {
        assert!(prefixes_match("Chapter", "chapter"));
        assert!(prefixes_match("CAPITOLUL", "capitolul"));
    }

    #[test]
    fn prefixes_match_typo_tolerance() {
        // "Capitol" and "Capitolul" should match (distance 2)
        assert!(prefixes_match("Capitol", "Capitolul"));
    }

    #[test]
    fn prefixes_match_different_series() {
        // "Capitolul" and "Epilog" should NOT match
        assert!(!prefixes_match("Capitolul", "Epilog"));
        assert!(!prefixes_match("Chapter", "Part"));
    }

    #[test]
    fn renumber_chapters_multiple_series() {
        // Different prefixes should have separate counters
        let items = vec![
            ContentItem::Chapter {
                title: "Capitolul 1".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Capitolul 5".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Epilog 1".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Epilog 2".to_string(),
                subtitle: None,
            },
        ];

        let result = renumber_chapters(items);

        // Capitolul series: 1, 2
        assert_chapter_title(&result[0], "Capitolul 1");
        assert_chapter_title(&result[1], "Capitolul 2");
        // Epilog series: 1, 2 (separate counter!)
        assert_chapter_title(&result[2], "Epilog 1");
        assert_chapter_title(&result[3], "Epilog 2");
    }

    #[test]
    fn renumber_chapters_fuzzy_prefix_match() {
        // Typos in prefix should be treated as same series
        let items = vec![
            ContentItem::Chapter {
                title: "Capitol 1".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Capitolul 5".to_string(), // Typo fixed mid-book
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Capitolul 10".to_string(),
                subtitle: None,
            },
        ];

        let result = renumber_chapters(items);

        // All should be in same series, using first prefix encountered
        assert_chapter_title(&result[0], "Capitol 1");
        assert_chapter_title(&result[1], "Capitol 2"); // Uses "Capitol" from first chapter
        assert_chapter_title(&result[2], "Capitol 3");
    }

    #[test]
    fn renumber_chapters_interleaved_series() {
        // Series can be interleaved in document
        let items = vec![
            ContentItem::Chapter {
                title: "Chapter 1".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Part 1".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Chapter 5".to_string(),
                subtitle: None,
            },
            ContentItem::Chapter {
                title: "Part 3".to_string(),
                subtitle: None,
            },
        ];

        let result = renumber_chapters(items);

        assert_chapter_title(&result[0], "Chapter 1");
        assert_chapter_title(&result[1], "Part 1");
        assert_chapter_title(&result[2], "Chapter 2");
        assert_chapter_title(&result[3], "Part 2");
    }

    #[test]
    fn full_transform_multiple_series() {
        let input = r#"## Capitolul 1 - Inceput

Some text.

## Capitolul 5 - Mijloc

More text.

## Epilog 1 - Final

End text."#;

        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Capitolul series renumbered 1, 2
        assert!(result.contains("# Capitolul 1"));
        assert!(result.contains("# Capitolul 2"));
        // Epilog series stays at 1 (separate counter)
        assert!(result.contains("# Epilog 1"));
        // Should NOT have Epilog become Capitolul 3
        assert!(!result.contains("# Capitolul 3"));
    }

    #[test]
    fn full_transform_renumbers_chapters() {
        let input = r#"## Prologue - The Start

First paragraph.

## Chapter 3 - Beginning

Some text here.

## Chapter 7 - Middle

More text.

## Epilogue"#;

        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        assert!(result.contains("# Prologue"));
        assert!(result.contains("# Chapter 1")); // Was Chapter 3
        assert!(result.contains("# Chapter 2")); // Was Chapter 7
        assert!(result.contains("# Epilogue"));

        assert!(result.contains("<p class=\"subtitle\">The Start</p>"));
        assert!(result.contains("<p class=\"subtitle\">Beginning</p>"));
        assert!(result.contains("<p class=\"subtitle\">Middle</p>"));
    }

    // ==========================================
    // Original Tests
    // ==========================================

    #[test]
    fn transforms_chapter_heading_with_number() {
        let input = "## Chapter 1 The Beginning";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        assert!(result.contains("# Chapter 1"));
        assert!(result.contains("<p class=\"subtitle\">The Beginning</p>"));
    }

    #[test]
    fn transforms_chapter_heading_with_dash() {
        let input = "## Chapter - The Beginning";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        assert!(result.contains("# Chapter"));
        assert!(result.contains("<p class=\"subtitle\">The Beginning</p>"));
    }

    #[test]
    fn no_scene_break_with_short_prose() {
        // Short paragraphs (< 20 lines each) should NOT get scene breaks
        let input = "First paragraph\n\nSecond paragraph";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // With chunky threshold, short prose does NOT get scene breaks
        assert!(!result.contains("<div class='scene-break'></div>"));
    }

    #[test]
    fn escaped_hash_marker_from_google_docs_inserts_scene_break() {
        let input = "First paragraph\n\\#\nSecond paragraph";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        assert_eq!(result.matches("<div class='scene-break'></div>").count(), 1);
        assert!(!result.contains("\\#"));
    }

    #[test]
    fn escaped_hash_marker_with_content_inserts_custom_scene_break() {
        let input = "First paragraph\n\\#***#\nSecond paragraph";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        assert!(result.contains("<div class='scene-break custom-scene-break'>***</div>"));
        assert!(!result.contains("<div class='scene-break'></div>"));
        assert!(!result.contains("\\#***#"));
    }

    #[test]
    fn custom_scene_break_content_preserves_unicode_and_escapes_html() {
        let input = "First paragraph\n#❧ <>&#\nSecond paragraph";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        assert!(
            result.contains("<div class='scene-break custom-scene-break'>❧ &lt;&gt;&amp;</div>")
        );
    }

    #[test]
    fn raw_hash_marker_is_preserved_as_markdown() {
        let input = "# Chapter 1\n\n#\n\nA # sign appears here.";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        assert!(result.contains("# Chapter 1"));
        assert!(result.contains("\n#\n"));
        assert!(result.contains("A # sign appears here."));
        assert!(!result.contains("<div class='scene-break'></div>"));
    }

    #[test]
    fn normalizes_line_endings() {
        let input = "Line 1\r\nLine 2\r\nLine 3";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        assert!(!result.contains("\r\n"));
        assert!(result.contains("Line 1"));
    }

    #[test]
    fn handles_empty_subtitle() {
        let input = "## Chapter 1 -";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        assert_eq!(result.trim(), "# Chapter 1");
    }

    #[test]
    fn ignores_paragraph_like_subtitle() {
        let input = "## Chapter 1 This is a sentence.";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Should not create subtitle because it contains a period, but should convert to H1
        assert!(!result.contains("<p class=\"subtitle\">"));
        assert!(result.contains("# Chapter 1 This is a sentence."));
    }

    #[test]
    fn does_not_break_chapter_numbers() {
        let input = "## Chapter 15";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Should not create subtitle for plain chapter numbers
        assert!(!result.contains("<p class=\"subtitle\">"));
        // Chapter 15 becomes Chapter 1 due to sequential renumbering
        assert!(result.contains("# Chapter 1"));
    }

    #[test]
    fn removes_scene_break_after_h1_header() {
        let input = "# Chapter 1\n\nSome text";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Should NOT have scene break after H1
        assert!(!result.contains("# Chapter 1\n<div class='scene-break'></div>"));
        // H1 should still be present
        assert!(result.contains("# Chapter 1"));
    }

    #[test]
    fn removes_scene_break_before_h1_header() {
        let input = "Some text\n\n# Chapter 1";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Should NOT have scene break before H1
        assert!(!result.contains("<div class='scene-break'></div>\n# Chapter 1"));
    }

    #[test]
    fn removes_scene_break_after_h2_header() {
        let input = "## Section\n\nSome text";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Should NOT have scene break after header (H2 converted to H1)
        assert!(!result.contains("# Section\n<div class='scene-break'></div>"));
        // Should have the header as H1
        assert!(result.contains("# Section"));
    }

    #[test]
    fn removes_scene_break_before_h2_header() {
        let input = "Some text\n\n## Section";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Should NOT have scene break before header (H2 converted to H1)
        assert!(!result.contains("<div class='scene-break'></div>\n# Section"));
        // Should have the header as H1
        assert!(result.contains("# Section"));
    }

    #[test]
    fn removes_scene_break_after_h3_header() {
        let input = "### Subsection\n\nSome text";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Should NOT have scene break after H3
        assert!(!result.contains("### Subsection\n<div class='scene-break'></div>"));
    }

    #[test]
    fn removes_scene_break_before_h3_header() {
        let input = "Some text\n\n### Subsection";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Should NOT have scene break before H3
        assert!(!result.contains("<div class='scene-break'></div>\n### Subsection"));
    }

    #[test]
    fn removes_scene_break_after_subtitle() {
        let input = "## Chapter 1 - The Beginning\n\nSome text";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Should NOT have scene break after subtitle
        assert!(
            !result.contains(
                "<p class=\"subtitle\">The Beginning</p>\n<div class='scene-break'></div>"
            )
        );
    }

    #[test]
    fn removes_scene_break_before_subtitle() {
        let input = "Some text\n\n## Chapter 1 - The Beginning";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Should NOT have scene break before subtitle (converted to H1 + subtitle)
        assert!(!result.contains("<div class='scene-break'></div>\n# Chapter 1"));
    }

    #[test]
    fn short_paragraphs_do_not_get_scene_breaks() {
        // Short paragraphs should NOT get scene breaks (chunky threshold applies)
        let input = "First paragraph\n\nSecond paragraph";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // With chunky threshold, short prose does NOT get scene breaks
        assert!(!result.contains("<div class='scene-break'></div>"));
    }

    #[test]
    fn no_scene_break_before_italics() {
        let input = "Normal prose here.\n\n*Italicized line.*";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Should NOT have scene break before italics
        assert!(!result.contains("<div class='scene-break'></div>"));
    }

    #[test]
    fn no_scene_break_after_italics() {
        let input = "*Italicized line.*\n\nNormal prose here.";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Should NOT have scene break after italics
        assert!(!result.contains("<div class='scene-break'></div>"));
    }

    #[test]
    fn no_scene_breaks_in_poetry() {
        let input = "*First line of poem.*\n\n*Second line of poem.*\n\n*Third line of poem.*";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Should NOT have any scene breaks (all lines are italicized)
        assert!(!result.contains("<div class='scene-break'></div>"));
    }

    #[test]
    fn mixed_prose_and_italics_no_scene_breaks_for_short_content() {
        // Short paragraphs do not get scene breaks (chunky threshold applies)
        let input = "Normal paragraph one.\n\nNormal paragraph two.\n\n*Italic line.*\n\nNormal paragraph three.";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Content is preserved
        assert!(result.contains("Normal paragraph one."));
        assert!(result.contains("Normal paragraph two."));

        // No scene breaks because paragraphs are short (< 20 lines each)
        let scene_break_count = result.matches("<div class='scene-break'></div>").count();
        assert_eq!(scene_break_count, 0);
    }

    // ==========================================
    // Escaped Dash Handling Tests (TDD)
    // ==========================================

    #[test]
    fn extract_prefix_cleans_escaped_dashes() {
        // The backslash should be removed during prefix extraction
        let result = extract_prefix_with_number("Capitolul 13 \\");
        assert_eq!(result, Some("Capitolul 13".to_string()));
    }

    #[test]
    fn extract_prefix_cleans_escaped_endash() {
        let result = extract_prefix_with_number("Capitolul 13 \\–");
        assert_eq!(result, Some("Capitolul 13".to_string()));
    }

    #[test]
    fn extract_prefix_cleans_escaped_emdash() {
        let result = extract_prefix_with_number("Capitolul 13 \\—");
        assert_eq!(result, Some("Capitolul 13".to_string()));
    }

    #[test]
    fn full_transform_handles_escaped_dashes() {
        let input =
            "## Capitolul 13 \\- Bianca\n\nSome text.\n\n## Capitolul 21 \\- Eliza\n\nMore text.";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Should have clean, sequential chapter numbers
        assert!(result.contains("# Capitolul 1"));
        assert!(result.contains("# Capitolul 2"));
        // No backslashes in output
        assert!(!result.contains("\\"));
    }

    // ==========================================
    // Chunky Paragraph Threshold Tests (TDD)
    // ==========================================

    #[test]
    fn no_scene_break_with_short_paragraphs() {
        // 5 lines before, 5 lines after - should NOT have scene break
        let input =
            "Line 1\nLine 2\nLine 3\nLine 4\nLine 5\n\nLine 6\nLine 7\nLine 8\nLine 9\nLine 10";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(&input).unwrap();
        assert!(!result.contains("<div class='scene-break'></div>"));
    }

    #[test]
    fn scene_break_with_chunky_paragraphs() {
        // 20+ lines before, 20+ lines after - SHOULD have scene break
        let lines_before: Vec<String> = (1..=25).map(|i| format!("Before line {}", i)).collect();
        let lines_after: Vec<String> = (1..=25).map(|i| format!("After line {}", i)).collect();
        let input = format!("{}\n\n{}", lines_before.join("\n"), lines_after.join("\n"));
        let transformer = MarkdownTransformer;
        let result = transformer.transform(&input).unwrap();
        assert!(result.contains("<div class='scene-break'></div>"));
    }

    #[test]
    fn no_scene_break_when_only_before_is_chunky() {
        // 25 lines before, 5 lines after - should NOT have scene break
        let lines_before: Vec<String> = (1..=25).map(|i| format!("Before line {}", i)).collect();
        let lines_after: Vec<String> = (1..=5).map(|i| format!("After line {}", i)).collect();
        let input = format!("{}\n\n{}", lines_before.join("\n"), lines_after.join("\n"));
        let transformer = MarkdownTransformer;
        let result = transformer.transform(&input).unwrap();
        assert!(!result.contains("<div class='scene-break'></div>"));
    }

    #[test]
    fn no_scene_break_when_only_after_is_chunky() {
        // 5 lines before, 25 lines after - should NOT have scene break
        let lines_before: Vec<String> = (1..=5).map(|i| format!("Before line {}", i)).collect();
        let lines_after: Vec<String> = (1..=25).map(|i| format!("After line {}", i)).collect();
        let input = format!("{}\n\n{}", lines_before.join("\n"), lines_after.join("\n"));
        let transformer = MarkdownTransformer;
        let result = transformer.transform(&input).unwrap();
        assert!(!result.contains("<div class='scene-break'></div>"));
    }

    // ==========================================
    // Dedication Page Tests (TDD)
    // ==========================================

    #[test]
    fn detects_italic_h3_as_dedication() {
        let input = "### *For my family*";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Should have hidden H1 for Pandoc section split
        assert!(result.contains("# {.dedication-page .unnumbered .unlisted}"));
        assert!(result.contains("<div class=\"dedication\">"));
        assert!(result.contains("<em>For my family</em>"));
    }

    #[test]
    fn regular_h3_not_treated_as_dedication() {
        let input = "### Regular Section";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        assert!(result.contains("### Regular Section"));
        assert!(!result.contains("dedication"));
    }

    #[test]
    fn partial_italic_h3_not_treated_as_dedication() {
        let input = "### Some *italic* word";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        assert!(!result.contains("dedication"));
    }

    #[test]
    fn dedication_preserves_content() {
        // Test dedication with content that might have internal structure
        let input = "### *To those who dream*";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        // Should have the hidden H1 marker and the dedication div
        assert!(result.contains("# {.dedication-page .unnumbered .unlisted}"));
        assert!(result.contains("<div class=\"dedication\">"));
        assert!(result.contains("To those who dream"));
    }

    #[test]
    fn consecutive_dedication_h3_lines_merge_into_single_page() {
        let input = "### *Pentru acele inimi cititoare.*\n\n### *Si, apropo, altceva.*";
        let transformer = MarkdownTransformer;
        let result = transformer.transform(input).unwrap();

        let page_count = result
            .matches("# {.dedication-page .unnumbered .unlisted}")
            .count();
        assert_eq!(
            page_count, 1,
            "should have exactly one dedication page, got:\n{result}"
        );
        assert!(result.contains(
            "<em>Pentru acele inimi cititoare.</em></p>\n<p><em>Si, apropo, altceva.</em>"
        ));
    }

    #[test]
    fn generate_copyright_page_returns_none_when_no_file() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();

        let metadata = BookMetadata {
            title: "Test".to_string(),
            author: "Author".to_string(),
            ..Default::default()
        };

        let result = transformer
            .generate_copyright_page(book_folder, &metadata, None)
            .unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn generate_copyright_page_includes_author_and_year() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();

        // Create copyright.txt
        fs::write(book_folder.join("copyright.txt"), "All rights reserved.").unwrap();

        let metadata = BookMetadata {
            title: "Test Book".to_string(),
            author: "Jane Doe".to_string(),
            ..Default::default()
        };

        let result = transformer
            .generate_copyright_page(book_folder, &metadata, None)
            .unwrap();
        assert!(result.is_some());
        let page = result.unwrap();

        // Should contain author and year
        assert!(page.contains("Jane Doe"));
        let current_year = chrono::Utc::now().year();
        assert!(page.contains(&current_year.to_string()));
        assert!(page.contains("All rights reserved."));
    }

    #[test]
    fn generate_copyright_page_uses_div_for_disclaimer_wrapper() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();

        fs::write(book_folder.join("copyright.txt"), "Line one.\n\nLine two.").unwrap();

        let metadata = BookMetadata {
            title: "Test Book".to_string(),
            author: "Jane Doe".to_string(),
            ..Default::default()
        };

        let page = transformer
            .generate_copyright_page(book_folder, &metadata, None)
            .unwrap()
            .unwrap();

        assert!(page.contains("<div class=\"copyright-disclaimer\">"));
        assert!(!page.contains("<p class=\"copyright-disclaimer\">"));
    }

    #[test]
    fn generate_copyright_page_does_not_add_thematic_break() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();

        fs::write(book_folder.join("copyright.txt"), "Line one.").unwrap();

        let metadata = BookMetadata {
            title: "Test Book".to_string(),
            author: "Jane Doe".to_string(),
            ..Default::default()
        };

        let page = transformer
            .generate_copyright_page(book_folder, &metadata, None)
            .unwrap()
            .unwrap();

        assert!(!page.contains("\n---\n"));
    }

    #[test]
    fn generate_copyright_page_includes_isbn_when_present() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();

        // Create copyright.txt
        fs::write(book_folder.join("copyright.txt"), "All rights reserved.").unwrap();

        // Create metadata with identifier
        let metadata = BookMetadata {
            title: "Test Book".to_string(),
            author: "Jane Doe".to_string(),
            identifier: Some(vec![Identifier {
                scheme: Some("ISBN-13".to_string()),
                text: Some("978-0-123456-78-9".to_string()),
            }]),
            ..Default::default()
        };

        let result = transformer
            .generate_copyright_page(book_folder, &metadata, None)
            .unwrap();
        assert!(result.is_some());
        let page = result.unwrap();

        // Should contain ISBN
        assert!(page.contains("ISBN-13: 978-0-123456-78-9"));
    }

    #[test]
    fn generate_copyright_page_excludes_isbn_when_not_present() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();

        // Create copyright.txt
        fs::write(book_folder.join("copyright.txt"), "All rights reserved.").unwrap();

        // Create metadata without identifier
        let metadata = BookMetadata {
            title: "Test Book".to_string(),
            author: "Jane Doe".to_string(),
            identifier: None,
            ..Default::default()
        };

        let result = transformer
            .generate_copyright_page(book_folder, &metadata, None)
            .unwrap();
        assert!(result.is_some());
        let page = result.unwrap();

        // Should NOT contain ISBN
        assert!(!page.contains("copyright-isbn"));
    }

    #[test]
    fn generate_copyright_page_includes_revision_when_provided() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();

        fs::write(book_folder.join("copyright.txt"), "All rights reserved.").unwrap();

        let metadata = BookMetadata {
            title: "Test Book".to_string(),
            author: "Jane Doe".to_string(),
            identifier: Some(vec![Identifier {
                scheme: Some("ISBN-13".to_string()),
                text: Some("978-0-123456-78-9".to_string()),
            }]),
            ..Default::default()
        };

        let revision = BookRevisionInfo {
            short_hash: "abc123".to_string(),
            commit_date: "2026-03-04".to_string(),
        };

        let result = transformer
            .generate_copyright_page(book_folder, &metadata, Some(&revision))
            .unwrap();
        assert!(result.is_some());
        let page = result.unwrap();

        assert!(page.contains("ISBN-13: 978-0-123456-78-9"));
        assert!(page.contains("IrieBook revision: abc123 (2026-03-04)"));
    }

    #[test]
    fn generate_copyright_page_includes_pdf_only_bnr_cip_box_when_configured() {
        let transformer = MarkdownTransformer;
        let copyright_config = CopyrightRenderingConfig::BibliotecaNationalaRomaniei {
            author_heading: "Doe, Jane".to_string(),
            title: "Example Book".to_string(),
            title_suffix: " / Jane Doe. - Oradea : Celestium, 2026".to_string(),
            isbn: "978-0-00-000000-2".to_string(),
            catalog_number: "821.0".to_string(),
        };

        let page = transformer
            .generate_pdf_only_copyright_block(&copyright_config)
            .unwrap();

        assert!(page.contains("```{=latex}"));
        assert!(page.contains("Descrierea CIP a Bibliotecii Naționale a României"));
        assert!(page.contains("Doe, Jane"));
        assert!(page.contains("Example Book"));
        assert!(page.contains("/ Jane Doe. - Oradea : Celestium, 2026"));
        assert!(page.contains("ISBN 978-0-00-000000-2"));
        assert!(page.contains("821.0"));
        assert!(page.contains(r"\par\vfill"));
        assert!(page.contains(r"\fontsize{11.2}{13.4}"));
        assert!(page.contains(
            "Responsabilitatea pentru conținut și tehnoredactare aparține exclusiv autorului."
        ));
    }

    #[test]
    fn generate_pdf_only_bnr_cip_box_places_catalog_number_directly_under_isbn() {
        let transformer = MarkdownTransformer;
        let copyright_config = CopyrightRenderingConfig::BibliotecaNationalaRomaniei {
            author_heading: "Doe, Jane".to_string(),
            title: "Example Book".to_string(),
            title_suffix: " / Jane Doe. - Oradea : Celestium, 2026".to_string(),
            isbn: "978-0-00-000000-2".to_string(),
            catalog_number: "821.0".to_string(),
        };

        let page = transformer
            .generate_pdf_only_copyright_block(&copyright_config)
            .unwrap();

        let isbn_line = r"{\fontsize{11.2}{13.4}\selectfont ISBN 978-0-00-000000-2\par}";
        let catalog_line = r"{\fontsize{11.2}{13.4}\selectfont 821.0\par}";
        assert!(
            page.contains(&format!("{isbn_line}\n{catalog_line}")),
            "catalog number should follow the ISBN line directly at the same indent, without extra vertical space:\n{page}"
        );
    }

    #[test]
    fn generate_copyright_page_skips_bnr_box_when_required_bnr_fields_are_blank() {
        let transformer = MarkdownTransformer;
        let copyright_config = CopyrightRenderingConfig::BibliotecaNationalaRomaniei {
            author_heading: String::new(),
            title: String::new(),
            title_suffix: String::new(),
            isbn: String::new(),
            catalog_number: String::new(),
        };

        let page = transformer.generate_pdf_only_copyright_block(&copyright_config);

        assert!(page.is_none());
    }

    #[test]
    fn generate_previous_books_page_creates_default_template() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();
        let previous_books = vec![SeriesBook {
            title: "Primul volum".to_string(),
            roman_position: "I".to_string(),
            ..Default::default()
        }];

        let page = transformer
            .generate_previous_books_page(book_folder, labels_for("ro"), &previous_books)
            .map(rendered)
            .unwrap();

        assert!(book_folder.join(PREVIOUS_BOOKS_TEMPLATE_FILE).exists());
        assert!(page.contains("Cartea anterioară"));
        assert!(page.contains("<span class=\"previous-book-number\">I.</span>"));
        assert!(page.contains("<span class=\"previous-book-title\"><em>Primul volum</em></span>"));
        assert!(!page.contains("- I."));
    }

    #[test]
    fn generate_previous_books_page_uses_english_default_template_for_english_metadata() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();
        let previous_books = vec![
            SeriesBook {
                title: "First volume".to_string(),
                roman_position: "I".to_string(),
                ..Default::default()
            },
            SeriesBook {
                title: "Second volume".to_string(),
                roman_position: "II".to_string(),
                ..Default::default()
            },
        ];

        let page = transformer
            .generate_previous_books_page(book_folder, labels_for("en-US"), &previous_books)
            .map(rendered)
            .unwrap();

        assert!(page.contains("Previous books"));
        assert!(!page.contains("Cărțile anterioare"));
    }

    #[test]
    fn generate_previous_books_page_repeats_books_block_from_template() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();
        let template =
            "## Previous volumes\n\n{{#books}}\n{{roman}}. {{title}} de {{author}}\n{{/books}}";
        fs::write(book_folder.join(PREVIOUS_BOOKS_TEMPLATE_FILE), template).unwrap();
        let previous_books = vec![
            SeriesBook {
                title: "Primul volum".to_string(),
                author: "Jane Doe".to_string(),
                roman_position: "I".to_string(),
                ..Default::default()
            },
            SeriesBook {
                title: "Al doilea volum".to_string(),
                author: "Jane Doe".to_string(),
                roman_position: "II".to_string(),
                ..Default::default()
            },
        ];

        let page = transformer
            .generate_previous_books_page(book_folder, labels_for("fr"), &previous_books)
            .map(rendered)
            .unwrap();

        assert_eq!(
            fs::read_to_string(book_folder.join(PREVIOUS_BOOKS_TEMPLATE_FILE)).unwrap(),
            template
        );
        assert!(page.contains("## Previous volumes"));
        assert!(page.contains("II. Al doilea volum de Jane Doe"));
        assert!(!page.contains("Cărțile anterioare"));
    }

    #[test]
    fn generated_default_updates_headings_when_language_changes() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();
        let previous_books = vec![SeriesBook {
            title: "Primul volum".to_string(),
            roman_position: "I".to_string(),
            ..Default::default()
        }];

        let ro = rendered(
            transformer
                .generate_previous_books_page(book_folder, labels_for("ro"), &previous_books)
                .unwrap(),
        );
        let en = rendered(
            transformer
                .generate_previous_books_page(book_folder, labels_for("en"), &previous_books)
                .unwrap(),
        );

        assert!(ro.contains("Cartea anterioară"));
        assert!(en.contains("Previous book"));
        assert!(!en.contains("Cartea anterioară"));
        assert_eq!(
            fs::read_to_string(book_folder.join(PREVIOUS_BOOKS_TEMPLATE_FILE)).unwrap(),
            DEFAULT_PREVIOUS_BOOKS_TEMPLATE
        );
    }

    #[test]
    fn generated_default_skips_for_generic_instead_of_rendering_stale_headings() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();
        let previous_books = vec![SeriesBook {
            title: "Primul volum".to_string(),
            roman_position: "I".to_string(),
            ..Default::default()
        }];

        let _ = rendered(
            transformer
                .generate_previous_books_page(book_folder, labels_for("ro"), &previous_books)
                .unwrap(),
        );
        let generic = transformer
            .generate_previous_books_page(book_folder, labels_for("fr"), &previous_books)
            .unwrap();

        assert_eq!(generic, PreviousBooksOutcome::SkippedNoLabels);
    }

    #[test]
    fn legacy_generated_default_updates_headings_when_language_changes() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();
        fs::write(
            book_folder.join(PREVIOUS_BOOKS_TEMPLATE_FILE),
            legacy_generated_template("ro"),
        )
        .unwrap();
        let previous_books = vec![SeriesBook {
            title: "Primul volum".to_string(),
            roman_position: "I".to_string(),
            ..Default::default()
        }];

        let page = rendered(
            transformer
                .generate_previous_books_page(book_folder, labels_for("en"), &previous_books)
                .unwrap(),
        );

        assert!(page.contains("Previous book"));
        assert!(!page.contains("Cartea anterioară"));
    }

    #[test]
    fn custom_heading_in_default_structure_is_not_classified_as_generated() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();
        let template = DEFAULT_PREVIOUS_BOOKS_TEMPLATE
            .replace("{{previous_books_heading_singular}}", "My Books")
            .replace("{{previous_books_heading_plural}}", "My Books");
        fs::write(book_folder.join(PREVIOUS_BOOKS_TEMPLATE_FILE), template).unwrap();
        let previous_books = vec![SeriesBook {
            title: "Primul volum".to_string(),
            roman_position: "I".to_string(),
            ..Default::default()
        }];

        let tested = rendered(
            transformer
                .generate_previous_books_page(book_folder, labels_for("en"), &previous_books)
                .unwrap(),
        );
        let generic = rendered(
            transformer
                .generate_previous_books_page(book_folder, labels_for("fr"), &previous_books)
                .unwrap(),
        );

        assert!(tested.contains("My Books"));
        assert!(generic.contains("My Books"));
    }

    #[test]
    fn legacy_generated_default_skips_for_generic() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();
        fs::write(
            book_folder.join(PREVIOUS_BOOKS_TEMPLATE_FILE),
            legacy_generated_template("ro"),
        )
        .unwrap();
        let previous_books = vec![SeriesBook {
            title: "Primul volum".to_string(),
            roman_position: "I".to_string(),
            ..Default::default()
        }];

        let outcome = transformer
            .generate_previous_books_page(book_folder, labels_for("fr"), &previous_books)
            .unwrap();

        assert_eq!(outcome, PreviousBooksOutcome::SkippedNoLabels);
    }

    #[test]
    fn generic_with_previous_books_and_no_template_skips() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();
        let previous_books = vec![SeriesBook {
            title: "Primul volum".to_string(),
            roman_position: "I".to_string(),
            ..Default::default()
        }];

        let result = transformer
            .generate_previous_books_page(book_folder, labels_for("fr"), &previous_books)
            .unwrap();

        assert_eq!(result, PreviousBooksOutcome::SkippedNoLabels);
        assert!(!book_folder.join(PREVIOUS_BOOKS_TEMPLATE_FILE).exists());
    }

    #[test]
    fn generic_custom_template_renders_heading_placeholders_empty() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();
        fs::write(
            book_folder.join(PREVIOUS_BOOKS_TEMPLATE_FILE),
            "{{#single_previous_book}}\n# {{previous_books_heading_singular}}\n{{/single_previous_book}}\n{{#books}}\n{{title}}\n{{/books}}",
        )
        .unwrap();
        let previous_books = vec![SeriesBook {
            title: "Primul volum".to_string(),
            roman_position: "I".to_string(),
            ..Default::default()
        }];

        let page = transformer
            .generate_previous_books_page(book_folder, labels_for("fr"), &previous_books)
            .map(rendered)
            .unwrap();

        assert!(page.contains("# \n"));
        assert!(page.contains("Primul volum"));
        assert!(!page.contains("Previous book"));
        assert!(!page.contains("Cartea anterioară"));
    }

    #[test]
    fn generate_previous_books_page_renders_template_plural_branch_for_multiple_books() {
        let transformer = MarkdownTransformer;
        let temp_dir = TempDir::new().unwrap();
        let book_folder = temp_dir.path();
        fs::write(
            book_folder.join(PREVIOUS_BOOKS_TEMPLATE_FILE),
            "{{#single_previous_book}}\n# One previous book\n{{/single_previous_book}}\n{{#multiple_previous_books}}\n# Many previous books\n{{/multiple_previous_books}}\n\n{{#books}}\n{{roman}}. {{title}}\n{{/books}}",
        )
        .unwrap();
        let previous_books = vec![
            SeriesBook {
                title: "Primul volum".to_string(),
                roman_position: "I".to_string(),
                ..Default::default()
            },
            SeriesBook {
                title: "Al doilea volum".to_string(),
                roman_position: "II".to_string(),
                ..Default::default()
            },
        ];

        let page = transformer
            .generate_previous_books_page(book_folder, labels_for("en"), &previous_books)
            .map(rendered)
            .unwrap();

        assert!(page.contains("# Many previous books"));
        assert!(!page.contains("# One previous book"));
        assert!(page.contains("II. Al doilea volum"));
    }
}

#[cfg(test)]
#[path = "markdown_style_tests.rs"]
mod style_tests;

#[cfg(test)]
#[path = "content_image_placement_tests.rs"]
mod content_image_placement_tests;
