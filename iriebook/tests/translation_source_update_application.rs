//! M5.6: exact target application for reviewed source-update edits.

use iriebook::utilities::{
    chapter_operations::OperationId,
    source_evolution::SourceChangeId,
    source_update_application::{
        ApplicationOutcome, ProofFailure, TargetProblem, apply, edit_proves,
    },
    source_update_proposal::{SourceUpdateAction, SourceUpdateEdit},
};

fn edit(action: SourceUpdateAction, target: &str, replacement: Option<&str>) -> SourceUpdateEdit {
    let change = SourceChangeId::try_from("a".repeat(64)).unwrap();
    SourceUpdateEdit {
        id: SourceUpdateEdit::id_for(OperationId::new(), &change),
        change,
        action,
        target: target.to_owned(),
        replacement: replacement.map(str::to_owned),
        rationale: None,
    }
}

#[test]
fn a_unique_target_is_replaced_exactly_once() {
    let outcome = apply(
        &edit(SourceUpdateAction::Replace, "old", Some("new")),
        "one old two new? no, only one.",
    );
    assert_eq!(
        outcome,
        ApplicationOutcome::Applied {
            text: "one new two new? no, only one.".into()
        }
    );
}

#[test]
fn ambiguous_and_absent_targets_are_not_applied() {
    assert_eq!(
        apply(
            &edit(SourceUpdateAction::Replace, "old", Some("new")),
            "old and old"
        ),
        ApplicationOutcome::NotApplicable {
            problem: TargetProblem::Ambiguous
        }
    );
    assert_eq!(
        apply(
            &edit(SourceUpdateAction::Replace, "missing", Some("new")),
            "old"
        ),
        ApplicationOutcome::NotApplicable {
            problem: TargetProblem::Absent
        }
    );
}

#[test]
fn insertions_and_deletions_use_the_anchor_without_removing_it() {
    assert_eq!(
        apply(
            &edit(SourceUpdateAction::InsertBefore, "target", Some("before ")),
            "target."
        ),
        ApplicationOutcome::Applied {
            text: "before target.".into()
        }
    );
    assert_eq!(
        apply(
            &edit(SourceUpdateAction::InsertAfter, "target", Some(" after")),
            "target."
        ),
        ApplicationOutcome::Applied {
            text: "target after.".into()
        }
    );
    assert_eq!(
        apply(
            &edit(SourceUpdateAction::Delete, "target", None),
            "keep target gone"
        ),
        ApplicationOutcome::Applied {
            text: "keep  gone".into()
        }
    );
}

#[test]
fn missing_replacement_is_invalid_not_silently_deleted() {
    assert_eq!(
        apply(&edit(SourceUpdateAction::Replace, "target", None), "target"),
        ApplicationOutcome::InvalidEdit
    );
}

#[test]
fn proof_checks_the_inverse_contract_of_application() {
    let replace = edit(SourceUpdateAction::Replace, "old", Some("new"));
    assert!(edit_proves(&replace, "new text").is_ok());
    assert_eq!(
        edit_proves(&replace, "old still here"),
        Err(ProofFailure::TargetStillPresent)
    );
    assert_eq!(
        edit_proves(&replace, "neither target nor replacement"),
        Err(ProofFailure::ReplacementMissing)
    );

    let insert = edit(SourceUpdateAction::InsertBefore, "target", Some("before "));
    assert!(edit_proves(&insert, "before target").is_ok());
    assert_eq!(
        edit_proves(&insert, "missing anchor"),
        Err(ProofFailure::AnchorMissingOrAmbiguous)
    );
    assert_eq!(
        edit_proves(&insert, "target"),
        Err(ProofFailure::ReplacementMissing)
    );

    let delete = edit(SourceUpdateAction::Delete, "target", None);
    assert!(edit_proves(&delete, "gone").is_ok());
    assert_eq!(
        edit_proves(&delete, "target remains"),
        Err(ProofFailure::TargetStillPresent)
    );
}

#[test]
fn proof_failures_have_stable_display_text() {
    assert_eq!(
        ProofFailure::TargetStillPresent.to_string(),
        "the old target is still present"
    );
    assert_eq!(
        ProofFailure::AnchorMissingOrAmbiguous.to_string(),
        "the insertion anchor is missing or ambiguous"
    );
    assert_eq!(
        ProofFailure::ReplacementMissing.to_string(),
        "the replacement text is absent"
    );
}
