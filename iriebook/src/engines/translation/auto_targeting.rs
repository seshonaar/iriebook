//! Which chapters a book-wide auto-translation run may touch.
//!
//! This is deliberately a pure policy over facts the caller has already observed. It does
//! not read files, call providers, or accept anything. Its one job is to keep a book-wide
//! run from silently replacing work a person wrote or edited.
//!
//! The default is conservative: existing text is preserved unless the operator explicitly
//! opts into overwriting it. Completed generation attempts are reused, and an unknown
//! provider outcome is never auto-acknowledged or retried here.

use crate::utilities::editorial::AcceptanceState;

/// What the newest durable generation attempt says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoOperationState {
    None,
    /// Every batch completed and the assembled chapter is available.
    Completed,
    /// A run can resume without a new plan.
    Resumable,
    /// Needs acknowledgement, a new attempt, or repair before it can be safely used.
    Blocked,
}

/// The facts one chapter contributes to the decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoChapterFact {
    pub retired: bool,
    pub acceptance: AcceptanceState,
    pub source_empty: bool,
    pub has_text: bool,
    /// True only when a completed attempt's assembled text equals the saved chapter text.
    pub completed_matches_text: bool,
    pub operation: AutoOperationState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoChapterAction {
    SkipRetired,
    SkipCurrent,
    SkipEmpty,
    SkipExisting,
    /// The generated text is already in the chapter; only append acceptance.
    AcceptCompleted,
    /// Apply the completed attempt, then accept it.
    ApplyCompleted,
    /// Finish the existing resumable attempt, then apply and accept it.
    Resume,
    /// Plan a new attempt, then run, apply, and accept it.
    Plan,
    /// The attempt has an unresolved outcome or a state that needs a human decision.
    Blocked,
}

impl AutoChapterAction {
    pub fn is_candidate(self) -> bool {
        matches!(
            self,
            Self::AcceptCompleted | Self::ApplyCompleted | Self::Resume | Self::Plan
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SkipRetired => "skip_retired",
            Self::SkipCurrent => "skip_current",
            Self::SkipEmpty => "skip_empty",
            Self::SkipExisting => "skip_existing",
            Self::AcceptCompleted => "accept_completed",
            Self::ApplyCompleted => "apply_completed",
            Self::Resume => "resume",
            Self::Plan => "plan",
            Self::Blocked => "blocked",
        }
    }
}

/// One decision for one chapter.
///
/// `include_existing` is the operator's explicit opt-in to replace saved chapter text that is
/// not just a completed, matching generation result. `redo_current` is the narrower, explicit
/// request to draft one named chapter again even though it is already accepted: a replacement
/// still has to be reviewed, so acceptance is not carried over. `reuse_attempts` controls
/// whether a cached completed or resumable attempt may satisfy the request; a fresh single-
/// chapter draft refuses that reuse and plans against the current connection instead.
pub fn chapter_action(
    fact: &AutoChapterFact,
    include_existing: bool,
    redo_current: bool,
    reuse_attempts: bool,
) -> AutoChapterAction {
    if fact.retired {
        return AutoChapterAction::SkipRetired;
    }
    if fact.acceptance == AcceptanceState::Current {
        if redo_current && include_existing && !fact.source_empty {
            return AutoChapterAction::Plan;
        }
        return AutoChapterAction::SkipCurrent;
    }
    // The operator asked to preserve chapters edited after acceptance. This gate is
    // explicit and comes before completed-output reuse, so an edited chapter is never
    // silently made current by a yolo pass.
    if fact.acceptance == AcceptanceState::Edited && !include_existing {
        return AutoChapterAction::SkipExisting;
    }
    // An unresolved attempt is only a stop point when the run was actually going to
    // touch this chapter. Preserved text is left alone; it must not turn an unrelated
    // billing-uncertain chapter into a book-wide blocker.
    if fact.operation == AutoOperationState::Blocked {
        if fact.has_text && !include_existing {
            return AutoChapterAction::SkipExisting;
        }
        return AutoChapterAction::Blocked;
    }

    if reuse_attempts {
        // A completed attempt is evidence, not a suggestion to overwrite something newer. When
        // its assembled text is already the saved chapter, acceptance is the only remaining step.
        if fact.operation == AutoOperationState::Completed {
            if fact.completed_matches_text {
                return AutoChapterAction::AcceptCompleted;
            }
            if !fact.has_text || include_existing {
                return AutoChapterAction::ApplyCompleted;
            }
            return AutoChapterAction::SkipExisting;
        }

        // An empty source can never produce a new translation. A completed attempt may still be
        // the only usable text for a chapter whose source was later emptied, so that case is
        // handled above.
        if fact.source_empty {
            return AutoChapterAction::SkipEmpty;
        }

        if fact.operation == AutoOperationState::Resumable {
            if !fact.has_text || include_existing {
                return AutoChapterAction::Resume;
            }
            return AutoChapterAction::SkipExisting;
        }
    } else if fact.source_empty {
        return AutoChapterAction::SkipEmpty;
    }

    if fact.has_text && !include_existing {
        return AutoChapterAction::SkipExisting;
    }
    AutoChapterAction::Plan
}

#[cfg(test)]
#[path = "auto_targeting_tests.rs"]
mod tests;
