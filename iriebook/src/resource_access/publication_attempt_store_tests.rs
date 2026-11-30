use super::*;
use crate::utilities::{
    publication_attempt::{AttemptState, EbookPublicationAttempt},
    types::PublicationOptions,
};
use chrono::Utc;
use std::fs;
use tempfile::TempDir;

fn key_for(store: &LocalPublicationAttemptStore, temp: &TempDir, edition_id: EditionId) -> String {
    let book = temp.path().join("book.md");
    fs::write(&book, "book").unwrap();
    store.instance_key(&book, edition_id).unwrap()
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
        readiness: None,
        readiness_unavailable: None,
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn second_acquire_is_busy() {
    let temp = TempDir::new().unwrap();
    let store = LocalPublicationAttemptStore::new(temp.path().join("store")).unwrap();
    let key = key_for(&store, &temp, EditionId::new());

    let _lease = store.acquire(&key).unwrap();
    let error = store.acquire(&key).unwrap_err();
    assert_eq!(error, PublicationAttemptStoreError::Busy);
}

#[test]
fn save_and_load_active_attempt() {
    let temp = TempDir::new().unwrap();
    let store = LocalPublicationAttemptStore::new(temp.path().join("store")).unwrap();
    let edition = EditionId::new();
    let key = key_for(&store, &temp, edition);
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
    let store = LocalPublicationAttemptStore::new(temp.path().join("store")).unwrap();
    let edition = EditionId::new();
    let first = key_for(&store, &temp, edition);
    let copy_dir = temp.path().join("copy");
    fs::create_dir(&copy_dir).unwrap();
    let copy = copy_dir.join("book.md");
    fs::write(&copy, "book").unwrap();
    let second = store.instance_key(&copy, edition).unwrap();
    assert_ne!(first, second);
}

#[test]
fn corrupt_active_record_is_typed() {
    let temp = TempDir::new().unwrap();
    let store = LocalPublicationAttemptStore::new(temp.path().join("store")).unwrap();
    let edition = EditionId::new();
    let key = key_for(&store, &temp, edition);
    let attempt = attempt(key.clone(), edition);
    let _lease = store.acquire(&key).unwrap();
    store.save(&attempt).unwrap();
    store.set_active(&attempt).unwrap();

    let folder = store.instance_folder(&key);
    fs::write(folder.join("active.json"), "not json").unwrap();
    let error = store.load_active(&key).unwrap_err();
    assert!(matches!(error, PublicationAttemptStoreError::Corrupt(_)));
}

#[test]
fn missing_attempt_record_is_typed() {
    let temp = TempDir::new().unwrap();
    let store = LocalPublicationAttemptStore::new(temp.path().join("store")).unwrap();
    let edition = EditionId::new();
    let key = key_for(&store, &temp, edition);
    let attempt = attempt(key.clone(), edition);
    let _lease = store.acquire(&key).unwrap();
    let error = store.load_attempt(&key, attempt.id).unwrap_err();
    assert_eq!(error, PublicationAttemptStoreError::Missing);
}

#[test]
fn dangling_active_index_is_cleared() {
    let temp = TempDir::new().unwrap();
    let store = LocalPublicationAttemptStore::new(temp.path().join("store")).unwrap();
    let edition = EditionId::new();
    let key = key_for(&store, &temp, edition);
    let attempt = attempt(key.clone(), edition);
    let _lease = store.acquire(&key).unwrap();
    store.save(&attempt).unwrap();
    store.set_active(&attempt).unwrap();
    let folder = store.instance_folder(&key);
    fs::remove_file(folder.join("attempts").join(format!("{}.json", attempt.id))).unwrap();
    assert!(store.load_active(&key).unwrap().is_none());
    assert!(!folder.join("active.json").exists());
}

#[test]
fn non_absolute_store_root_is_rejected() {
    let error = LocalPublicationAttemptStore::new(PathBuf::from("relative-store")).unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptStoreError::UnsupportedLocation(_)
    ));
}

#[test]
fn network_filesystem_types_are_rejected_by_policy() {
    assert!(is_network_filesystem_type("nfs4"));
    assert!(is_network_filesystem_type("cifs"));
    assert!(!is_network_filesystem_type("ext4"));
}

