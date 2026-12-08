//! All-issue quote diagnostics shared by publication validation and the editor preflight.
//!
//! The publication validator needs a single error, but the editor needs every problem it can
//! point at. This module owns the scan once so the two surfaces cannot drift: double quotes are
//! paired by direction (for curly marks) or by local context (for straight marks), and straight
//! single-quote dialogue reuses the neutral `quote_scan` classifier.

use crate::engines::quote_scan::{SingleQuoteRole, scan_single_quotes};

/// Which quote family produced an issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteIssueFamily {
    Single,
    Double,
}

/// Whether the unmatched mark was acting as an opening or closing quote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteIssueRole {
    Opening,
    Closing,
}

/// One quote mark that has no pair in the scanned text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuoteIssue {
    /// Byte offset of the quote mark.
    pub start: usize,
    /// Byte offset immediately after the quote mark.
    pub end: usize,
    /// One-based line number.
    pub line: usize,
    /// One-based character column.
    pub column: usize,
    pub mark: char,
    pub family: QuoteIssueFamily,
    pub role: QuoteIssueRole,
    /// Trimmed line excerpt around the quote, shortened for presentation.
    pub context: String,
    /// Character offset of the quote mark inside `context`.
    pub context_mark_offset: usize,
}

/// Scan all quote marks and return every unpaired issue in text order.
pub fn diagnose(content: &str) -> Vec<QuoteIssue> {
    let mut issues = single_quote_issues(content);
    issues.extend(double_quote_issues(content));
    issues.sort_by_key(|issue| (issue.start, issue.end));
    issues
}

fn single_quote_issues(content: &str) -> Vec<QuoteIssue> {
    let scan = scan_single_quotes(content);
    if scan.unmatched.is_empty() {
        return Vec::new();
    }

    let starts: Vec<usize> = content.char_indices().map(|(start, _)| start).collect();
    scan.unmatched
        .iter()
        .filter_map(|&index| {
            let start = *starts.get(index)?;
            let token = scan.tokens.iter().find(|token| token.index == index)?;
            let role = match token.role {
                SingleQuoteRole::Opening => QuoteIssueRole::Opening,
                SingleQuoteRole::Closing => QuoteIssueRole::Closing,
                SingleQuoteRole::Apostrophe => return None,
            };
            Some(issue_at(
                content,
                start,
                '\'',
                QuoteIssueFamily::Single,
                role,
            ))
        })
        .collect()
}

fn double_quote_issues(content: &str) -> Vec<QuoteIssue> {
    let chars: Vec<(usize, char)> = content.char_indices().collect();
    let mut open: Vec<(usize, char)> = Vec::new();
    let mut issues = Vec::new();

    for (index, &(start, mark)) in chars.iter().enumerate() {
        match mark {
            '"' => {
                let previous = index.checked_sub(1).map(|position| chars[position].1);
                let next = chars.get(index + 1).map(|(_, character)| *character);
                match classify_straight(previous, next) {
                    StraightRole::Opening => open.push((start, mark)),
                    StraightRole::Closing => {
                        if open.pop().is_none() {
                            issues.push(issue_at(
                                content,
                                start,
                                mark,
                                QuoteIssueFamily::Double,
                                QuoteIssueRole::Closing,
                            ));
                        }
                    }
                    StraightRole::Ambiguous => {
                        if open.pop().is_none() {
                            open.push((start, mark));
                        }
                    }
                }
            }
            '„' | '«' => open.push((start, mark)),
            '“' => {
                // German and Romanian use the low opening mark with the high closing mark.
                // An English opening mark is still valid when it is not closing a low pair.
                if open
                    .last()
                    .is_some_and(|(_, opening)| matches!(opening, '„' | '«'))
                {
                    open.pop();
                } else {
                    open.push((start, mark));
                }
            }
            '”' | '»' => {
                let unmatched = open.pop().is_none();
                if unmatched {
                    issues.push(issue_at(
                        content,
                        start,
                        mark,
                        QuoteIssueFamily::Double,
                        QuoteIssueRole::Closing,
                    ));
                }
            }
            _ => {}
        }
    }

    for (start, mark) in open {
        issues.push(issue_at(
            content,
            start,
            mark,
            QuoteIssueFamily::Double,
            QuoteIssueRole::Opening,
        ));
    }

    issues
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StraightRole {
    Opening,
    Closing,
    Ambiguous,
}

fn classify_straight(previous: Option<char>, next: Option<char>) -> StraightRole {
    let opening = previous.is_none_or(|character| {
        character.is_whitespace()
            || matches!(character, '(' | '[' | '{' | '—' | '–' | '-' | '*' | '_')
    }) && next.is_some_and(|character| !character.is_whitespace());
    let closing = previous.is_some_and(|character| !character.is_whitespace())
        && next.is_none_or(|character| {
            character.is_whitespace()
                || matches!(
                    character,
                    '.' | ','
                        | ';'
                        | ':'
                        | '!'
                        | '?'
                        | ')'
                        | ']'
                        | '}'
                        | '—'
                        | '–'
                        | '-'
                        | '*'
                        | '_'
                )
        });

    match (opening, closing) {
        (true, false) => StraightRole::Opening,
        (false, true) => StraightRole::Closing,
        _ => StraightRole::Ambiguous,
    }
}

fn issue_at(
    content: &str,
    start: usize,
    mark: char,
    family: QuoteIssueFamily,
    role: QuoteIssueRole,
) -> QuoteIssue {
    let (line, column) = line_column(content, start);
    let (context, context_mark_offset) = line_context(content, start);
    QuoteIssue {
        start,
        end: start + mark.len_utf8(),
        line,
        column,
        mark,
        family,
        role,
        context,
        context_mark_offset,
    }
}

fn line_column(content: &str, start: usize) -> (usize, usize) {
    let mut line = 1;
    let mut column = 1;
    for character in content[..start.min(content.len())].chars() {
        if character == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (line, column)
}

fn line_context(content: &str, start: usize) -> (String, usize) {
    let start = start.min(content.len());
    let line_start = content[..start]
        .rfind('\n')
        .map_or(0, |position| position + 1);
    let line_end = content[start..]
        .find('\n')
        .map_or(content.len(), |position| start + position);
    let raw_line = &content[line_start..line_end];
    let leading = raw_line
        .chars()
        .take_while(|character| character.is_whitespace())
        .count();
    let column = content[line_start..start].chars().count();
    let line = raw_line.trim();
    let characters: Vec<char> = line.chars().collect();
    let mark_index = column.saturating_sub(leading).min(characters.len());

    if characters.len() <= 160 {
        return (line.to_string(), mark_index);
    }

    let from = mark_index.saturating_sub(70);
    let to = (mark_index + 90).min(characters.len());
    let snippet: String = characters[from..to].iter().collect();
    // The leading ellipsis is one character, so the mark shifts by one.
    (format!("…{snippet}…"), mark_index - from + 1)
}

#[cfg(test)]
#[path = "quote_diagnostics_tests.rs"]
mod tests;
