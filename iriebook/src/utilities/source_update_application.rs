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

/// Where the edit's exact target occurs in the working text. Application and presentation
/// both read this one resolution; neither searches the text on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetLocation {
    ExactlyOnce { start: usize, end: usize },
    Absent,
    Ambiguous,
}

pub fn locate(edit: &SourceUpdateEdit, working: &str) -> TargetLocation {
    if edit.target.trim().is_empty() {
        return TargetLocation::Absent;
    }
    let Some(start) = working.find(&edit.target) else {
        return TargetLocation::Absent;
    };
    if working.rfind(&edit.target) != Some(start) {
        return TargetLocation::Ambiguous;
    }
    TargetLocation::ExactlyOnce {
        start,
        end: start + edit.target.len(),
    }
}

/// Apply one edit to the current working text. The target must occur exactly once.
pub fn apply(edit: &SourceUpdateEdit, working: &str) -> ApplicationOutcome {
    if edit.target.trim().is_empty() {
        return ApplicationOutcome::InvalidEdit;
    }
    let (start, end) = match locate(edit, working) {
        TargetLocation::ExactlyOnce { start, end } => (start, end),
        TargetLocation::Absent => {
            return ApplicationOutcome::NotApplicable {
                problem: TargetProblem::Absent,
            };
        }
        TargetLocation::Ambiguous => {
            return ApplicationOutcome::NotApplicable {
                problem: TargetProblem::Ambiguous,
            };
        }
    };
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
