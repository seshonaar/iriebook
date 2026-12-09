use super::*;
use crate::{
    resource_access::publication_attempt_store::LocalPublicationAttemptStore,
    utilities::{
        publication_attempt::{
            AttemptReadiness, EbookPublicationAttemptId, PublicationAttemptOutcome,
            PublicationFormat, ReadinessConfirmation, ReadinessUnavailableReason,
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

fn confirmation(attempt: EbookPublicationAttemptId, fingerprint: &str) -> ReadinessConfirmation {
    ReadinessConfirmation {
        attempt,
        fingerprint: ReadinessFingerprint::from_hex(fingerprint),
        confirmed_at: Utc::now(),
    }
}

fn outcome(
    attempt: EbookPublicationAttemptId,
    requested: PublicationOptions,
    produced: Vec<PublicationFormat>,
    failure: Option<AttemptFailureReason>,
) -> PublicationAttemptOutcome {
    PublicationAttemptOutcome {
        attempt,
        requested,
        produced,
        failure,
        language: None,
        limitations: Vec::new(),
    }
}

fn complete_outcome(attempt: EbookPublicationAttemptId) -> PublicationAttemptOutcome {
    outcome(
        attempt,
        PublicationOptions::default(),
        vec![
            PublicationFormat::Epub,
            PublicationFormat::Pdf,
            PublicationFormat::Azw3,
        ],
        None,
    )
}

fn book(temp: &TempDir) -> std::path::PathBuf {
    let folder = temp.path().join("book");
    fs::create_dir_all(&folder).unwrap();
    let book = folder.join("book.md");
    fs::write(&book, "book").unwrap();
    book
}

fn manager(temp: &TempDir) -> (PublicationAttemptManager, Arc<LocalPublicationAttemptStore>) {
    let store = Arc::new(LocalPublicationAttemptStore::new(temp.path().join("store")).unwrap());
    (PublicationAttemptManager::new(store.clone()), store)
}

#[derive(Debug)]
struct FlakyStore {
    inner: Arc<LocalPublicationAttemptStore>,
    fail_clear: std::sync::atomic::AtomicBool,
}

impl PublicationAttemptStore for FlakyStore {
    fn instance_key(
        &self,
        book_path: &Path,
        edition_id: EditionId,
    ) -> Result<String, PublicationAttemptStoreError> {
        self.inner.instance_key(book_path, edition_id)
    }

    fn acquire(
        &self,
        instance_key: &str,
    ) -> Result<Box<dyn PublicationAttemptLease>, PublicationAttemptStoreError> {
        self.inner.acquire(instance_key)
    }

    fn load_active(
        &self,
        instance_key: &str,
    ) -> Result<Option<EbookPublicationAttempt>, PublicationAttemptStoreError> {
        self.inner.load_active(instance_key)
    }

    fn load_attempt(
        &self,
        instance_key: &str,
        attempt: EbookPublicationAttemptId,
    ) -> Result<EbookPublicationAttempt, PublicationAttemptStoreError> {
        self.inner.load_attempt(instance_key, attempt)
    }

    fn save(&self, attempt: &EbookPublicationAttempt) -> Result<(), PublicationAttemptStoreError> {
        self.inner.save(attempt)
    }

    fn set_active(
        &self,
        attempt: &EbookPublicationAttempt,
    ) -> Result<(), PublicationAttemptStoreError> {
        self.inner.set_active(attempt)
    }

    fn clear_active(
        &self,
        instance_key: &str,
        attempt: EbookPublicationAttemptId,
    ) -> Result<(), PublicationAttemptStoreError> {
        if self
            .fail_clear
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(PublicationAttemptStoreError::Io(
                "injected clear failure".into(),
            ));
        }
        self.inner.clear_active(instance_key, attempt)
    }
}

#[test]
fn terminal_save_then_clear_failure_is_reconciled_on_next_begin() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let local = Arc::new(LocalPublicationAttemptStore::new(temp.path().join("store")).unwrap());
    let flaky = Arc::new(FlakyStore {
        inner: local,
        fail_clear: std::sync::atomic::AtomicBool::new(false),
    });
    let manager = PublicationAttemptManager::new(flaky.clone());
    let edition = EditionId::new();
    let readiness = readiness(Vec::new(), "a");
    let session = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
            None,
        )
        .unwrap();
    let first = session.id();
    flaky
        .fail_clear
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let error = manager
        .finish(session, complete_outcome(first))
        .unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptError::Store(PublicationAttemptStoreError::Io(_))
    ));

    let second = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
            None,
        )
        .unwrap();
    assert_ne!(second.id(), first);
}

