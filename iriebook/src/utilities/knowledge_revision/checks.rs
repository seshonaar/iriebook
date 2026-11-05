//! Pure comparison rules beside the durable knowledge-revision shapes.
//!
//! These rules move with `KnowledgeRevisionBaseline` and `KnowledgeRevisionRecord`; keeping them
//! here means a new baseline field is a compile-visible change in the same module family, not a
//! manager-side copy that can drift.

use super::*;

/// Which baseline facts moved since the proposal was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangedKnowledgeBaseline {
    Knowledge,
    Instructions,
}

impl KnowledgeRevisionBaseline {
    /// Compare the frozen baseline with current durable facts. The knowledge comparison is a
    /// content hash, not merely the file revision: a hand edit that bypassed the revision token
    /// still counts as changed. This rule lives here, beside the shape whose fields it names, so
    /// a new baseline field cannot be forgotten in a manager copy.
    pub fn changed_against(
        &self,
        current_knowledge: Option<&SnapshotId>,
        current_instructions: Option<&SnapshotId>,
    ) -> Vec<ChangedKnowledgeBaseline> {
        let mut changed = Vec::new();
        if self.knowledge.as_ref() != current_knowledge {
            changed.push(ChangedKnowledgeBaseline::Knowledge);
        }
        if self.instructions.as_ref() != current_instructions {
            changed.push(ChangedKnowledgeBaseline::Instructions);
        }
        changed
    }
}

/// The first accepted change whose target no longer equals its frozen baseline entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnowledgeReconciliationConflict {
    pub change: KnowledgeChangeId,
    pub target: KnowledgeId,
}

impl KnowledgeRevisionRecord {
    /// Scan only accepted changes. `None` means every accepted target is still exactly the
    /// baseline entry; the reviewer may rebase onto the current file.
    pub fn reconciliation_conflict(
        &self,
        current: &KnowledgeFile,
    ) -> Option<KnowledgeReconciliationConflict> {
        for change in &self.changes {
            let accepted = self
                .decisions
                .iter()
                .find(|decision| decision.change == change.id)
                .is_some_and(|decision| decision.accepted);
            if !accepted {
                continue;
            }
            for target in change.action.targets() {
                if self.baseline_knowledge.entry(target) != current.entry(target) {
                    return Some(KnowledgeReconciliationConflict {
                        change: change.id,
                        target,
                    });
                }
            }
        }
        None
    }
}
