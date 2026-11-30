//! Orchestrates one editorial-history retention pass.
//!
//! Facts and deletion belong to resource access; the keep/remove decision belongs to the pure
//! policy in `utilities::editorial_retention`. This manager only holds the book lease across
//! both, so no writer can add a reference between inspection and deletion.

use crate::{
    resource_access::editorial_store::EditorialStore,
    utilities::{
        editorial_drafts::EditorialToken,
        editorial_retention::{RetentionPlan, plan_retention},
    },
};
use anyhow::Result;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionReport {
    pub deleted_checkpoints: usize,
    pub deleted_snapshots: usize,
    pub reclaimed_bytes: u64,
    pub kept_checkpoints: usize,
    pub kept_snapshots: usize,
    pub skipped: Option<String>,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct EditorialRetentionManager;

impl EditorialRetentionManager {
    /// Run one pass under the edition's writer lock. A pending editorial write is never
    /// cleaned around; it is reported as skipped so recovery remains the only decision maker.
    pub fn cleanup(&self, edition: &Path) -> Result<RetentionReport> {
        self.cleanup_protected(edition, &[])
    }

    /// Same pass while naming branch heads that must survive: an active session's clean head
    /// is newer than the retained history but must never be a deletion candidate.
    pub fn cleanup_protected(
        &self,
        edition: &Path,
        protected: &[EditorialToken],
    ) -> Result<RetentionReport> {
        let lease = EditorialStore::lease(edition)?;
        let mut facts = lease.retention_facts()?;
        facts
            .referenced_checkpoints
            .extend(protected.iter().copied());
        if facts.pending {
            return Ok(RetentionReport {
                deleted_checkpoints: 0,
                deleted_snapshots: 0,
                reclaimed_bytes: 0,
                kept_checkpoints: facts.checkpoints.len(),
                kept_snapshots: facts.snapshots.len(),
                skipped: Some("pending editorial write".into()),
            });
        }

        let plan = plan_retention(&facts);
        lease.apply_retention(&plan)?;
        Ok(report(plan))
    }
}

fn report(plan: RetentionPlan) -> RetentionReport {
    RetentionReport {
        deleted_checkpoints: plan.delete_checkpoints.len(),
        deleted_snapshots: plan.delete_snapshots.len(),
        reclaimed_bytes: plan.reclaimed_bytes(),
        kept_checkpoints: plan.kept_checkpoints,
        kept_snapshots: plan.kept_snapshots,
        skipped: None,
    }
}
