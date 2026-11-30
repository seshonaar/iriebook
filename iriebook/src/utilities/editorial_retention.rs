//! Pure retention policy for portable editorial history.
//!
//! A clean editor checkpoint is interchangeable with the canonical baseline: it names the
//! same wording already saved in the manuscript, so it holds nothing a reader could lose.
//! Dirty checkpoints are never candidates. Refresh evidence names the checkpoint it observed,
//! so that checkpoint stays even when clean. Snapshots survive while any retained record names
//! them; a snapshot no retained record names is dead weight.
//!
//! Keeping a small number of clean heads tolerates a second idle editor instance without
//! sharing a mutable head. Ordinary open/close history stays bounded instead of growing one
//! dead branch per launch.

use crate::utilities::{editorial::SnapshotId, editorial_drafts::EditorialToken};
use std::{collections::HashSet, time::SystemTime};

/// Clean, unreferenced checkpoints retained beyond a pass. Two leaves room for a second idle
/// editor while still bounding ordinary launches.
pub const RETAINED_CLEAN_CHECKPOINTS: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionCheckpoint {
    pub id: EditorialToken,
    pub dirty: bool,
    pub snapshot_refs: HashSet<SnapshotId>,
    pub bytes: u64,
    pub modified: Option<SystemTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionSnapshot {
    pub id: SnapshotId,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct RetentionFacts {
    pub checkpoints: Vec<RetentionCheckpoint>,
    pub snapshots: Vec<RetentionSnapshot>,
    /// Snapshot references found outside checkpoint files: current state, acceptances,
    /// operations, assessments, knowledge records, before records, Refresh evidence, pending
    /// intents and any future state file that names a snapshot.
    pub external_snapshot_refs: HashSet<SnapshotId>,
    /// Checkpoints named by immutable Refresh evidence.
    pub referenced_checkpoints: HashSet<EditorialToken>,
    /// A pending editorial write requires recovery; retention must not guess around it.
    pub pending: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RetentionPlan {
    pub delete_checkpoints: Vec<RetentionCheckpoint>,
    pub delete_snapshots: Vec<RetentionSnapshot>,
    pub kept_checkpoints: usize,
    pub kept_snapshots: usize,
}

impl RetentionPlan {
    pub fn reclaimed_bytes(&self) -> u64 {
        self.delete_checkpoints
            .iter()
            .map(|checkpoint| checkpoint.bytes)
            .sum::<u64>()
            + self
                .delete_snapshots
                .iter()
                .map(|snapshot| snapshot.bytes)
                .sum::<u64>()
    }

    pub fn is_noop(&self) -> bool {
        self.delete_checkpoints.is_empty() && self.delete_snapshots.is_empty()
    }
}

/// Decide what may be removed. The caller supplies facts read under the book lock; this
/// function never touches the filesystem and never decides that a named checkpoint is stale
/// because of its age alone.
pub fn plan_retention(facts: &RetentionFacts) -> RetentionPlan {
    if facts.pending {
        return RetentionPlan {
            kept_checkpoints: facts.checkpoints.len(),
            kept_snapshots: facts.snapshots.len(),
            ..RetentionPlan::default()
        };
    }

    let mut keep = HashSet::new();
    for checkpoint in &facts.checkpoints {
        if checkpoint.dirty || facts.referenced_checkpoints.contains(&checkpoint.id) {
            keep.insert(checkpoint.id);
        }
    }

    let mut clean: Vec<&RetentionCheckpoint> = facts
        .checkpoints
        .iter()
        .filter(|checkpoint| !keep.contains(&checkpoint.id))
        .collect();
    // Newest first; identity is the deterministic tie-break when a filesystem or checkout
    // gives several heads the same timestamp.
    clean.sort_by(|left, right| {
        right
            .modified
            .cmp(&left.modified)
            .then_with(|| right.id.cmp(&left.id))
    });
    for checkpoint in clean.into_iter().take(RETAINED_CLEAN_CHECKPOINTS) {
        keep.insert(checkpoint.id);
    }

    let mut keep_snapshots = facts.external_snapshot_refs.clone();
    for checkpoint in &facts.checkpoints {
        if keep.contains(&checkpoint.id) {
            keep_snapshots.extend(checkpoint.snapshot_refs.iter().cloned());
        }
    }

    let delete_checkpoints: Vec<RetentionCheckpoint> = facts
        .checkpoints
        .iter()
        .filter(|checkpoint| !keep.contains(&checkpoint.id))
        .cloned()
        .collect();
    let delete_snapshots: Vec<RetentionSnapshot> = facts
        .snapshots
        .iter()
        .filter(|snapshot| !keep_snapshots.contains(&snapshot.id))
        .cloned()
        .collect();

    RetentionPlan {
        kept_checkpoints: keep.len(),
        kept_snapshots: facts.snapshots.len().saturating_sub(delete_snapshots.len()),
        delete_checkpoints,
        delete_snapshots,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn id(value: u128) -> EditorialToken {
        uuid::Uuid::from_u128(value)
    }

    fn snapshot(text: &str) -> SnapshotId {
        SnapshotId::for_text(text)
    }

    fn checkpoint(
        value: u128,
        dirty: bool,
        refs: &[SnapshotId],
        modified: u64,
    ) -> RetentionCheckpoint {
        RetentionCheckpoint {
            id: id(value),
            dirty,
            snapshot_refs: refs.iter().cloned().collect(),
            bytes: 10,
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(modified)),
        }
    }

    fn snapshot_fact(id: SnapshotId, bytes: u64) -> RetentionSnapshot {
        RetentionSnapshot { id, bytes }
    }

    #[test]
    fn dirty_and_evidence_named_checkpoints_always_survive() {
        let dirty = snapshot("dirty");
        let reviewed = snapshot("reviewed");
        let newest = snapshot("newest");
        let older = snapshot("older");
        let dead = snapshot("dead");
        let facts = RetentionFacts {
            checkpoints: vec![
                checkpoint(1, true, std::slice::from_ref(&dirty), 1),
                checkpoint(2, false, std::slice::from_ref(&reviewed), 2),
                checkpoint(3, false, std::slice::from_ref(&newest), 10),
                checkpoint(4, false, std::slice::from_ref(&older), 5),
                checkpoint(5, false, std::slice::from_ref(&dead), 1),
            ],
            snapshots: vec![
                snapshot_fact(dirty.clone(), 1),
                snapshot_fact(reviewed.clone(), 1),
                snapshot_fact(newest.clone(), 1),
                snapshot_fact(older.clone(), 1),
                snapshot_fact(dead.clone(), 1),
            ],
            external_snapshot_refs: HashSet::new(),
            referenced_checkpoints: [id(2)].into_iter().collect(),
            pending: false,
        };

        let plan = plan_retention(&facts);

        assert_eq!(
            plan.delete_checkpoints
                .iter()
                .map(|entry| entry.id)
                .collect::<Vec<_>>(),
            vec![id(5)]
        );
        assert_eq!(
            plan.delete_snapshots
                .iter()
                .map(|entry| entry.id.clone())
                .collect::<Vec<_>>(),
            vec![dead]
        );
        assert!(plan.reclaimed_bytes() > 0);
    }

    #[test]
    fn external_references_keep_a_snapshot_no_checkpoint_names() {
        let state = snapshot("state");
        let operation = snapshot("operation");
        let dead = snapshot("dead");
        let facts = RetentionFacts {
            checkpoints: Vec::new(),
            snapshots: vec![
                snapshot_fact(state.clone(), 3),
                snapshot_fact(operation.clone(), 4),
                snapshot_fact(dead.clone(), 5),
            ],
            external_snapshot_refs: [state, operation].into_iter().collect(),
            referenced_checkpoints: HashSet::new(),
            pending: false,
        };

        let plan = plan_retention(&facts);

        assert_eq!(
            plan.delete_snapshots
                .iter()
                .map(|entry| entry.id.clone())
                .collect::<Vec<_>>(),
            vec![dead]
        );
        assert_eq!(plan.reclaimed_bytes(), 5);
    }

    #[test]
    fn a_pending_write_removes_nothing() {
        let kept = snapshot("kept");
        let facts = RetentionFacts {
            checkpoints: vec![checkpoint(1, false, std::slice::from_ref(&kept), 1)],
            snapshots: vec![snapshot_fact(kept, 1)],
            external_snapshot_refs: HashSet::new(),
            referenced_checkpoints: HashSet::new(),
            pending: true,
        };

        let plan = plan_retention(&facts);

        assert!(plan.is_noop());
        assert_eq!(plan.kept_checkpoints, 1);
        assert_eq!(plan.kept_snapshots, 1);
    }
}
