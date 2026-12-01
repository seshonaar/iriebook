//! Quote validation logic
//!
//! Validates straight source quotes before conversion:
//! - paired single-quoted dialogue is accepted under the balancing policy;
//! - apostrophes remain apostrophes;
//! - double quotes must be paired, including already-typographic curly marks;
//! - generic `Preserve` leaves single quotes untouched and does not balance them.
//!
//! The all-issue scan lives in `quote_diagnostics`; publication and the editor preflight
//! consume the same rules.

use crate::engines::traits::ValidatorEngine;
use crate::engines::validation::quote_diagnostics::{QuoteIssue, QuoteIssueFamily, diagnose};
use crate::utilities::error::{IrieBookError, QuoteOccurrence};
use crate::utilities::publication_language::QuoteValidationPolicy;
use crate::utilities::types::{Column, LineNumber, QuoteCount};
use anyhow::Result;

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
    let issues = diagnose(content);

    if policy == QuoteValidationPolicy::BalanceSingleDialogue {
        let single: Vec<_> = issues
            .iter()
            .filter(|issue| issue.family == QuoteIssueFamily::Single)
            .collect();
        if let Some(last) = single.last() {
            return Err(IrieBookError::UnbalancedSingleQuotes {
                count: QuoteCount(single.len()),
                last_occurrence: occurrence(last),
            });
        }
    }

    let double: Vec<_> = issues
        .iter()
        .filter(|issue| issue.family == QuoteIssueFamily::Double)
        .collect();
    if let Some(last) = double.last() {
        return Err(IrieBookError::UnbalancedQuotes {
            count: QuoteCount(double.len()),
            last_occurrence: occurrence(last),
        });
    }

    Ok(())
}

fn occurrence(issue: &QuoteIssue) -> QuoteOccurrence {
    QuoteOccurrence {
        line_number: LineNumber(issue.line),
        column: Column(issue.column),
        context: issue.context.clone(),
        char_found: issue.mark,
    }
}

#[cfg(test)]
#[path = "validator_tests.rs"]
mod tests;