#[test]
fn refused_start_persists_nothing() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, _) = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "a");

    let error = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
            None,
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
    let book = book(&temp);
    let (manager, store) = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(Vec::new(), "a");
    let session = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
            None,
        )
        .unwrap();
    let id = session.id();
    let key = store.instance_key(&book, edition).unwrap();
    manager.finish(session, complete_outcome(id)).unwrap();
    assert!(manager.load_active(&book, edition).unwrap().is_none());
    assert_eq!(
        store.load_attempt(&key, id).unwrap().state,
        AttemptState::Succeeded
    );
}

#[test]
fn partial_run_without_failure_is_failed() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, store) = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(Vec::new(), "a");
    let session = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
            None,
        )
        .unwrap();
    let id = session.id();
    let key = store.instance_key(&book, edition).unwrap();
    manager
        .finish(
            session,
            outcome(
                id,
                PublicationOptions::default(),
                vec![PublicationFormat::Epub],
                None,
            ),
        )
        .unwrap();
    assert_eq!(
        store.load_attempt(&key, id).unwrap().state,
        AttemptState::Failed {
            reason: AttemptFailureReason::PartialArtifacts
        }
    );
    let second = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
            None,
        )
        .unwrap();
    assert_ne!(second.id(), id);
}

#[test]
fn outcome_request_mismatch_is_typed() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, _) = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(Vec::new(), "a");
    let session = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
            None,
        )
        .unwrap();
    let id = session.id();
    let requested = PublicationOptions {
        pdf: false,
        ..PublicationOptions::default()
    };
    let error = manager
        .finish(session, outcome(id, requested, Vec::new(), None))
        .unwrap_err();
    assert!(matches!(error, PublicationAttemptError::RequestMismatch));
    manager.abandon(&book, edition, id).unwrap();
}

#[test]
fn second_start_is_rejected_while_active() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, _) = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(Vec::new(), "a");
    let _first = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
            None,
        )
        .unwrap();
    let error = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
            None,
        )
        .unwrap_err();
    assert!(matches!(error, PublicationAttemptError::AlreadyRunning));
}

#[test]
fn stale_planned_attempt_reopens_as_interrupted_with_phase() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, store) = manager(&temp);
    let edition = EditionId::new();
    let key = store.instance_key(&book, edition).unwrap();
    let now = Utc::now();
    let planned = EbookPublicationAttempt {
        id: EbookPublicationAttemptId::new(),
        edition_id: edition,
        instance_key: key.clone(),
        request: PublicationOptions::default(),
        state: AttemptState::Planned,
        confirmation: None,
        readiness: Some(AttemptReadiness {
            fingerprint: ReadinessFingerprint::from_hex("a"),
            requires_confirmation: false,
        }),
        readiness_unavailable: None,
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
            None,
        )
        .unwrap_err();
    match error {
        PublicationAttemptError::Interrupted { attempt, phase } => {
            assert_eq!(attempt, planned.id);
            assert_eq!(phase, AttemptState::Planned);
        }
        other => panic!("expected Interrupted phase Planned, got {other:?}"),
    }

    let abandoned = manager.abandon(&book, edition, planned.id).unwrap();
    assert_eq!(abandoned.state, AttemptState::Abandoned);
    assert!(manager.load_active(&book, edition).unwrap().is_none());
    let new_session = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
            None,
        )
        .unwrap();
    assert_ne!(new_session.id(), planned.id);
}

#[test]
fn abandon_is_typed_and_releases_active_slot() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, store) = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(Vec::new(), "a");
    let session = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
            None,
        )
        .unwrap();
    let id = session.id();
    let key = store.instance_key(&book, edition).unwrap();
    manager.abandon_session(session).unwrap();
    assert!(manager.load_active(&book, edition).unwrap().is_none());
    assert_eq!(
        store.load_attempt(&key, id).unwrap().state,
        AttemptState::Abandoned
    );
}

#[test]
fn readiness_unavailable_is_allowed_with_typed_provenance() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, _) = manager(&temp);
    let edition = EditionId::new();
    let error = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            None,
            None,
        )
        .unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptError::ReadinessUnavailableReasonRequired
    ));

    let session = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            None,
            Some(ReadinessUnavailableReason::ContextMismatch),
        )
        .unwrap();
    assert_eq!(
        session.attempt().readiness_unavailable,
        Some(ReadinessUnavailableReason::ContextMismatch)
    );
}

