use super::*;
use crate::utilities::publication_language::{LanguageSelection, LanguageSupport};
use uuid::Uuid;

fn attempt(state: AttemptState) -> EbookPublicationAttempt {
    let now = Utc::now();
    EbookPublicationAttempt {
        id: EbookPublicationAttemptId::new(),
        edition_id: EditionId::new(),
        instance_key: "/workspace/book#edition".into(),
        request: PublicationOptions::default(),
        state,
        confirmation: None,
        readiness: Some(AttemptReadiness {
            fingerprint: ReadinessFingerprint::from_hex("a"),
            requires_confirmation: false,
        }),
        readiness_unavailable: None,
        created_at: now,
        updated_at: now,
    }
}

fn attempt_with_warning(state: AttemptState) -> EbookPublicationAttempt {
    let mut attempt = attempt(state);
    attempt.readiness = Some(AttemptReadiness {
        fingerprint: ReadinessFingerprint::from_hex("a"),
        requires_confirmation: true,
    });
    attempt
}

fn confirmation(attempt: &EbookPublicationAttempt, fingerprint: &str) -> ReadinessConfirmation {
    ReadinessConfirmation {
        attempt: attempt.id,
        fingerprint: ReadinessFingerprint::from_hex(fingerprint),
        confirmed_at: Utc::now(),
    }
}

fn readiness(facts: Vec<ReadinessFactCode>, fingerprint: &str) -> PublicationReadiness {
    PublicationReadiness {
        edition_id: Uuid::new_v4().to_string(),
        source_id: Uuid::new_v4().to_string(),
        language: PublicationLanguageSummary {
            language: "en".into(),
            support: LanguageSupport::Tested,
            selection: LanguageSelection::Metadata,
            mismatch: None,
            invalid_metadata_language: None,
        },
        chapters: Vec::new(),
        retained_pending_decision: Vec::new(),
        assessment: None,
        empty_publication_content: false,
        facts,
        limitations: Vec::new(),
        fingerprint: ReadinessFingerprint::from_hex(fingerprint),
    }
}

#[test]
fn warning_set_is_core_policy() {
    for fact in [
        ReadinessFactCode::ChapterNotAccepted,
        ReadinessFactCode::EditedSinceAcceptance,
        ReadinessFactCode::UnresolvedSourceChange,
        ReadinessFactCode::StaleSourceCoverage,
        ReadinessFactCode::UnknownSourceCoverage,
        ReadinessFactCode::EmptyPublicationContent,
        ReadinessFactCode::GenericLanguageProfile,
        ReadinessFactCode::RetainedPendingDecision,
    ] {
        assert!(fact_requires_confirmation(fact), "{fact:?}");
    }
    assert!(!fact_requires_confirmation(
        ReadinessFactCode::AssessmentInfo
    ));
}

#[test]
fn not_required_when_readiness_has_no_warning_facts() {
    let attempt = attempt(AttemptState::Planned);
    let readiness = readiness(vec![ReadinessFactCode::AssessmentInfo], "a");
    assert!(!confirmation_required(&readiness));
    assert_eq!(
        confirmation_status(None, &attempt),
        ConfirmationStatus::NotRequired
    );
}

#[test]
fn missing_when_warning_has_no_confirmation() {
    let attempt = attempt_with_warning(AttemptState::Planned);
    assert_eq!(
        confirmation_status(None, &attempt),
        ConfirmationStatus::Missing
    );
}

#[test]
fn wrong_attempt_confirmation_is_typed() {
    let attempt = attempt_with_warning(AttemptState::Planned);
    let mut confirmation = confirmation(&attempt, "a");
    confirmation.attempt = EbookPublicationAttemptId::new();
    assert!(matches!(
        confirmation_status(Some(&confirmation), &attempt),
        ConfirmationStatus::WrongAttempt { .. }
    ));
}

#[test]
fn stale_on_fingerprint_mismatch() {
    let attempt = attempt_with_warning(AttemptState::Planned);
    let confirmation = confirmation(&attempt, "b");
    assert!(matches!(
        confirmation_status(Some(&confirmation), &attempt),
        ConfirmationStatus::Stale { .. }
    ));
}

#[test]
fn matches_on_fingerprint_agreement() {
    let attempt = attempt_with_warning(AttemptState::Planned);
    let confirmation = confirmation(&attempt, "a");
    assert_eq!(
        confirmation_status(Some(&confirmation), &attempt),
        ConfirmationStatus::Matches
    );
}

#[test]
fn readiness_unavailable_is_not_missing_or_matches() {
    let mut attempt = attempt(AttemptState::Planned);
    attempt.readiness = None;
    attempt.readiness_unavailable = Some(ReadinessUnavailableReason::ContextMismatch);
    assert_eq!(
        confirmation_status(None, &attempt),
        ConfirmationStatus::ReadinessUnavailable
    );
}

#[test]
fn terminal_and_abandoned_dominate_current_readiness() {
    let succeeded = attempt(AttemptState::Succeeded);
    assert_eq!(
        confirmation_status(None, &succeeded),
        ConfirmationStatus::Terminal
    );

    let abandoned = attempt(AttemptState::Abandoned);
    assert_eq!(
        confirmation_status(None, &abandoned),
        ConfirmationStatus::Abandoned
    );
}

#[test]
fn outcome_completeness_and_requested_count_are_typed() {
    let attempt = attempt(AttemptState::Running);
    let outcome = PublicationAttemptOutcome {
        attempt: attempt.id,
        requested: PublicationOptions {
            embed_cover: false,
            epub: true,
            pdf: true,
            azw3: false,
            ..Default::default()
        },
        produced: vec![PublicationFormat::Epub, PublicationFormat::Pdf],
        failure: None,
        language: None,
        limitations: Vec::new(),
    };
    assert!(outcome.is_complete());
    assert_eq!(outcome.requested_count(), 2);

    let missing = PublicationAttemptOutcome {
        produced: vec![PublicationFormat::Epub],
        ..outcome.clone()
    };
    assert!(!missing.is_complete());
    assert_eq!(missing.missing_formats(), vec![PublicationFormat::Pdf]);

    let unexpected = PublicationAttemptOutcome {
        produced: vec![
            PublicationFormat::Epub,
            PublicationFormat::Pdf,
            PublicationFormat::Azw3,
        ],
        ..outcome.clone()
    };
    assert!(!unexpected.is_complete());

    let duplicate = PublicationAttemptOutcome {
        produced: vec![
            PublicationFormat::Epub,
            PublicationFormat::Pdf,
            PublicationFormat::Azw3,
            PublicationFormat::Epub,
        ],
        ..outcome
    };
    assert!(!duplicate.is_complete());

    let partial = PublicationAttemptOutcome {
        failure: Some(AttemptFailureReason::PartialArtifacts),
        ..missing
    };
    assert!(!partial.is_complete());
}

#[test]
fn legacy_attempt_without_readiness_is_not_runnable() {
    let mut attempt = attempt(AttemptState::Planned);
    attempt.readiness = None;
    attempt.readiness_unavailable = None;
    assert_eq!(
        confirmation_status(None, &attempt),
        ConfirmationStatus::Missing
    );
}
