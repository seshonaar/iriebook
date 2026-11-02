//! Durable translation operation storage.
//!
//! Plans, write-ahead dispatch markers and immutable outputs live under the edition's
//! portable `.iriebook/translation/operations` folder. Ordering is the whole point of
//! this adapter: the intent to dispatch is durable before a request can leave, and a
//! completed output is durable before a batch is marked complete.

use crate::{
    resource_access::{
        editorial_store::EditorialStore,
        translation_store::{
            TranslationWriteLock, atomic_write, lock, read_manifest, state_folder,
        },
    },
    utilities::{
        editorial::Snapshot,
        translation_operations::{
            BatchOutcome, OPERATION_FORMAT_VERSION, OperationId, TokenUsage, TranslationOperation,
        },
    },
};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

const PARTS: &[&str] = &[".iriebook", "translation", "operations"];
const RECORD: &str = "operation.json";
const PENDING: &str = "pending-dispatch.json";

/// Write-ahead record written before a request may leave this machine.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DispatchMarker {
    batch: u32,
    started_at: DateTime<Utc>,
    request_digest: String,
}

pub struct OperationStore {
    edition: PathBuf,
}

impl OperationStore {
    pub fn new(edition: impl Into<PathBuf>) -> Self {
        Self {
            edition: edition.into(),
        }
    }

    /// Exclusive writer ownership over all translation state for this edition. Shared
    /// with editorial writes, so generation and settlement never interleave.
    pub fn lease(&self) -> Result<OperationLease<'_>> {
        let root = state_folder(&self.edition, &[".iriebook"], false)?
            .context("Edition storage is missing")?;
        let guard = lock(&root)?;
        Ok(OperationLease {
            store: self,
            _lock: guard,
        })
    }

    /// Listing reads several folders, so it takes the same writer lock as a
    /// transition instead of observing a half-published plan.
    pub fn list(&self) -> Result<Vec<TranslationOperation>> {
        self.lease()?.list()
    }

    fn root(&self, create: bool) -> Result<Option<PathBuf>> {
        state_folder(&self.edition, PARTS, create)
    }

    fn read(&self, folder: &Path) -> Result<TranslationOperation> {
        let operation: TranslationOperation =
            read_manifest(&folder.join(RECORD), OPERATION_FORMAT_VERSION)?
                .context("Operation record is missing; preserve the folder and reconcile")?;
        operation.validate()?;
        Ok(operation)
    }
}

/// Journal files are created on first write and replaced afterwards, unlike records,
/// which must already exist before a transition may replace them.
fn write_journal(path: &Path, value: &impl Serialize) -> Result<()> {
    let replace = fs::symlink_metadata(path).is_ok();
    atomic_write(path, value, replace)
}

pub struct OperationLease<'a> {
    store: &'a OperationStore,
    _lock: TranslationWriteLock,
}

