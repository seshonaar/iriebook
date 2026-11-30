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
    assert_ne!(
        CompanionApplyRequestFailureCode::EditionMismatch,
        CompanionApplyRequestFailureCode::SourceIdentityMismatch
    );
}

#[test]
fn owner_scope_is_one_rule() {
    let owner = EditionId::new();
    let scope = CompanionOwnerScope {
        owner,
        store: owner,
        title_target: owner,
        blurb_target: owner,
    };
    scope.verify().unwrap();

    for scope in [
        CompanionOwnerScope {
            owner: EditionId::from_uuid(uuid::Uuid::nil()),
            ..scope
        },
        CompanionOwnerScope {
            store: EditionId::new(),
            ..scope
        },
        CompanionOwnerScope {
            title_target: EditionId::new(),
            ..scope
        },
        CompanionOwnerScope {
            blurb_target: EditionId::new(),
            ..scope
        },
    ] {
        assert_eq!(
            scope.verify(),
            Err(CompanionOwnerScopeError::EditionMismatch)
        );
    }
}
