use super::*;

fn fact() -> AutoChapterFact {
    AutoChapterFact {
        retired: false,
        acceptance: AcceptanceState::NotAccepted,
        source_empty: false,
        has_text: false,
        completed_matches_text: false,
        operation: AutoOperationState::None,
    }
}

#[test]
fn retired_chapters_are_never_candidates() {
    let mut f = fact();
    f.retired = true;
    assert_eq!(
        chapter_action(&f, true, false, true),
        AutoChapterAction::SkipRetired
    );
}

#[test]
fn current_acceptance_is_never_a_candidate() {
    let mut f = fact();
    f.acceptance = AcceptanceState::Current;
    f.has_text = true;
    assert_eq!(
        chapter_action(&f, true, false, true),
        AutoChapterAction::SkipCurrent
    );
}

#[test]
fn a_named_accepted_chapter_is_planned_again_only_when_explicitly_redone() {
    let mut f = fact();
    f.acceptance = crate::utilities::editorial::AcceptanceState::Current;
    f.has_text = true;
    assert_eq!(
        chapter_action(&f, true, false, true),
        AutoChapterAction::SkipCurrent
    );
    assert_eq!(
        chapter_action(&f, true, true, true),
        AutoChapterAction::Plan
    );
    assert_eq!(
        chapter_action(&f, false, true, true),
        AutoChapterAction::SkipCurrent
    );
}

#[test]
fn an_empty_unaccepted_chapter_is_planned() {
    assert_eq!(
        chapter_action(&fact(), false, false, true),
        AutoChapterAction::Plan
    );
}

#[test]
fn an_empty_source_is_skipped_before_planning() {
    let mut f = fact();
    f.source_empty = true;
    assert_eq!(
        chapter_action(&f, false, false, true),
        AutoChapterAction::SkipEmpty
    );
}

#[test]
fn a_completed_matching_attempt_only_needs_acceptance() {
    let mut f = fact();
    f.operation = AutoOperationState::Completed;
    f.has_text = true;
    f.completed_matches_text = true;
    assert_eq!(
        chapter_action(&f, false, false, true),
        AutoChapterAction::AcceptCompleted
    );
}

#[test]
fn a_completed_attempt_without_applied_text_is_applied() {
    let mut f = fact();
    f.operation = AutoOperationState::Completed;
    assert_eq!(
        chapter_action(&f, false, false, true),
        AutoChapterAction::ApplyCompleted
    );
}

#[test]
fn a_completed_attempt_does_not_replace_existing_text_by_default() {
    let mut f = fact();
    f.operation = AutoOperationState::Completed;
    f.has_text = true;
    f.completed_matches_text = false;
    assert_eq!(
        chapter_action(&f, false, false, true),
        AutoChapterAction::SkipExisting
    );
}

#[test]
fn explicit_overwrite_allows_a_completed_attempt_to_replace_existing_text() {
    let mut f = fact();
    f.operation = AutoOperationState::Completed;
    f.has_text = true;
    f.completed_matches_text = false;
    assert_eq!(
        chapter_action(&f, true, false, true),
        AutoChapterAction::ApplyCompleted
    );
}

#[test]
fn a_completed_attempt_can_supply_text_when_the_source_is_now_empty() {
    let mut f = fact();
    f.operation = AutoOperationState::Completed;
    f.source_empty = true;
    assert_eq!(
        chapter_action(&f, false, false, true),
        AutoChapterAction::ApplyCompleted
    );
}

#[test]
fn a_resumable_attempt_is_preferred_over_planning() {
    let mut f = fact();
    f.operation = AutoOperationState::Resumable;
    assert_eq!(
        chapter_action(&f, false, false, true),
        AutoChapterAction::Resume
    );
}

#[test]
fn a_resumable_attempt_does_not_replace_existing_text_by_default() {
    let mut f = fact();
    f.operation = AutoOperationState::Resumable;
    f.has_text = true;
    assert_eq!(
        chapter_action(&f, false, false, true),
        AutoChapterAction::SkipExisting
    );
    assert_eq!(
        chapter_action(&f, true, false, true),
        AutoChapterAction::Resume
    );
}

#[test]
fn an_unknown_outcome_blocks_an_empty_chapter() {
    let mut f = fact();
    f.operation = AutoOperationState::Blocked;
    assert_eq!(
        chapter_action(&f, false, false, true),
        AutoChapterAction::Blocked
    );
    assert_eq!(
        chapter_action(&f, true, false, true),
        AutoChapterAction::Blocked
    );
}

#[test]
fn a_blocked_attempt_does_not_override_preserved_existing_text() {
    let mut f = fact();
    f.operation = AutoOperationState::Blocked;
    f.has_text = true;
    assert_eq!(
        chapter_action(&f, false, false, true),
        AutoChapterAction::SkipExisting
    );
    assert_eq!(
        chapter_action(&f, true, false, true),
        AutoChapterAction::Blocked
    );
}

#[test]
fn existing_text_is_preserved_unless_overwrite_is_explicit() {
    let mut f = fact();
    f.has_text = true;
    assert_eq!(
        chapter_action(&f, false, false, true),
        AutoChapterAction::SkipExisting
    );
    assert_eq!(
        chapter_action(&f, true, false, true),
        AutoChapterAction::Plan
    );
}

#[test]
fn an_edited_acceptance_is_preserved_by_default() {
    let mut f = fact();
    f.acceptance = AcceptanceState::Edited;
    f.has_text = true;
    f.operation = AutoOperationState::Completed;
    f.completed_matches_text = true;
    assert_eq!(
        chapter_action(&f, false, false, true),
        AutoChapterAction::SkipExisting
    );
    assert_eq!(
        chapter_action(&f, true, false, true),
        AutoChapterAction::AcceptCompleted
    );
}

#[test]
fn a_fresh_draft_ignores_cached_completed_and_resumable_attempts() {
    for operation in [AutoOperationState::Completed, AutoOperationState::Resumable] {
        let mut f = fact();
        f.operation = operation;
        f.has_text = true;
        f.completed_matches_text = true;
        assert_eq!(
            chapter_action(&f, true, true, false),
            AutoChapterAction::Plan,
            "{operation:?} must not be reused by a fresh draft"
        );
    }
}

#[test]
fn a_fresh_draft_still_respects_blocked_outcomes_and_empty_sources() {
    let mut blocked = fact();
    blocked.operation = AutoOperationState::Blocked;
    assert_eq!(
        chapter_action(&blocked, true, true, false),
        AutoChapterAction::Blocked
    );
    let mut empty = fact();
    empty.source_empty = true;
    assert_eq!(
        chapter_action(&empty, true, true, false),
        AutoChapterAction::SkipEmpty
    );
}

#[test]
fn candidate_actions_are_exactly_the_ones_that_change_chapters() {
    for action in [
        AutoChapterAction::AcceptCompleted,
        AutoChapterAction::ApplyCompleted,
        AutoChapterAction::Resume,
        AutoChapterAction::Plan,
    ] {
        assert!(action.is_candidate(), "{action:?}");
    }
    for action in [
        AutoChapterAction::SkipRetired,
        AutoChapterAction::SkipCurrent,
        AutoChapterAction::SkipEmpty,
        AutoChapterAction::SkipExisting,
        AutoChapterAction::Blocked,
    ] {
        assert!(!action.is_candidate(), "{action:?}");
    }
}
