//! In-process ownership of running operations.
//!
//! Durable lifecycle belongs to the operation spine; this registry is the separate fact of
//! "what is running here right now, and how do I stop it". Both managers hold one so a live
//! request is never reconstructed from disk and a stop always has exactly one owner.
//!
//! **Lock order: this registry first, then the chapter registry. Never the reverse.** The
//! compiler does not enforce it and a violation would deadlock rather than error.

use crate::{
    managers::generation_locks::{ChapterGenerationLease, ChapterGenerationLocks},
    resource_access::{
        chapter_operations::OperationStore, translation_provider::CancellationSignal,
    },
    utilities::{
        chapter_operations::{ChapterOperation, OperationId, OperationKind, OperationStatus},
        translation::EditionId,
        translation_chapters::ChapterId,
    },
};
use anyhow::{Result, ensure};
use chrono::Utc;
use std::{collections::HashMap, path::Path, sync::Mutex};

#[derive(Default)]
pub(crate) struct OperationRuns {
    running: Mutex<HashMap<OperationId, CancellationSignal>>,
}

impl OperationRuns {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Take chapter ownership and the stop handle together. Both critical sections are entered
    /// in the same order everywhere, so `cancel` can never observe one without the other.
    pub(crate) fn begin<'a>(
        &'a self,
        locks: &'a ChapterGenerationLocks,
        edition: EditionId,
        chapter: ChapterId,
        id: OperationId,
    ) -> Result<(ChapterGenerationLease<'a>, RunSignal<'a>)> {
        tracing::info!(operation = %id, "operation runs begin waiting registry");
        let mut running = self.running.lock().unwrap();
        tracing::info!(operation = %id, "operation runs begin registry acquired");
        tracing::info!(operation = %id, "operation runs begin chapter lease waiting");
        let owned = locks.acquire(edition, chapter)?;
        tracing::info!(operation = %id, "operation runs begin chapter lease acquired");
        let signal = CancellationSignal::new();
        running.insert(id, signal.clone());
        drop(running);
        Ok((
            owned,
            RunSignal {
                runs: self,
                id,
                signal,
            },
        ))
    }

    /// Stop new dispatch. If this process owns the run, signal it and let the run settle its own
    /// record. If nothing is running, settle the record here. A busy chapter with no handle in
    /// this manager can only belong to another operation, which must be stopped instead.
    pub(crate) fn cancel(
        &self,
        locks: &ChapterGenerationLocks,
        edition: &Path,
        current: ChapterOperation,
    ) -> Result<ChapterOperation> {
        let running = self.running.lock().unwrap();
        match locks.acquire(current.edition_id, current.chapter) {
            Ok(_owned) => {
                drop(running);
                cancel_owned(edition, current)
            }
            Err(_busy) => {
                let signal = running.get(&current.id).cloned();
                drop(running);
                match signal {
                    Some(signal) => {
                        signal.cancel();
                        // The run observes the signal and settles itself; this read only avoids
                        // reporting a progress count older than the record.
                        OperationStore::new(edition).lease()?.load(current.id)
                    }
                    None => anyhow::bail!(
                        "This chapter is busy with another attempt; stop that attempt instead"
                    ),
                }
            }
        }
    }

    pub(crate) fn ids(&self) -> Vec<OperationId> {
        let mut running: Vec<OperationId> = self.running.lock().unwrap().keys().copied().collect();
        running.sort();
        running
    }
}

/// One run's ownership and stop handle. The lease is kept solely so the chapter remains owned
/// for the run's lifetime; dropping the guard releases both facts on every exit path.
pub(crate) struct RunGuard<'a> {
    // Drop order matters: remove the stop handle before releasing the chapter, so a concurrent
    // cancel never sees a free chapter while this run still looks stoppable.
    signal: RunSignal<'a>,
    _owned: ChapterGenerationLease<'a>,
}

impl RunGuard<'_> {
    pub(crate) fn signal(&self) -> &CancellationSignal {
        self.signal.signal()
    }
}

/// The part of a run that is the same for every operation kind: load, validate kind, take
/// ownership, recover a crashed dispatch, disclose an unknown outcome, and decide whether the
/// record is already terminal. Kinds supply their own dispatch and finish behaviour.
pub(crate) enum RunPreparation<'a> {
    Completed {
        guard: RunGuard<'a>,
        operation: ChapterOperation,
    },
    /// Terminal, but each kind maps it to its own outcome. Translation returns
    /// `AlreadyFinished` because supersession is a normal retained history; assessment and
    /// knowledge revision currently refuse it because they have no supersession producer.
    /// A future superseding kind must choose explicitly rather than copy another manager's arm.
    Superseded { operation: ChapterOperation },
    NeedsAcknowledgement {
        guard: RunGuard<'a>,
        operation: ChapterOperation,
        batches: Vec<u32>,
    },
    Ready {
        guard: RunGuard<'a>,
        operation: ChapterOperation,
    },
}

