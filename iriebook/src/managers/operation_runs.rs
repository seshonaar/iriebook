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
        chapter_operations::{ChapterOperation, OperationId},
        translation::EditionId,
        translation_chapters::ChapterId,
    },
};
use anyhow::Result;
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
        let mut running = self.running.lock().unwrap();
        let owned = locks.acquire(edition, chapter)?;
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
        if let Ok(mut running) = self.runs.running.lock() {
            running.remove(&self.id);
        }
    }
}
