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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProofFailure {
    TargetStillPresent,
    AnchorMissingOrAmbiguous,
    ReplacementMissing,
}

impl std::fmt::Display for ProofFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TargetStillPresent => formatter.write_str("the old target is still present"),
            Self::AnchorMissingOrAmbiguous => {
                formatter.write_str("the insertion anchor is missing or ambiguous")
            }
            Self::ReplacementMissing => formatter.write_str("the replacement text is absent"),
        }
    }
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

/// The inverse contract of [`apply`], used when coverage advancement revalidates an
/// applied resolution. Pre-conditions live in `apply` (a unique target and a valid
/// replacement); post-conditions are what this function checks on the current working text.
/// Replace requires the old target gone and the replacement present; delete requires the
/// target gone; insertion requires the anchor still unique and the inserted text present.
pub fn edit_proves(
    edit: &SourceUpdateEdit,
    working: &str,
) -> std::result::Result<(), ProofFailure> {
    match edit.action {
        SourceUpdateAction::Delete => {
            if working.contains(&edit.target) {
                Err(ProofFailure::TargetStillPresent)
            } else {
                Ok(())
            }
        }
        SourceUpdateAction::Replace => {
            if working.contains(&edit.target) {
                return Err(ProofFailure::TargetStillPresent);
            }
            let Some(replacement) = edit.replacement.as_deref() else {
                return Err(ProofFailure::ReplacementMissing);
            };
            if replacement.trim().is_empty() || !working.contains(replacement) {
                Err(ProofFailure::ReplacementMissing)
            } else {
                Ok(())
            }
        }
        SourceUpdateAction::InsertBefore | SourceUpdateAction::InsertAfter => {
            let unique = working.find(&edit.target).is_some()
                && working.find(&edit.target) == working.rfind(&edit.target);
            if !unique {
                return Err(ProofFailure::AnchorMissingOrAmbiguous);
            }
            let Some(replacement) = edit.replacement.as_deref() else {
                return Err(ProofFailure::ReplacementMissing);
            };
            if replacement.trim().is_empty() || !working.contains(replacement) {
                Err(ProofFailure::ReplacementMissing)
            } else {
                Ok(())
            }
        }
    }
}
