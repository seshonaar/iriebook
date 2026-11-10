use super::*;

#[test]
fn apply_request_failure_codes_are_distinct() {
    assert_ne!(
        CompanionApplyRequestFailureCode::MissingConfirmation,
        CompanionApplyRequestFailureCode::IntentNotApplicable
    );
    assert_ne!(
        CompanionApplyRequestFailureCode::IntentNotApplicable,
        CompanionApplyRequestFailureCode::EditionMismatch
    );
}
