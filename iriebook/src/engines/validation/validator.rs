//! Quote validation logic
//!
//! Validates straight source quotes before conversion:
//! - paired single-quoted dialogue is accepted under the balancing policy;
//! - apostrophes remain apostrophes;
//! - double quotes must be paired, including already-typographic curly marks;
//! - generic `Preserve` leaves single quotes untouched and does not balance them.
//!
//! The all-issue scan lives in `quote_diagnostics`; publication and the editor preflight
//! consume the same rules. `findings` exposes every issue the policy refuses, so a build
//! result can list them all while `validate` still reports the single error it needs.

use crate::engines::traits::ValidatorEngine;
use crate::engines::validation::quote_diagnostics::{
    QuoteIssue, QuoteIssueFamily, QuoteIssueRole, diagnose,
};
use crate::utilities::error::{IrieBookError, QuoteOccurrence};
use crate::utilities::publication_findings::{
    ValidationFinding, ValidationFindingKind, ValidationFindingRole,
};
use crate::utilities::publication_language::QuoteValidationPolicy;
use crate::utilities::types::{Column, LineNumber, QuoteCount};
use anyhow::Result;

/// Concrete implementation of the ValidatorEngine trait.
pub struct Validator;

impl ValidatorEngine for Validator {
    fn validate(&self, content: &str, policy: QuoteValidationPolicy) -> Result<(), IrieBookError> {
        validate_impl(content, policy)
    }

    fn findings(&self, content: &str, policy: QuoteValidationPolicy) -> Vec<ValidationFinding> {
        findings(content, policy)
    }
}

/// Validate quotes in the content with an explicit narrow policy.
pub fn validate(content: &str, policy: QuoteValidationPolicy) -> Result<(), IrieBookError> {
    Validator.validate(content, policy)
}

/// Every issue the policy refuses, in text order.
///
/// This is the same rule `validate` applies. A build surface can list all of them
/// without re-scanning or reinterpreting the policy.
pub fn findings(content: &str, policy: QuoteValidationPolicy) -> Vec<ValidationFinding> {
    diagnose(content)
        .into_iter()
        .filter(|issue| {
            issue.family == QuoteIssueFamily::Double
                || policy == QuoteValidationPolicy::BalanceSingleDialogue
        })
        .map(finding)
        .collect()
}

fn validate_impl(content: &str, policy: QuoteValidationPolicy) -> Result<(), IrieBookError> {
    let findings = findings(content, policy);

    let single: Vec<_> = findings
        .iter()
        .filter(|finding| finding.kind == ValidationFindingKind::UnmatchedSingleQuote)
        .collect();
    if let Some(last) = single.last() {
        return Err(IrieBookError::UnbalancedSingleQuotes {
            count: QuoteCount(single.len()),
            last_occurrence: occurrence(last),
        });
    }

    let double: Vec<_> = findings
        .iter()
        .filter(|finding| finding.kind == ValidationFindingKind::UnmatchedDoubleQuote)
        .collect();
    if let Some(last) = double.last() {
        return Err(IrieBookError::UnbalancedQuotes {
            count: QuoteCount(double.len()),
            last_occurrence: occurrence(last),
        });
    }

    Ok(())
}

fn finding(issue: QuoteIssue) -> ValidationFinding {
    ValidationFinding {
        kind: match issue.family {
            QuoteIssueFamily::Single => ValidationFindingKind::UnmatchedSingleQuote,
            QuoteIssueFamily::Double => ValidationFindingKind::UnmatchedDoubleQuote,
        },
        role: match issue.role {
            QuoteIssueRole::Opening => ValidationFindingRole::Opening,
            QuoteIssueRole::Closing => ValidationFindingRole::Closing,
        },
        line: issue.line,
        column: issue.column,
        context: issue.context,
        context_mark_offset: issue.context_mark_offset,
        mark: issue.mark,
    }
}

fn occurrence(finding: &ValidationFinding) -> QuoteOccurrence {
    QuoteOccurrence {
        line_number: LineNumber(finding.line),
        column: Column(finding.column),
        context: finding.context.clone(),
        char_found: finding.mark,
    }
}

#[cfg(test)]
#[path = "validator_tests.rs"]
mod tests;
