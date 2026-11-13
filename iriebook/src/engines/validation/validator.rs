//! Quote validation logic
//!
//! Validates straight source quotes before conversion:
//! - paired single-quoted dialogue is accepted under the balancing policy;
//! - apostrophes remain apostrophes;
//! - double quotes must still be balanced;
//! - generic `Preserve` leaves single quotes untouched and does not balance them.

use crate::engines::quote_scan::scan_single_quotes;
use crate::engines::traits::ValidatorEngine;
use crate::utilities::error::{IrieBookError, QuoteOccurrence};
use crate::utilities::publication_language::QuoteValidationPolicy;
use crate::utilities::types::{Column, LineNumber, QuoteCount};
use anyhow::Result;

const CONTEXT_CHARS: usize = 20;

/// Concrete implementation of the ValidatorEngine trait.
pub struct Validator;

impl ValidatorEngine for Validator {
    fn validate(&self, content: &str, policy: QuoteValidationPolicy) -> Result<(), IrieBookError> {
        validate_impl(content, policy)
    }
}

/// Validate quotes in the content with an explicit narrow policy.
pub fn validate(content: &str, policy: QuoteValidationPolicy) -> Result<(), IrieBookError> {
    Validator.validate(content, policy)
}

fn validate_impl(content: &str, policy: QuoteValidationPolicy) -> Result<(), IrieBookError> {
    if policy == QuoteValidationPolicy::BalanceSingleDialogue {
        let scan = scan_single_quotes(content);
        if !scan.unmatched.is_empty() {
            let last_index = *scan
                .unmatched
                .last()
                .expect("checked non-empty unmatched quotes");
            return Err(IrieBookError::UnbalancedSingleQuotes {
                count: QuoteCount(scan.unmatched.len()),
                last_occurrence: occurrence_at(content, last_index),
            });
        }
    }

    let double_quote_count = count_double_quotes(content);
    if !double_quote_count.0.is_multiple_of(2) {
        let last_occurrence = find_last_double_quote(content)?;
        return Err(IrieBookError::UnbalancedQuotes {
            count: double_quote_count,
            last_occurrence,
        });
    }

    Ok(())
}

fn count_double_quotes(content: &str) -> QuoteCount {
    QuoteCount(content.chars().filter(|&ch| ch == '"').count())
}

fn find_last_double_quote(content: &str) -> Result<QuoteOccurrence, IrieBookError> {
    let mut last_occurrence = None;
    let mut line_number = LineNumber(1);
    let mut column = Column(1);

    for ch in content.chars() {
        match ch {
            '"' => {
                let context = extract_context(content, line_number, column);
                last_occurrence = Some(QuoteOccurrence {
                    line_number,
                    column,
                    context,
                    char_found: '"',
                });
                column.0 += 1;
            }
            '\n' => {
                line_number.0 += 1;
                column = Column(1);
            }
            _ => {
                column.0 += 1;
            }
        }
    }

    match last_occurrence {
        Some(occurrence) => Ok(occurrence),
        None => Err(IrieBookError::OutputPathError {
            input: "no quotes found".to_string(),
        }),
    }
}

fn occurrence_at(content: &str, char_index: usize) -> QuoteOccurrence {
    let mut line_number = LineNumber(1);
    let mut column = Column(1);

    for (index, ch) in content.chars().enumerate() {
        if index == char_index {
            return QuoteOccurrence {
                line_number,
                column,
                context: extract_context(content, line_number, column),
                char_found: '\'',
            };
        }
        if ch == '\n' {
            line_number.0 += 1;
            column = Column(1);
        } else {
            column.0 += 1;
        }
    }

    QuoteOccurrence {
        line_number,
        column,
        context: "(context unavailable)".to_string(),
        char_found: '\'',
    }
}

/// Extract context around a position in the content.
fn extract_context(content: &str, line_number: LineNumber, column: Column) -> String {
    let lines: Vec<&str> = content.lines().collect();
    let line_index = line_number.0.saturating_sub(1);

    match lines.get(line_index) {
        Some(line) => {
            let char_index = column.0.saturating_sub(1);
            let chars: Vec<char> = line.chars().collect();
            let start = char_index.saturating_sub(CONTEXT_CHARS);
            let end = (char_index + CONTEXT_CHARS + 1).min(chars.len());
            let context_chars: String = chars[start..end].iter().collect();
            let prefix = if start > 0 { "..." } else { "" };
            let suffix = if end < chars.len() { "..." } else { "" };
            format!("{}{}{}", prefix, context_chars, suffix)
        }
        None => String::from("(context unavailable)"),
    }
}

#[cfg(test)]
#[path = "validator_tests.rs"]
mod tests;
