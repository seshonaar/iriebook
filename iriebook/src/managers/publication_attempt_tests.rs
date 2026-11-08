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
fn stale_planned_attempt_reopens_as_interrupted_with_phase() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    fs::write(&book, "book").unwrap();
    let manager = manager(&temp);
    let edition = EditionId::new();
    let key = PublicationAttemptStore::instance_key(&book, edition).unwrap();
    let store = PublicationAttemptStore::new(temp.path().join("store"));
    let now = Utc::now();
    let planned = EbookPublicationAttempt {
        id: EbookPublicationAttemptId::new(),
        edition_id: edition,
        instance_key: key.clone(),
        request: PublicationOptions::default(),
        state: AttemptState::Planned,
        confirmation: None,
        readiness_unavailable: Some("readiness unavailable".into()),
        created_at: now,
        updated_at: now,
    };
    {
        let _lease = store.acquire(&key).unwrap();
        store.save(&planned).unwrap();
        store.set_active(&planned).unwrap();
    }

    let readiness = readiness(Vec::new(), "a");
    let error = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
        )
        .unwrap_err();
    match error {
        PublicationAttemptError::Interrupted { attempt, phase } => {
            assert_eq!(attempt, planned.id);
            assert_eq!(phase, AttemptState::Planned);
        }
        other => panic!("expected Interrupted phase Planned, got {other:?}"),
    }

    let abandoned = manager.abandon_active(&book, edition).unwrap();
    assert_eq!(abandoned.state, AttemptState::Abandoned);
    assert!(manager.load_active(&book, edition).unwrap().is_none());
    let new_session = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
        )
        .unwrap();
    assert_ne!(new_session.id(), planned.id);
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
    manager.abandon_session(session).unwrap();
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

#[test]
fn running_crash_is_interrupted_and_resumes_same_attempt() {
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
    let id = session.id();
    drop(session); // OS lock release, as after a crash; active record remains Running.

    let error = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
        )
        .unwrap_err();
    match error {
        PublicationAttemptError::Interrupted { attempt, phase } => {
            assert_eq!(attempt, id);
            assert_eq!(phase, AttemptState::Running);
        }
        other => panic!("expected Interrupted phase Running, got {other:?}"),
    }

    let resumed = manager.resume(&book, edition, id).unwrap();
    assert_eq!(resumed.id(), id);
    assert_eq!(resumed.attempt().confirmation, Some(confirmation));
    manager.finish(resumed, outcome(id, true)).unwrap();
    assert!(manager.load_active(&book, edition).unwrap().is_none());
    let key = PublicationAttemptStore::instance_key(&book, edition).unwrap();
    let store = PublicationAttemptStore::new(temp.path().join("store"));
    assert_eq!(
        store.load_attempt(&key, id).unwrap().state,
        AttemptState::Succeeded
    );
}

#[test]
fn terminal_active_record_self_heals_on_begin() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    fs::write(&book, "book").unwrap();
    let manager = manager(&temp);
    let edition = EditionId::new();
    let key = PublicationAttemptStore::instance_key(&book, edition).unwrap();
    let store = PublicationAttemptStore::new(temp.path().join("store"));
    let now = Utc::now();
    let terminal = EbookPublicationAttempt {
        id: EbookPublicationAttemptId::new(),
        edition_id: edition,
        instance_key: key.clone(),
        request: PublicationOptions::default(),
        state: AttemptState::Succeeded,
        confirmation: None,
        readiness_unavailable: None,
        created_at: now,
        updated_at: now,
    };
    {
        let _lease = store.acquire(&key).unwrap();
        store.save(&terminal).unwrap();
        store.set_active(&terminal).unwrap();
    }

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
    assert_ne!(session.id(), terminal.id);
    assert_eq!(
        manager.load_active(&book, edition).unwrap().unwrap().id,
        session.id()
    );
}

#[test]
fn abandon_by_id_clears_slot_and_requires_fresh_confirmation() {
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
    let id = session.id();
    drop(session);

    let abandoned = manager.abandon(&book, edition, id).unwrap();
    assert_eq!(abandoned.state, AttemptState::Abandoned);
    assert!(manager.load_active(&book, edition).unwrap().is_none());
    assert!(matches!(
        manager.resume(&book, edition, id).unwrap_err(),
        PublicationAttemptError::NotResumable(_)
    ));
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
