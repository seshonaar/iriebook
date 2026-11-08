use super::*;
use crate::utilities::{
    publication_attempt::{AttemptState, EbookPublicationAttempt},
    types::PublicationOptions,
};
use chrono::Utc;
use std::fs;
use tempfile::TempDir;

fn key_for(temp: &TempDir, edition_id: EditionId) -> String {
    let book = temp.path().join("book.md");
    fs::write(&book, "book").unwrap();
    PublicationAttemptStore::instance_key(&book, edition_id).unwrap()
}

fn attempt(instance_key: String, edition_id: EditionId) -> EbookPublicationAttempt {
    let now = Utc::now();
    EbookPublicationAttempt {
        id: EbookPublicationAttemptId::new(),
        edition_id,
        instance_key,
        request: PublicationOptions::default(),
        state: AttemptState::Planned,
        confirmation: None,
        readiness_unavailable: None,
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn second_acquire_is_busy() {
    let temp = TempDir::new().unwrap();
    let store = PublicationAttemptStore::new(temp.path().join("store"));
    let key = key_for(&temp, EditionId::new());

    let _lease = store.acquire(&key).unwrap();
    let error = store.acquire(&key).unwrap_err();
    assert!(error.to_string().contains("another publication attempt"));
}

#[test]
fn save_and_load_active_attempt() {
    let temp = TempDir::new().unwrap();
    let store = PublicationAttemptStore::new(temp.path().join("store"));
    let edition = EditionId::new();
    let key = key_for(&temp, edition);
    let attempt = attempt(key.clone(), edition);

    let _lease = store.acquire(&key).unwrap();
    store.save(&attempt).unwrap();
    store.set_active(&attempt).unwrap();
    let loaded = store.load_active(&key).unwrap().unwrap();
    assert_eq!(loaded.id, attempt.id);
    store.clear_active(&key, attempt.id).unwrap();
    assert!(store.load_active(&key).unwrap().is_none());
}

#[test]
fn same_machine_copy_has_a_different_key() {
    let temp = TempDir::new().unwrap();
    let edition = EditionId::new();
    let first = key_for(&temp, edition);
    let copy_dir = temp.path().join("copy");
    fs::create_dir(&copy_dir).unwrap();
    let copy = copy_dir.join("book.md");
    fs::write(&copy, "book").unwrap();
    let second = PublicationAttemptStore::instance_key(&copy, edition).unwrap();
    assert_ne!(first, second);
}

#[test]
fn corrupt_active_record_is_typed() {
    let temp = TempDir::new().unwrap();
    let store = PublicationAttemptStore::new(temp.path().join("store"));
    let edition = EditionId::new();
    let key = key_for(&temp, edition);
    let attempt = attempt(key.clone(), edition);
    let _lease = store.acquire(&key).unwrap();
    store.save(&attempt).unwrap();
    store.set_active(&attempt).unwrap();

    let folder = store.instance_folder(&key);
    fs::write(folder.join("active.json"), "not json").unwrap();
    let error = store.load_active(&key).unwrap_err();
    assert!(error.to_string().contains("corrupt"));
}

#[test]
fn missing_attempt_record_is_typed() {
    let temp = TempDir::new().unwrap();
    let store = PublicationAttemptStore::new(temp.path().join("store"));
    let edition = EditionId::new();
    let key = key_for(&temp, edition);
    let attempt = attempt(key.clone(), edition);
    let _lease = store.acquire(&key).unwrap();
    store.set_active(&attempt).unwrap();
    let error = store.load_active(&key).unwrap_err();
    assert!(error.to_string().contains("corrupt") || error.to_string().contains("missing"));
}