impl OperationLease<'_> {
    pub fn save_new(&self, operation: &TranslationOperation) -> Result<()> {
        operation.validate()?;
        let folder = self
            .folder(operation.id, true)?
            .context("Missing storage")?;
        atomic_write(&folder.join(RECORD), operation, false)
            .context("Failed to publish a new operation plan")
    }

    pub fn list(&self) -> Result<Vec<TranslationOperation>> {
        let Some(root) = self.store.root(false)? else {
            return Ok(Vec::new());
        };
        let mut operations = Vec::new();
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let Ok(id) = OperationId::try_from(name) else {
                continue;
            };
            operations.push(self.store.read(&root.join(id.to_string()))?);
        }
        operations.sort_by_key(|operation| operation.created_at);
        Ok(operations)
    }

    /// Persist immutable text an operation references (instructions, baselines).
    pub fn store_snapshot(&self, text: &str) -> Result<crate::utilities::editorial::SnapshotId> {
        let snapshot = Snapshot::new(text.to_string());
        EditorialStore::write_snapshots_locked(
            &self.store.edition,
            std::slice::from_ref(&snapshot),
        )?;
        Ok(snapshot.id)
    }

    pub fn load(&self, id: OperationId) -> Result<TranslationOperation> {
        let folder = self
            .folder(id, false)?
            .context("Operation does not exist in this edition")?;
        self.store.read(&folder)
    }

    /// Publish one durable transition. The expected record must still be on disk, and a
    /// transition always names a fresh revision, so stale writers cannot overwrite.
    pub fn save(
        &self,
        expected: &TranslationOperation,
        updated: &TranslationOperation,
    ) -> Result<()> {
        ensure!(
            expected.id == updated.id,
            "An operation transition cannot change identity"
        );
        ensure!(
            updated.revision != expected.revision,
            "An operation transition must name a fresh revision"
        );
        updated.validate()?;
        let folder = self.folder(updated.id, true)?.context("Missing storage")?;
        let path = folder.join(RECORD);
        let current: Option<TranslationOperation> = read_manifest(&path, OPERATION_FORMAT_VERSION)?;
        ensure!(
            current.as_ref() == Some(expected),
            "Operation record changed since it was loaded; reload and reconcile explicitly"
        );
        atomic_write(&path, updated, true)
    }

    /// Durably announce a dispatch, then record it. A crash between the two leaves a
    /// marker without a dispatched batch, which recovery treats as never sent.
    pub fn dispatch(
        &self,
        current: &TranslationOperation,
        index: u32,
        request_digest: impl Into<String>,
        at: DateTime<Utc>,
    ) -> Result<TranslationOperation> {
        let request_digest = request_digest.into();
        let mut updated = current.clone();
        updated.dispatch(index, request_digest.clone(), at)?;
        let folder = self.folder(current.id, true)?.context("Missing storage")?;
        let marker = DispatchMarker {
            batch: index,
            started_at: at,
            request_digest,
        };
        write_journal(&folder.join(PENDING), &marker)
            .context("Failed to record the dispatch marker")?;
        self.save(current, &updated)?;
        Ok(updated)
    }

    /// Publish the immutable output first, then mark the batch complete, then drop the
    /// marker. A crash in between is disclosed as an unknown outcome rather than retried.
    pub fn record_output(
        &self,
        current: &TranslationOperation,
        index: u32,
        text: &str,
        usage: Option<TokenUsage>,
        at: DateTime<Utc>,
    ) -> Result<TranslationOperation> {
        let snapshot = Snapshot::new(text.to_string());
        EditorialStore::write_snapshots_locked(
            &self.store.edition,
            std::slice::from_ref(&snapshot),
        )?;
        let mut updated = current.clone();
        updated.complete_batch(index, snapshot.id.clone(), usage, at)?;
        self.save(current, &updated)?;
        self.clear_pending(current.id)?;
        Ok(updated)
    }

    /// Publish a rejected response as immutable evidence before recording the rejection, so
    /// nothing a model produced is silently discarded.
    pub fn record_rejection(
        &self,
        current: &TranslationOperation,
        index: u32,
        text: &str,
        detail: impl Into<String>,
        at: DateTime<Utc>,
    ) -> Result<TranslationOperation> {
        let snapshot = Snapshot::new(text.to_string());
        EditorialStore::write_snapshots_locked(
            &self.store.edition,
            std::slice::from_ref(&snapshot),
        )?;
        let mut updated = current.clone();
        updated.reject_batch(index, snapshot.id, detail, at)?;
        self.save(current, &updated)?;
        self.clear_pending(current.id)?;
        Ok(updated)
    }

    pub fn record_failure(
        &self,
        current: &TranslationOperation,
        index: u32,
        detail: impl Into<String>,
        at: DateTime<Utc>,
    ) -> Result<TranslationOperation> {
        let mut updated = current.clone();
        updated.fail_batch(index, detail, at)?;
        self.save(current, &updated)?;
        self.clear_pending(current.id)?;
        Ok(updated)
    }

    /// Startup recovery. A dispatched batch behind a surviving marker may already have
    /// run and been billed, so it becomes `OutcomeUnknown` and needs explicit
    /// acknowledgement before any resubmission.
    pub fn recover(
        &self,
        current: &TranslationOperation,
        at: DateTime<Utc>,
    ) -> Result<Option<TranslationOperation>> {
        let Some(marker) = self.read_pending(current.id)? else {
            return Ok(None);
        };
        if matches!(
            current.batch(marker.batch)?.outcome,
            BatchOutcome::Dispatched { .. }
        ) {
            let mut updated = current.clone();
            updated.recover_unknown(marker.batch, at)?;
            self.save(current, &updated)?;
            self.clear_pending(current.id)?;
            return Ok(Some(updated));
        }
        // The marker never reached the record, so the request was never sent: dropping
        // it is honest, and the batch stays resumable.
        self.clear_pending(current.id)?;
        Ok(None)
    }

    fn read_pending(&self, id: OperationId) -> Result<Option<DispatchMarker>> {
        let Some(folder) = self.folder(id, false)? else {
            return Ok(None);
        };
        let path = folder.join(PENDING);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
            Ok(_) => {
                let bytes = fs::read(&path)?;
                Ok(Some(serde_json::from_slice(&bytes).with_context(|| {
                    format!("Invalid dispatch marker: {}", path.display())
                })?))
            }
        }
    }

    fn clear_pending(&self, id: OperationId) -> Result<()> {
        let Some(folder) = self.folder(id, false)? else {
            return Ok(());
        };
        match fs::remove_file(folder.join(PENDING)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    fn folder(&self, id: OperationId, create: bool) -> Result<Option<PathBuf>> {
        ensure!(!id.is_nil(), "Operation identity must not be nil");
        let Some(root) = self.store.root(create)? else {
            return Ok(None);
        };
        let folder = root.join(id.to_string());
        match fs::symlink_metadata(&folder) {
            Ok(metadata) => ensure!(
                metadata.file_type().is_dir(),
                "Operation storage must be a directory, not a symlink: {}",
                folder.display()
            ),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if !create {
                    return Ok(None);
                }
                fs::create_dir(&folder)?;
                #[cfg(unix)]
                fs::File::open(&root)?.sync_all()?;
            }
            Err(error) => return Err(error.into()),
        }
        Ok(Some(folder))
    }
}