#[derive(Debug, Default)]
struct MemoryAttemptStore {
    attempts: std::sync::Mutex<
        std::collections::HashMap<(String, EbookPublicationAttemptId), EbookPublicationAttempt>,
    >,
    active: std::sync::Mutex<std::collections::HashMap<String, EbookPublicationAttemptId>>,
    busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

#[derive(Debug)]
struct MemoryLease(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl PublicationAttemptLease for MemoryLease {}

impl Drop for MemoryLease {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

impl PublicationAttemptStore for MemoryAttemptStore {
    fn instance_key(
        &self,
        book_path: &Path,
        edition_id: EditionId,
    ) -> Result<String, PublicationAttemptStoreError> {
        Ok(format!("{}#{edition_id}", book_path.display()))
    }

    fn acquire(
        &self,
        _instance_key: &str,
    ) -> Result<Box<dyn PublicationAttemptLease>, PublicationAttemptStoreError> {
        if self
            .busy
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
            )
            .is_err()
        {
            return Err(PublicationAttemptStoreError::Busy);
        }
        Ok(Box::new(MemoryLease(self.busy.clone())))
    }

    fn load_active(
        &self,
        instance_key: &str,
    ) -> Result<Option<EbookPublicationAttempt>, PublicationAttemptStoreError> {
        let active = self.active.lock().unwrap().get(instance_key).copied();
        active
            .map(|id| self.load_attempt(instance_key, id))
            .transpose()
    }

    fn load_attempt(
        &self,
        instance_key: &str,
        attempt: EbookPublicationAttemptId,
    ) -> Result<EbookPublicationAttempt, PublicationAttemptStoreError> {
        self.attempts
            .lock()
            .unwrap()
            .get(&(instance_key.to_owned(), attempt))
            .cloned()
            .ok_or(PublicationAttemptStoreError::Missing)
    }

    fn save(&self, attempt: &EbookPublicationAttempt) -> Result<(), PublicationAttemptStoreError> {
        self.attempts
            .lock()
            .unwrap()
            .insert((attempt.instance_key.clone(), attempt.id), attempt.clone());
        Ok(())
    }

    fn set_active(
        &self,
        attempt: &EbookPublicationAttempt,
    ) -> Result<(), PublicationAttemptStoreError> {
        self.active
            .lock()
            .unwrap()
            .insert(attempt.instance_key.clone(), attempt.id);
        Ok(())
    }

    fn clear_active(
        &self,
        instance_key: &str,
        attempt: EbookPublicationAttemptId,
    ) -> Result<(), PublicationAttemptStoreError> {
        let mut active = self.active.lock().unwrap();
        match active.get(instance_key).copied() {
            Some(current) if current == attempt => {
                active.remove(instance_key);
                Ok(())
            }
            Some(_) => Err(PublicationAttemptStoreError::ActiveMismatch),
            None => Ok(()),
        }
    }
}

#[test]
fn in_memory_adapter_can_be_injected_as_the_store_trait() {
    let store: std::sync::Arc<dyn PublicationAttemptStore> =
        std::sync::Arc::new(MemoryAttemptStore::default());
    let book = Path::new("/memory/book.md");
    let edition = EditionId::new();
    let key = store.instance_key(book, edition).unwrap();
    let _lease = store.acquire(&key).unwrap();
    let attempt = attempt(key.clone(), edition);
    store.save(&attempt).unwrap();
    store.set_active(&attempt).unwrap();
    assert_eq!(store.load_active(&key).unwrap().unwrap().id, attempt.id);
}

#[test]
fn store_root_inside_the_book_folder_is_rejected() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    fs::create_dir(&folder).unwrap();
    let book = folder.join("book.md");
    fs::write(&book, "book").unwrap();
    let store = LocalPublicationAttemptStore::new(folder.join(".attempts")).unwrap();
    let error = store.ensure_outside_book(&book).unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptStoreError::UnsupportedLocation(_)
    ));
}

#[test]
fn store_root_that_contains_the_book_folder_is_rejected() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    fs::create_dir(&folder).unwrap();
    let book = folder.join("book.md");
    fs::write(&book, "book").unwrap();
    let store = LocalPublicationAttemptStore::new(temp.path().to_path_buf()).unwrap();
    let error = store.ensure_outside_book(&book).unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptStoreError::UnsupportedLocation(_)
    ));
}

#[test]
fn store_root_through_missing_dotdot_is_rejected() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    fs::create_dir(&folder).unwrap();
    let book = folder.join("book.md");
    fs::write(&book, "book").unwrap();
    let root = temp
        .path()
        .join("missing-sibling")
        .join("..")
        .join("book")
        .join(".attempts");
    let store = LocalPublicationAttemptStore::new(root).unwrap();
    let error = store.ensure_outside_book(&book).unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptStoreError::UnsupportedLocation(_)
    ));
}

#[cfg(unix)]
#[test]
fn store_root_through_symlink_with_missing_child_is_rejected() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    fs::create_dir(&folder).unwrap();
    let book = folder.join("book.md");
    fs::write(&book, "book").unwrap();
    let link = temp.path().join("book-link");
    std::os::unix::fs::symlink(&folder, &link).unwrap();
    let store = LocalPublicationAttemptStore::new(link.join(".attempts")).unwrap();
    let error = store.ensure_outside_book(&book).unwrap_err();
    assert!(matches!(
        error,
        PublicationAttemptStoreError::UnsupportedLocation(_)
    ));
}