#[test]
fn prepare_then_confirm_requires_same_attempt_id() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, _) = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "a");

    let prepared = manager
        .prepare(
            &book,
            edition,
            PublicationOptions::default(),
            Some(&readiness),
            None,
        )
        .unwrap();
    let wrong = confirmation(EbookPublicationAttemptId::new(), "a");
    let error = manager
        .confirm(prepared, Some(&wrong), Some(&readiness), None)
        .unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptError::ConfirmationMismatch { .. }
    ));
    assert!(manager.load_active(&book, edition).unwrap().is_none());

    let prepared = manager
        .prepare(
            &book,
            edition,
            PublicationOptions::default(),
            Some(&readiness),
            None,
        )
        .unwrap();
    let prepared_id = prepared.id();
    let bound = confirmation(prepared_id, "a");
    let session = manager
        .confirm(prepared, Some(&bound), Some(&readiness), None)
        .unwrap();
    assert_eq!(session.id(), prepared_id);
    assert_eq!(session.attempt().confirmation, Some(bound));
}

#[test]
fn warning_begin_cannot_reuse_an_unbound_confirmation() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, _) = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "a");
    let confirmation = confirmation(EbookPublicationAttemptId::new(), "a");
    let error = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            Some(&confirmation),
            Some(&readiness),
            None,
        )
        .unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptError::ConfirmationMismatch { .. }
    ));
    assert!(manager.load_active(&book, edition).unwrap().is_none());
}

#[test]
fn running_crash_is_interrupted_and_resumes_same_attempt() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, store) = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "a");
    let prepared = manager
        .prepare(
            &book,
            edition,
            PublicationOptions::default(),
            Some(&readiness),
            None,
        )
        .unwrap();
    let id = prepared.id();
    let confirmation = confirmation(id, "a");
    let session = manager
        .confirm(prepared, Some(&confirmation), Some(&readiness), None)
        .unwrap();
    drop(session);

    let error = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
            None,
        )
        .unwrap_err();
    match error {
        PublicationAttemptError::Interrupted { attempt, phase } => {
            assert_eq!(attempt, id);
            assert_eq!(phase, AttemptState::Running);
        }
        other => panic!("expected Interrupted phase Running, got {other:?}"),
    }

    let resumed = manager
        .resume(&book, edition, id, Some(&readiness), None)
        .unwrap();
    assert_eq!(resumed.id(), id);
    assert_eq!(resumed.attempt().confirmation, Some(confirmation));
    manager.finish(resumed, complete_outcome(id)).unwrap();
    let key = store.instance_key(&book, edition).unwrap();
    assert_eq!(
        store.load_attempt(&key, id).unwrap().state,
        AttemptState::Succeeded
    );
}

#[test]
fn terminal_active_record_self_heals_on_begin() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, store) = manager(&temp);
    let edition = EditionId::new();
    let key = store.instance_key(&book, edition).unwrap();
    let now = Utc::now();
    let terminal = EbookPublicationAttempt {
        id: EbookPublicationAttemptId::new(),
        edition_id: edition,
        instance_key: key.clone(),
        request: PublicationOptions::default(),
        state: AttemptState::Succeeded,
        confirmation: None,
        readiness: None,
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
            None,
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
    let book = book(&temp);
    let (manager, _) = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "a");
    let prepared = manager
        .prepare(
            &book,
            edition,
            PublicationOptions::default(),
            Some(&readiness),
            None,
        )
        .unwrap();
    let id = prepared.id();
    let confirmation = confirmation(id, "a");
    let session = manager
        .confirm(prepared, Some(&confirmation), Some(&readiness), None)
        .unwrap();
    drop(session);

    let abandoned = manager.abandon(&book, edition, id).unwrap();
    assert_eq!(abandoned.state, AttemptState::Abandoned);
    assert!(manager.load_active(&book, edition).unwrap().is_none());
    assert!(matches!(
        manager
            .resume(&book, edition, id, Some(&readiness), None)
            .unwrap_err(),
        PublicationAttemptError::NotResumable(_)
    ));
    let error = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
            None,
        )
        .unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptError::ConfirmationRequired
    ));
    assert!(manager.load_active(&book, edition).unwrap().is_none());
}

