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
            TranslationLockBusy, TranslationWriteLock, atomic_write, lock_tagged, read_manifest,
            state_folder,
        },
    },
    utilities::{
        chapter_operations::{BatchOutcome, ChapterOperation, OperationId, TokenUsage},
        editorial::Snapshot,
    },
};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::time::Duration;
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
        self.lease_tagged("operation-store")
    }

    /// Tagged form used by a run that needs the lock trace attributed to its operation.
    pub fn lease_tagged(&self, tag: &str) -> Result<OperationLease<'_>> {
        tracing::info!(tag, "operation writer lease opening for {}", tag);
        let root = state_folder(&self.edition, &[".iriebook"], false)?
            .context("Edition storage is missing")?;
        tracing::info!(tag, "operation writer lease root ready for {}", tag);
        let guard = lock_tagged(&root, tag)?;
        tracing::info!(tag, "operation writer lease acquired for {}", tag);
        Ok(OperationLease {
            store: self,
            _lock: guard,
        })
    }

    /// A run start may arrive while a short editor operation holds the writer lease.
    /// Wait up to two seconds for that transient holder instead of turning a normal
    /// collision into a failed run before any dispatch. Other storage errors return
    /// immediately.
    pub fn lease_wait(&self) -> Result<OperationLease<'_>> {
        self.lease_wait_tagged("operation-store")
    }

    /// Tagged waiting lease for a run transition that can lose a short read/write race.
    pub fn lease_wait_tagged(&self, tag: &str) -> Result<OperationLease<'_>> {
        const ATTEMPTS: usize = 200;
        for attempt in 0..ATTEMPTS {
            match self.lease_tagged(tag) {
                Ok(lease) => return Ok(lease),
                Err(error)
                    if error.downcast_ref::<TranslationLockBusy>().is_some()
                        && attempt + 1 < ATTEMPTS =>
                {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => return Err(error),
            }
        }
        unreachable!("lease_wait returns on success or a non-retryable/terminal error")
    }

    /// Read the last atomically published record without taking writer ownership. Every
    /// operation record is replaced by atomic rename, so a reader sees a whole old or new
    /// record; a plain read must not make the editor wait behind a view projection.
    pub fn read(&self, id: OperationId) -> Result<ChapterOperation> {
        self.read_optional(id)?
            .context("Operation does not exist in this edition")
    }

    /// Optional form of [`Self::read`], for gates that must distinguish absence from an
    /// unreadable record.
    pub fn read_optional(&self, id: OperationId) -> Result<Option<ChapterOperation>> {
        let Some(folder) = self.folder(id, false)? else {
            return Ok(None);
        };
        self.read_record_optional(&folder)
    }

    /// List published records without taking writer ownership. A plan folder is created
    /// before its record, so an in-progress publish can be visible without a record; skip
    /// that folder rather than reporting a half-published plan. The next read includes it.
    pub fn list(&self) -> Result<Vec<ChapterOperation>> {
        let Some(root) = self.root(false)? else {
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
            if let Some(operation) = self.read_optional(id)? {
                operations.push(operation);
            }
        }
        operations.sort_by_key(|operation| operation.created_at);
        Ok(operations)
    }

    /// Whether a dispatch marker is present. Callers that only need a plain read can check
    /// this without taking the writer lease; recovery itself still takes it.
    pub fn has_pending(&self, id: OperationId) -> Result<bool> {
        let Some(folder) = self.folder(id, false)? else {
            return Ok(false);
        };
        Ok(folder.join(PENDING).try_exists()?)
    }

    fn root(&self, create: bool) -> Result<Option<PathBuf>> {
        state_folder(&self.edition, PARTS, create)
    }

    fn folder(&self, id: OperationId, create: bool) -> Result<Option<PathBuf>> {
        ensure!(!id.is_nil(), "Operation identity must not be nil");
        let Some(root) = self.root(create)? else {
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

    fn read_record(&self, folder: &Path) -> Result<ChapterOperation> {
        self.read_record_optional(folder)?
            .context("Operation record is missing; preserve the folder and reconcile")
    }

    /// Distinguish an absent operation folder or record from an unreadable one. A caller that
    /// may refuse on absence (the assessment gate) must not turn a decoding or permission error
    /// into "the operation does not exist".
    fn read_record_optional(&self, folder: &Path) -> Result<Option<ChapterOperation>> {
        let Some(operation) = read_manifest::<ChapterOperation>(&folder.join(RECORD))? else {
            return Ok(None);
        };
        operation.validate()?;
        Ok(Some(operation))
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

impl Drop for OperationLease<'_> {
    fn drop(&mut self) {
        tracing::info!(edition = %self.store.edition.display(), "operation writer lease dropping");
    }
}

impl OperationLease<'_> {
    pub fn save_new(&self, operation: &ChapterOperation) -> Result<()> {
        operation.validate()?;
        let folder = self
            .store
            .folder(operation.id, true)?
            .context("Missing storage")?;
        atomic_write(&folder.join(RECORD), operation, false)
            .context("Failed to publish a new operation plan")
    }

    pub fn list(&self) -> Result<Vec<ChapterOperation>> {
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
            operations.push(self.store.read_record(&root.join(id.to_string()))?);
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

    pub fn load(&self, id: OperationId) -> Result<ChapterOperation> {
        self.load_optional(id)?
            .context("Operation does not exist in this edition")
    }

    /// Read one operation when present, without turning an unreadable record into absence.
    pub fn load_optional(&self, id: OperationId) -> Result<Option<ChapterOperation>> {
        let Some(folder) = self.store.folder(id, false)? else {
            return Ok(None);
        };
        self.store.read_record_optional(&folder)
    }

    /// Publish one durable transition. The expected record must still be on disk, and a
    /// transition always names a fresh revision, so stale writers cannot overwrite.
    pub fn save(&self, expected: &ChapterOperation, updated: &ChapterOperation) -> Result<()> {
        ensure!(
            expected.id == updated.id,
            "An operation transition cannot change identity"
        );
        ensure!(
            updated.revision != expected.revision,
            "An operation transition must name a fresh revision"
        );
        updated.validate()?;
        let folder = self
            .store
            .folder(updated.id, true)?
            .context("Missing storage")?;
        let path = folder.join(RECORD);
        let current: Option<ChapterOperation> = read_manifest(&path)?;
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
        current: &ChapterOperation,
        index: u32,
        request_digest: impl Into<String>,
        at: DateTime<Utc>,
    ) -> Result<ChapterOperation> {
        let request_digest = request_digest.into();
        let mut updated = current.clone();
        updated.dispatch(index, request_digest.clone(), at)?;
        let folder = self
            .store
            .folder(current.id, true)?
            .context("Missing storage")?;
        let marker = DispatchMarker {
            batch: index,
            started_at: at,
            request_digest,
        };
        tracing::info!(operation = %current.id, batch = index, "operation dispatch marker writing");
        write_journal(&folder.join(PENDING), &marker)
            .context("Failed to record the dispatch marker")?;
        tracing::info!(operation = %current.id, batch = index, "operation dispatch marker written");
        tracing::info!(operation = %current.id, batch = index, "operation dispatch record writing");
        self.save(current, &updated)?;
        tracing::info!(operation = %current.id, batch = index, "operation dispatch record written");
        Ok(updated)
    }

    /// Publish the immutable output first, then mark the batch complete, then drop the
    /// marker. A crash in between is disclosed as an unknown outcome rather than retried.
    pub fn record_output(
        &self,
        current: &ChapterOperation,
        index: u32,
        text: &str,
        usage: Option<TokenUsage>,
        at: DateTime<Utc>,
    ) -> Result<ChapterOperation> {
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
        current: &ChapterOperation,
        index: u32,
        text: &str,
        detail: impl Into<String>,
        at: DateTime<Utc>,
    ) -> Result<ChapterOperation> {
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
        current: &ChapterOperation,
        index: u32,
        detail: impl Into<String>,
        at: DateTime<Utc>,
    ) -> Result<ChapterOperation> {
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
        current: &ChapterOperation,
        at: DateTime<Utc>,
    ) -> Result<Option<ChapterOperation>> {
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
        let Some(folder) = self.store.folder(id, false)? else {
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
        let Some(folder) = self.store.folder(id, false)? else {
            return Ok(());
        };
        match fs::remove_file(folder.join(PENDING)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }
}
