use super::*;
use crate::utilities::publication_language::{LanguageSelection, LanguageSupport};
use chrono::Utc;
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
        readiness_unavailable: None,
        created_at: now,
        updated_at: now,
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

fn confirmation(attempt: &EbookPublicationAttempt, fingerprint: &str) -> ReadinessConfirmation {
    ReadinessConfirmation {
        attempt: attempt.id,
        fingerprint: ReadinessFingerprint::from_hex(fingerprint),
        confirmed_at: Utc::now(),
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
        confirmation_status(None, Some(&readiness), &attempt),
        ConfirmationStatus::NotRequired
    );
}

#[test]
fn missing_when_warning_has_no_confirmation() {
    let attempt = attempt(AttemptState::Planned);
    let readiness = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "a");
    assert_eq!(
        confirmation_status(None, Some(&readiness), &attempt),
        ConfirmationStatus::Missing
    );
}

#[test]
fn stale_on_fingerprint_mismatch() {
    let attempt = attempt(AttemptState::Planned);
    let readiness = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "b");
    let confirmation = confirmation(&attempt, "a");
    assert!(matches!(
        confirmation_status(Some(&confirmation), Some(&readiness), &attempt),
        ConfirmationStatus::Stale { .. }
    ));
}

#[test]
fn matches_on_fingerprint_agreement() {
    let attempt = attempt(AttemptState::Planned);
    let readiness = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "a");
    let confirmation = confirmation(&attempt, "a");
    assert_eq!(
        confirmation_status(Some(&confirmation), Some(&readiness), &attempt),
        ConfirmationStatus::Matches
    );
}

#[test]
fn readiness_unavailable_is_not_missing_or_matches() {
    let attempt = attempt(AttemptState::Planned);
    assert_eq!(
        confirmation_status(None, None, &attempt),
        ConfirmationStatus::ReadinessUnavailable
    );
}

#[test]
fn terminal_and_abandoned_dominate_current_readiness() {
    let succeeded = attempt(AttemptState::Succeeded);
    assert_eq!(
        confirmation_status(None, None, &succeeded),
        ConfirmationStatus::Terminal
    );

    let abandoned = attempt(AttemptState::Abandoned);
    assert_eq!(
        confirmation_status(None, None, &abandoned),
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
        },
        produced: vec!["epub".into(), "pdf".into()],
        failure: None,
        language: None,
        limitations: Vec::new(),
    };
    assert!(outcome.is_complete());
    assert_eq!(outcome.requested_count(), 2);

    let partial = PublicationAttemptOutcome {
        failure: Some(AttemptFailureReason::PartialArtifacts),
        ..outcome
    };
    assert!(!partial.is_complete());
}