#[test]
fn resume_with_different_edition_is_attempt_not_found() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, _) = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(Vec::new(), "a");
    let session = manager
        .begin(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(&readiness),
            None,
        )
        .unwrap();
    let id = session.id();
    drop(session);
    let error = manager
        .resume(&book, EditionId::new(), id, Some(&readiness), None)
        .unwrap_err();
    assert!(matches!(error, PublicationAttemptError::AttemptNotFound(_)));
    manager.abandon(&book, edition, id).unwrap();
}

#[test]
fn resume_unknown_attempt_is_missing_not_corrupt() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, _) = manager(&temp);
    let readiness = readiness(Vec::new(), "a");
    let error = manager
        .resume(
            &book,
            EditionId::new(),
            EbookPublicationAttemptId::new(),
            Some(&readiness),
            None,
        )
        .unwrap_err();
    assert!(matches!(error, PublicationAttemptError::AttemptNotFound(_)));
}

#[test]
fn resume_refuses_stale_current_readiness() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, _) = manager(&temp);
    let edition = EditionId::new();
    let current = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "a");
    let prepared = manager
        .prepare(
            &book,
            edition,
            PublicationOptions::default(),
            Some(&current),
            None,
        )
        .unwrap();
    let id = prepared.id();
    let confirmation = confirmation(id, "a");
    let session = manager
        .confirm(prepared, Some(&confirmation), Some(&current), None)
        .unwrap();
    drop(session);

    let changed = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "b");
    let error = manager
        .resume(&book, edition, id, Some(&changed), None)
        .unwrap_err();
    assert!(matches!(error, PublicationAttemptError::Stale));

    let resumed = manager
        .resume(&book, edition, id, Some(&current), None)
        .unwrap();
    assert_eq!(resumed.id(), id);
    manager.abandon_session(resumed).unwrap();
}

#[test]
fn resume_refuses_missing_confirmation_after_prepare() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, _) = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "a");
    let prepared = manager
        .prepare(
            &book,
            edition,
            PublicationOptions::default(),
            Some(&readiness),
            None,
        )
        .unwrap();
    let id = prepared.id();
    drop(prepared);

    let error = manager
        .resume(&book, edition, id, Some(&readiness), None)
        .unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptError::ConfirmationRequired
    ));
    manager.abandon(&book, edition, id).unwrap();
}

#[test]
fn confirm_refuses_changed_readiness_between_prepare_and_start() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, store) = manager(&temp);
    let edition = EditionId::new();
    let prepared_readiness = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "a");
    let prepared = manager
        .prepare(
            &book,
            edition,
            PublicationOptions::default(),
            Some(&prepared_readiness),
            None,
        )
        .unwrap();
    let id = prepared.id();
    let confirmation = confirmation(id, "a");
    let changed = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "b");
    let error = manager
        .confirm(prepared, Some(&confirmation), Some(&changed), None)
        .unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptError::ReadinessChanged { .. }
    ));
    assert!(manager.load_active(&book, edition).unwrap().is_none());
    let key = store.instance_key(&book, edition).unwrap();
    assert_eq!(
        store.load_attempt(&key, id).unwrap().state,
        AttemptState::Abandoned
    );
}

fn assert_prepared_abandoned(
    manager: &PublicationAttemptManager,
    store: &LocalPublicationAttemptStore,
    book: &std::path::Path,
    edition: EditionId,
    id: EbookPublicationAttemptId,
) {
    assert!(manager.load_active(book, edition).unwrap().is_none());
    let key = store.instance_key(book, edition).unwrap();
    assert_eq!(
        store.load_attempt(&key, id).unwrap().state,
        AttemptState::Abandoned
    );
}

#[test]
fn confirm_refuses_ready_to_unavailable_readiness() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, store) = manager(&temp);
    let edition = EditionId::new();
    let prepared_readiness = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "a");
    let prepared = manager
        .prepare(
            &book,
            edition,
            PublicationOptions::default(),
            Some(&prepared_readiness),
            None,
        )
        .unwrap();
    let id = prepared.id();
    let confirmation = confirmation(id, "a");
    let error = manager
        .confirm(
            prepared,
            Some(&confirmation),
            None,
            Some(ReadinessUnavailableReason::ContextMismatch),
        )
        .unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptError::ReadinessChanged { .. }
    ));
    assert_prepared_abandoned(&manager, &store, &book, edition, id);
}

