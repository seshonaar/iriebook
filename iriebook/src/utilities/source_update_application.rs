//! Exact application of one reviewed source-update edit to the current working text.
//!
//! The engine resolves the model's target quote against the current text, never against
//! the assessed snapshot or the accepted baseline. A target that is absent or occurs more
//! than once is not applied. The edit's replacement already passed durable proposal
//! validation.

use super::source_update_proposal::{SourceUpdateAction, SourceUpdateEdit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetProblem {
    Absent,
    Ambiguous,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplicationOutcome {
    Applied {
        text: String,
    },
    NotApplicable {
        problem: TargetProblem,
    },
    /// The proposal was not valid for application (for example a missing replacement).
    InvalidEdit,
}

/// Apply one edit to the current working text. The target must occur exactly once.
pub fn apply(edit: &SourceUpdateEdit, working: &str) -> ApplicationOutcome {
    if edit.target.trim().is_empty() {
        return ApplicationOutcome::InvalidEdit;
    }
    let Some(start) = working.find(&edit.target) else {
        return ApplicationOutcome::NotApplicable {
            problem: TargetProblem::Absent,
        };
    };
    if working.rfind(&edit.target) != Some(start) {
        return ApplicationOutcome::NotApplicable {
            problem: TargetProblem::Ambiguous,
        };
    }
    let end = start + edit.target.len();
    let text = match edit.action {
        SourceUpdateAction::Delete => format!("{}{}", &working[..start], &working[end..]),
        SourceUpdateAction::Replace => {
            let Some(replacement) = edit.replacement.as_deref() else {
                return ApplicationOutcome::InvalidEdit;
            };
            format!("{}{}{}", &working[..start], replacement, &working[end..])
        }
        SourceUpdateAction::InsertBefore => {
            let Some(replacement) = edit.replacement.as_deref() else {
                return ApplicationOutcome::InvalidEdit;
            };
            format!("{}{}{}", &working[..start], replacement, &working[start..])
        }
        SourceUpdateAction::InsertAfter => {
            let Some(replacement) = edit.replacement.as_deref() else {
                return ApplicationOutcome::InvalidEdit;
            };
            format!("{}{}{}", &working[..end], replacement, &working[end..])
        }
    };
    ApplicationOutcome::Applied { text }
}
