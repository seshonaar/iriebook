//! The kind-parameterised read/control surface shared by every operation manager.
//!
//! Managers delegate here instead of copying recovery, acknowledgement, cancellation and
//! ordering rules. The surface owns no kind-specific dispatch or result shaping; it only
//! enforces the kind discriminator and the shared durable-operation rules.

use crate::resource_access::translation_store::TranslationLockBusy;
use crate::{
    managers::{generation_locks::ChapterGenerationLocks, operation_runs::OperationRuns},
    resource_access::chapter_operations::OperationStore,
    utilities::chapter_operations::{ChapterOperation, OperationId, OperationKind},
};
use anyhow::{Result, ensure};
use chrono::Utc;
use std::path::Path;

fn label(kind: OperationKind) -> &'static str {
    match kind {
        OperationKind::TranslateChapter => "translation",
        OperationKind::AssessChapter => "assessment",
        OperationKind::ReviseKnowledge => "knowledge revision",
        OperationKind::SourceUpdate => "source update",
    }
}

fn ensure_kind(operation: &ChapterOperation, kind: OperationKind) -> Result<()> {
    ensure!(
        operation.kind() == kind,
        "This operation is not a {}",
        label(kind)
    );
    Ok(())
}

/// A plain read: no recovery, no writes and no writer lease. It enforces the kind
/// discriminator. Progress display uses this rather than `inspect`: an in-flight dispatch
/// marker is indistinguishable from a crashed one, and recovery belongs to the inspect path.
pub(crate) fn read(
    edition: &Path,
    id: OperationId,
    kind: OperationKind,
) -> Result<ChapterOperation> {
    let operation = OperationStore::new(edition).read(id)?;
    ensure_kind(&operation, kind)?;
    Ok(operation)
}

/// Disclose an unknown outcome first, but only when no live run owns the chapter. Recovering
/// is a write, so the reader briefly takes chapter ownership; a live run keeps its record
/// untouched and "dispatched" remains truthful.
pub(crate) fn inspect(
    edition: &Path,
    id: OperationId,
    kind: OperationKind,
    locks: &ChapterGenerationLocks,
) -> Result<ChapterOperation> {
    let operation = read(edition, id, kind)?;
    let Ok(_owned) = locks.acquire(operation.edition_id, operation.chapter) else {
        return Ok(operation);
    };
    let store = OperationStore::new(edition);
    if !store.has_pending(id)? {
        return Ok(operation);
    }
    let lease = match store.lease() {
        Ok(lease) => lease,
        // A projection read stays readable while another operation holds the writer
        // lease; recovery is retried by the next inspection or settled event.
        Err(error) if error.downcast_ref::<TranslationLockBusy>().is_some() => {
            return Ok(operation);
        }
        Err(error) => return Err(error),
    };
    match lease.recover(&operation, Utc::now())? {
        Some(recovered) => Ok(recovered),
        None => Ok(operation),
    }
}

/// Every attempt of one kind this edition remembers, newest first. Creation time is the
/// primary order; operation identity is the tie-break so the top of this list and a
/// latest-operation lookup cannot name different records.
pub(crate) fn listing(edition: &Path, kind: OperationKind) -> Result<Vec<ChapterOperation>> {
    let mut operations: Vec<ChapterOperation> = OperationStore::new(edition)
        .list()?
        .into_iter()
        .filter(|operation| operation.kind() == kind)
        .collect();
    operations.sort_by(|left, right| {
        right
            .created_at
            .cmp(&left.created_at)
            .then(right.id.cmp(&left.id))
    });
    Ok(operations)
}

pub(crate) fn operations(
    edition: &Path,
    kind: OperationKind,
    locks: &ChapterGenerationLocks,
) -> Result<Vec<ChapterOperation>> {
    let mut operations = listing(edition, kind)?;
    for operation in &mut operations {
        *operation = inspect(edition, operation.id, kind, locks)?;
    }
    Ok(operations)
}

/// Record that a human accepted the possible cost of a batch whose outcome is unknown.
/// Nothing is resent here; this only unlocks an explicit retry. Recovery may write, so the
/// caller must own the chapter.
pub(crate) fn acknowledge(
    edition: &Path,
    id: OperationId,
    batches: &[u32],
    kind: OperationKind,
    locks: &ChapterGenerationLocks,
) -> Result<ChapterOperation> {
    let store = OperationStore::new(edition);
    let mut operation = store.lease()?.load(id)?;
    ensure_kind(&operation, kind)?;
    let _owned = locks.acquire(operation.edition_id, operation.chapter)?;
    if let Some(recovered) = store.lease()?.recover(&operation, Utc::now())? {
        operation = recovered;
    }
    let mut acknowledged = operation.clone();
    for index in batches {
        acknowledged.acknowledge_unknown(*index, Utc::now())?;
    }
    store.lease()?.save(&operation, &acknowledged)?;
    Ok(acknowledged)
}

/// Stop new dispatch. If this process owns the run, it observes the signal and settles
/// itself; otherwise the record is settled here. Writing during a live run would invalidate
/// the revision it holds.
pub(crate) fn cancel(
    edition: &Path,
    id: OperationId,
    kind: OperationKind,
    runs: &OperationRuns,
    locks: &ChapterGenerationLocks,
) -> Result<ChapterOperation> {
    let store = OperationStore::new(edition);
    let current = store.lease()?.load(id)?;
    ensure_kind(&current, kind)?;
    runs.cancel(locks, edition, current)
}

/// What this process is running right now, and the handle that stops it.
pub(crate) fn running_operations(runs: &OperationRuns) -> Vec<OperationId> {
    runs.ids()
}