#[test]
fn confirm_refuses_unavailable_to_ready_readiness() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, store) = manager(&temp);
    let edition = EditionId::new();
    let prepared = manager
        .prepare(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(ReadinessUnavailableReason::ContextMismatch),
        )
        .unwrap();
    let id = prepared.id();
    let current = readiness(Vec::new(), "a");
    let error = manager
        .confirm(prepared, None, Some(&current), None)
        .unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptError::ReadinessChanged { .. }
    ));
    assert_prepared_abandoned(&manager, &store, &book, edition, id);
}

#[test]
fn confirm_refuses_changed_unavailable_reason() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, store) = manager(&temp);
    let edition = EditionId::new();
    let prepared = manager
        .prepare(
            &book,
            edition,
            PublicationOptions::default(),
            None,
            Some(ReadinessUnavailableReason::ContextMismatch),
        )
        .unwrap();
    let id = prepared.id();
    let error = manager
        .confirm(
            prepared,
            None,
            None,
            Some(ReadinessUnavailableReason::Evidence("changed".into())),
        )
        .unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptError::ReadinessChanged { .. }
    ));
    assert_prepared_abandoned(&manager, &store, &book, edition, id);
}

#[test]
fn confirm_compares_the_confirmation_requirement_with_the_fingerprint() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, store) = manager(&temp);
    let edition = EditionId::new();
    let prepared_readiness = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "a");
    let prepared = manager
        .prepare(
            &book,
            edition,
            PublicationOptions::default(),
            Some(&prepared_readiness),
            None,
        )
        .unwrap();
    let id = prepared.id();
    let confirmation = confirmation(id, "a");
    let current = readiness(Vec::new(), "a");
    let error = manager
        .confirm(prepared, Some(&confirmation), Some(&current), None)
        .unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptError::ReadinessChanged { .. }
    ));
    assert_prepared_abandoned(&manager, &store, &book, edition, id);
}

#[test]
fn confirm_wrong_acknowledgement_stays_stale() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, store) = manager(&temp);
    let edition = EditionId::new();
    let current = readiness(vec![ReadinessFactCode::GenericLanguageProfile], "a");
    let prepared = manager
        .prepare(
            &book,
            edition,
            PublicationOptions::default(),
            Some(&current),
            None,
        )
        .unwrap();
    let id = prepared.id();
    let wrong = confirmation(id, "b");
    let error = manager
        .confirm(prepared, Some(&wrong), Some(&current), None)
        .unwrap_err();
    assert!(matches!(error, PublicationAttemptError::Stale));
    assert_prepared_abandoned(&manager, &store, &book, edition, id);
}

#[test]
fn abandon_prepared_clears_the_active_attempt_and_releases_the_lease() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, store) = manager(&temp);
    let edition = EditionId::new();
    let prepared = manager
        .prepare(
            &book,
            edition,
            PublicationOptions::default(),
            Some(&readiness(Vec::new(), "a")),
            None,
        )
        .unwrap();
    let first = prepared.id();
    let abandoned = manager.abandon_prepared(prepared).unwrap();
    assert_eq!(abandoned.id, first);
    assert_eq!(abandoned.state, AttemptState::Abandoned);
    assert_prepared_abandoned(&manager, &store, &book, edition, first);

    let next = manager
        .prepare(
            &book,
            edition,
            PublicationOptions::default(),
            Some(&readiness(Vec::new(), "b")),
            None,
        )
        .unwrap();
    assert_ne!(next.id(), first);
    manager.abandon_prepared(next).unwrap();
}

#[test]
fn azw3_only_request_keeps_its_epub_intermediate() {
    let temp = TempDir::new().unwrap();
    let book = book(&temp);
    let (manager, _) = manager(&temp);
    let edition = EditionId::new();
    let readiness = readiness(Vec::new(), "a");
    let requested = PublicationOptions {
        embed_cover: true,
        epub: false,
        pdf: false,
        azw3: true,
        ..Default::default()
    };
    let session = manager
        .begin(&book, edition, requested, None, Some(&readiness), None)
        .unwrap();
    let id = session.id();
    assert!(session.attempt().request.epub);
    assert!(session.attempt().request.azw3);
    manager
        .finish(
            session,
            outcome(
                id,
                requested,
                vec![PublicationFormat::Epub, PublicationFormat::Azw3],
                None,
            ),
        )
        .unwrap();
}
