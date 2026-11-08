use super::*;
use crate::{
    resource_access::publication_attempt_store::PublicationAttemptStore,
    utilities::{
        publication_attempt::{
            EbookPublicationAttemptId, PublicationAttemptOutcome, ReadinessConfirmation,
        },
        publication_language::{LanguageSelection, LanguageSupport},
        publication_readiness::{PublicationReadiness, ReadinessFactCode, ReadinessFingerprint},
        types::PublicationOptions,
    },
};
use chrono::Utc;
use std::fs;
use tempfile::TempDir;

fn readiness(facts: Vec<ReadinessFactCode>, fingerprint: &str) -> PublicationReadiness {
    PublicationReadiness {
        edition_id: uuid::Uuid::new_v4().to_string(),
        source_id: uuid::Uuid::new_v4().to_string(),
        language: crate::utilities::publication_language::PublicationLanguageSummary {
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

fn confirmation(fingerprint: &str) -> ReadinessConfirmation {
    ReadinessConfirmation {
        attempt: EbookPublicationAttemptId::new(),
        fingerprint: ReadinessFingerprint::from_hex(fingerprint),
        confirmed_at: Utc::now(),
    }
}

fn outcome(attempt: EbookPublicationAttemptId, complete: bool) -> PublicationAttemptOutcome {
    PublicationAttemptOutcome {
        attempt,
        requested: PublicationOptions::default(),
        produced: if complete {
            vec!["epub".into()]
        } else {
            Vec::new()
        },
        failure: (!complete).then_some(AttemptFailureReason::ExecutionFailed),
        language: None,
        limitations: Vec::new(),
    }
}

fn manager(temp: &TempDir) -> PublicationAttemptManager {
    PublicationAttemptManager::new(Arc::new(PublicationAttemptStore::new(
        temp.path().join("store"),
    )))
}

#[test]
fn refused_start_persists_nothing() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    fs::write(&book, "book").unwrap();
    let manager = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "a");

    let error = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
        )
        .unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptError::ConfirmationRequired
    ));
    assert!(manager.load_active(&book, edition).unwrap().is_none());
}

#[test]
fn complete_run_is_succeeded_and_releases_active_slot() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    fs::write(&book, "book").unwrap();
    let manager = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(Vec::new(), "a");
    let session = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
        )
        .unwrap();
    let id = session.id();
    let key = PublicationAttemptStore::instance_key(&book, edition).unwrap();
    let result = manager.finish(session, outcome(id, true)).unwrap();
    assert_eq!(result.attempt, id);
    assert!(manager.load_active(&book, edition).unwrap().is_none());

    let stored = manager.load_active(&book, edition).unwrap();
    assert!(stored.is_none());
    // The attempt record itself remains inspectable through the store.
    let store = PublicationAttemptStore::new(temp.path().join("store"));
    assert_eq!(
        store.load_attempt(&key, id).unwrap().state,
        AttemptState::Succeeded
    );
}

#[test]
fn partial_run_is_failed_and_allows_new_attempt() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    fs::write(&book, "book").unwrap();
    let manager = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(Vec::new(), "a");
    let first = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
        )
        .unwrap();
    let first_id = first.id();
    manager.finish(first, outcome(first_id, false)).unwrap();

    let second = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
        )
        .unwrap();
    assert_ne!(first_id, second.id());
}

#[test]
fn second_start_is_rejected_while_active() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    fs::write(&book, "book").unwrap();
    let manager = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(Vec::new(), "a");
    let _first = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
        )
        .unwrap();
    let error = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
        )
        .unwrap_err();
    assert!(matches!(error, PublicationAttemptError::AlreadyRunning));
}

#[test]
fn abandon_is_typed_and_releases_active_slot() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    fs::write(&book, "book").unwrap();
    let manager = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(Vec::new(), "a");
    let session = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
        )
        .unwrap();
    let id = session.id();
    manager.abandon(session).unwrap();
    assert!(manager.load_active(&book, edition).unwrap().is_none());

    let key = PublicationAttemptStore::instance_key(&book, edition).unwrap();
    let store = PublicationAttemptStore::new(temp.path().join("store"));
    assert_eq!(
        store.load_attempt(&key, id).unwrap().state,
        AttemptState::Abandoned
    );
}

#[test]
fn readiness_unavailable_is_allowed_with_provenance() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    fs::write(&book, "book").unwrap();
    let manager = manager(&temp);
    let edition = EditionId::new();
    let session = manager
        .begin(&book, edition, PublicationOptions::default(), None, None)
        .unwrap();
    assert!(session.attempt().readiness_unavailable.is_some());
}

#[test]
fn matching_confirmation_allows_warning_start() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    fs::write(&book, "book").unwrap();
    let manager = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "a");
    let confirmation = confirmation("a");
    let session = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            Some(&confirmation),
            Some(&readiness),
        )
        .unwrap();
    assert_eq!(session.attempt().confirmation.as_ref(), Some(&confirmation));
}