/// Prepare a run without ever holding the edition lease across a provider call. The guard is
/// returned even for `Completed` and `NeedsAcknowledgement` because the caller may still need
/// to publish a derived result or release the chapter only after that write.
pub(crate) fn prepare<'a>(
    runs: &'a OperationRuns,
    locks: &'a ChapterGenerationLocks,
    store: &OperationStore,
    id: OperationId,
    kind: OperationKind,
    label: &str,
) -> Result<RunPreparation<'a>> {
    tracing::info!(operation = %id, "operation prepare lease waiting");
    let mut operation = store.lease_wait()?.load(id)?;
    tracing::info!(operation = %id, "operation prepare lease returned");
    ensure!(operation.kind() == kind, "This operation is not a {label}");
    let (owned, signal) = runs.begin(locks, operation.edition_id, operation.chapter, id)?;
    tracing::info!(operation = %id, "operation prepare chapter ownership acquired");
    let guard = RunGuard {
        signal,
        _owned: owned,
    };
    tracing::info!(operation = %id, "operation prepare recovery checking");
    if let Some(recovered) = store.lease_wait()?.recover(&operation, Utc::now())? {
        operation = recovered;
    }
    tracing::info!(operation = %id, "operation prepare recovery returned");
    if operation.status == OperationStatus::Completed {
        return Ok(RunPreparation::Completed { guard, operation });
    }
    if operation.status == OperationStatus::Superseded {
        return Ok(RunPreparation::Superseded { operation });
    }
    let batches = operation.unacknowledged_unknown();
    if !batches.is_empty() {
        return Ok(RunPreparation::NeedsAcknowledgement {
            guard,
            operation,
            batches,
        });
    }
    Ok(RunPreparation::Ready { guard, operation })
}

/// Return explicitly retryable batches to `Planned` and persist the reset. Completed work is
/// never touched, and unknown outcomes only reset after acknowledgement. `None` means the record
/// was already ready to dispatch.
pub(crate) fn reset_retryable(
    store: &OperationStore,
    operation: &ChapterOperation,
) -> Result<Option<ChapterOperation>> {
    let resumable = operation.resumable_batches();
    if !resumable.iter().any(|index| operation.needs_reset(*index)) {
        return Ok(None);
    }
    let mut reset = operation.clone();
    for index in &resumable {
        if reset.needs_reset(*index) {
            reset.reset_for_retry(*index, Utc::now())?;
        }
    }
    store.lease()?.save(operation, &reset)?;
    Ok(Some(reset))
}

/// Derive the durable outcome from the batches and publish it. One suffix for every kind, so
/// the settlement order cannot drift between managers.
pub(crate) fn settle(
    store: &OperationStore,
    operation: &ChapterOperation,
) -> Result<ChapterOperation> {
    let mut settled = operation.clone();
    settled.settle(Utc::now())?;
    store.lease()?.save(operation, &settled)?;
    Ok(settled)
}

/// Settle a cancellation when the caller already owns the chapter. Called by a live run that
/// observed the signal itself, so it must not try to re-acquire ownership from itself.
pub(crate) fn cancel_owned(edition: &Path, current: ChapterOperation) -> Result<ChapterOperation> {
    let store = OperationStore::new(edition);
    let mut cancelled = current.clone();
    cancelled.request_cancel(Utc::now())?;
    store.lease()?.save(&current, &cancelled)?;
    let mut settled = cancelled.clone();
    settled.settle(Utc::now())?;
    store.lease()?.save(&cancelled, &settled)?;
    Ok(settled)
}

/// One run this process holds. Dropping it clears the registration on every path — success,
/// error and panic — so a finished operation never keeps looking stoppable.
pub(crate) struct RunSignal<'a> {
    runs: &'a OperationRuns,
    id: OperationId,
    signal: CancellationSignal,
}

impl RunSignal<'_> {
    pub(crate) fn signal(&self) -> &CancellationSignal {
        &self.signal
    }
}

impl Drop for RunSignal<'_> {
    fn drop(&mut self) {
        tracing::info!(operation = %self.id, "operation run signal dropping");
        if let Ok(mut running) = self.runs.running.lock() {
            running.remove(&self.id);
        }
        tracing::info!(operation = %self.id, "operation run signal dropped");
    }
}
