//! Approval and reconciliation for reviewed knowledge revision.
//!
//! Approval is a workflow: it checks that the review still matches its baseline, applies all
//! accepted items in one publication, and preserves an intent that a crash can finish. It lives
//! beside the planner because it consumes the same record and store, but is separate so the
//! planning/run path does not carry publication policy.

use super::TranslationKnowledgeRevisionManager;
use crate::{
    managers::{
        translation_guidance::TranslationGuidanceManager,
        translation_knowledge::TranslationKnowledgeManager,
    },
    resource_access::{
        knowledge_revision_store::KnowledgeRevisionStore, translation_knowledge::KnowledgeStore,
    },
    utilities::{
        chapter_operations::{OperationId, OperationKind, OperationStatus},
        editorial::SnapshotId,
        knowledge_revision::{
            KnowledgeChangeAction, KnowledgeChangeId, KnowledgeDecision, KnowledgeReconciliation,
            KnowledgeRevisionRecord, KnowledgeRevisionStatus, PendingKnowledgeApplication,
            RevisionOrigin, apply_changes,
        },
        translation_knowledge::{KnowledgeFile, KnowledgeId},
    },
};
use anyhow::{Result, ensure};
use chrono::Utc;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangedKnowledgeBaseline {
    Knowledge,
    Instructions,
}

#[derive(Debug)]
pub enum KnowledgeRevisionApproval {
    Applied {
        record: KnowledgeRevisionRecord,
        knowledge: KnowledgeFile,
    },
    NoChange {
        record: KnowledgeRevisionRecord,
    },
    AlreadyFinished {
        record: KnowledgeRevisionRecord,
    },
    /// Another proposal for the same acceptance already finished. Its publication stands; this
    /// proposal is retained but cannot be approved into a second lesson.
    AlreadyLearned {
        record: KnowledgeRevisionRecord,
    },
    /// The knowledge or instructions moved after the proposal. Nothing was written; the reviewer
    /// must explicitly reconcile against the newer state.
    NeedsReconciliation {
        record: KnowledgeRevisionRecord,
        changed: Vec<ChangedKnowledgeBaseline>,
    },
    /// Reconciliation found an accepted change whose target no longer matches the baseline
    /// entry. Nothing was written.
    Conflict {
        record: KnowledgeRevisionRecord,
        change: KnowledgeChangeId,
        target: KnowledgeId,
    },
}

impl TranslationKnowledgeRevisionManager {
    /// Record the whole decision set. Nothing is published here.
    pub fn decide(
        &self,
        edition: &Path,
        id: OperationId,
        decisions: &[KnowledgeDecision],
    ) -> Result<KnowledgeRevisionRecord> {
        let store = KnowledgeRevisionStore::new(edition);
        let record = self.record(edition, id)?;
        let mut next = record.clone();
        next.decide(decisions, Utc::now())?;
        store.save(&record, &next)?;
        Ok(next)
    }

    /// Approve the stored decisions. A moved knowledge or instructions baseline refuses with
    /// `NeedsReconciliation`; nothing is overwritten.
    pub fn approve(
        &self,
        edition: &Path,
        source: &Path,
        id: OperationId,
    ) -> Result<KnowledgeRevisionApproval> {
        self.lineage(edition, source)?;
        let operation = self.read(edition, id)?;
        ensure!(
            operation.kind() == OperationKind::ReviseKnowledge,
            "This operation is not a knowledge revision"
        );
        ensure!(
            operation.status == OperationStatus::Completed,
            "A knowledge revision can be approved only after its proposal completed"
        );
        let mut record = self.record(edition, id)?;
        if record.status == KnowledgeRevisionStatus::Draft {
            record = self.publish_proposal(edition, &operation)?;
        }
        let record = self.recover_application(edition, record)?;
        if record.finished() {
            return Ok(KnowledgeRevisionApproval::AlreadyFinished { record });
        }
        if let Some(record) = self.other_finished(edition, &record)? {
            return Ok(KnowledgeRevisionApproval::AlreadyLearned { record });
        }
        ensure!(
            record.status == KnowledgeRevisionStatus::Proposed,
            "Only a proposed knowledge revision can be approved"
        );
        ensure!(
            record.all_decided(),
            "Every proposed knowledge change needs a decision before approval"
        );
        let current = self.current_baseline(edition, source)?;
        let changed = changed_baseline(&record, &current);
        if !changed.is_empty() {
            return Ok(KnowledgeRevisionApproval::NeedsReconciliation { record, changed });
        }
        self.publish(edition, record, current.knowledge, None)
    }

    /// Rebase the stored decisions onto the current knowledge and instructions after the
    /// baseline moved. Every accepted non-add change must still target the exact baseline entry;
    /// a changed or deleted target is a conflict, never a silent overwrite.
    pub fn reconcile(
        &self,
        edition: &Path,
        source: &Path,
        id: OperationId,
    ) -> Result<KnowledgeRevisionApproval> {
        self.lineage(edition, source)?;
        let operation = self.read(edition, id)?;
        ensure!(
            operation.kind() == OperationKind::ReviseKnowledge,
            "This operation is not a knowledge revision"
        );
        ensure!(
            operation.status == OperationStatus::Completed,
            "A knowledge revision can be reconciled only after its proposal completed"
        );
        let mut record = self.record(edition, id)?;
        if record.status == KnowledgeRevisionStatus::Draft {
            record = self.publish_proposal(edition, &operation)?;
        }
        let record = self.recover_application(edition, record)?;
        if record.finished() {
            return Ok(KnowledgeRevisionApproval::AlreadyFinished { record });
        }
        if let Some(record) = self.other_finished(edition, &record)? {
            return Ok(KnowledgeRevisionApproval::AlreadyLearned { record });
        }
        ensure!(
            record.status == KnowledgeRevisionStatus::Proposed,
            "Only a proposed knowledge revision can be reconciled"
        );
        ensure!(
            record.all_decided(),
            "Every proposed knowledge change needs a decision before reconciliation"
        );
        let current = self.current_baseline(edition, source)?;
        let current_file = current
            .knowledge
            .clone()
            .unwrap_or_else(|| KnowledgeFile::empty(record.edition_id));
        let mut conflict = None;
        for change in &record.changes {
            let accepted = record
                .decisions
                .iter()
                .find(|decision| decision.change == change.id)
                .is_some_and(|decision| decision.accepted);
            if !accepted {
                continue;
            }
            for target in change_targets(&change.action) {
                let baseline = record.baseline_knowledge.entry(target);
                let now = current_file.entry(target);
                if baseline.is_none() || now != baseline {
                    conflict = Some((change.id, target));
                    break;
                }
            }
            if conflict.is_some() {
                break;
            }
        }
        if let Some((change, target)) = conflict {
            return Ok(KnowledgeRevisionApproval::Conflict {
                record,
                change,
                target,
            });
        }
        let note = KnowledgeReconciliation {
            knowledge_from: record.baseline.knowledge_revision,
            knowledge_to: current.knowledge.as_ref().map(|file| file.revision),
            instructions_from: record.baseline.instructions.clone(),
            instructions_to: current.instructions.clone(),
            at: Utc::now(),
        };
        self.publish(edition, record, current.knowledge, Some(note))
    }

    fn current_baseline(&self, edition: &Path, source: &Path) -> Result<CurrentBaseline> {
        let knowledge = TranslationKnowledgeManager.read(edition)?;
        let knowledge_snapshot = knowledge
            .as_ref()
            .map(|file| Ok::<_, anyhow::Error>(SnapshotId::for_text(&serde_json::to_string(file)?)))
            .transpose()?;
        let guidance = TranslationGuidanceManager.read(source, edition)?;
        let instructions = if guidance.composed.text.trim().is_empty() {
            None
        } else {
            Some(SnapshotId::for_text(&guidance.composed.text))
        };
        Ok(CurrentBaseline {
            knowledge,
            knowledge_snapshot,
            instructions,
        })
    }

    fn other_finished(
        &self,
        edition: &Path,
        record: &KnowledgeRevisionRecord,
    ) -> Result<Option<KnowledgeRevisionRecord>> {
        Ok(KnowledgeRevisionStore::new(edition)
            .list()?
            .into_iter()
            .find(|candidate| {
                candidate.acceptance == record.acceptance
                    && candidate.operation != record.operation
                    && candidate.finished()
            }))
    }

    fn recover_application(
        &self,
        edition: &Path,
        record: KnowledgeRevisionRecord,
    ) -> Result<KnowledgeRevisionRecord> {
        if record.status != KnowledgeRevisionStatus::Applying {
            return Ok(record);
        }
        let Some(pending) = record.pending.clone() else {
            anyhow::bail!("An applying knowledge revision has no pending publication");
        };
        let store = KnowledgeRevisionStore::new(edition);
        let current = TranslationKnowledgeManager.read(edition)?;
        let current_revision = current.as_ref().map(|file| file.revision);
        if current_revision == Some(pending.next.revision) {
            let mut next = record.clone();
            next.finish_apply(pending.next.revision, Utc::now())?;
            store.save(&record, &next)?;
            return Ok(next);
        }
        if current_revision == pending.expected_knowledge_revision {
            KnowledgeStore::new(edition).write(current.as_ref(), &pending.next)?;
            let mut next = record.clone();
            next.finish_apply(pending.next.revision, Utc::now())?;
            store.save(&record, &next)?;
            return Ok(next);
        }
        let mut next = record.clone();
        next.cancel_apply(Utc::now())?;
        store.save(&record, &next)?;
        Ok(next)
    }

    fn publish(
        &self,
        edition: &Path,
        record: KnowledgeRevisionRecord,
        current: Option<KnowledgeFile>,
        reconciliation: Option<KnowledgeReconciliation>,
    ) -> Result<KnowledgeRevisionApproval> {
        let store = KnowledgeRevisionStore::new(edition);
        let now = Utc::now();
        let base = current
            .clone()
            .unwrap_or_else(|| KnowledgeFile::empty(record.edition_id));
        let votes: Vec<bool> = record
            .changes
            .iter()
            .map(|change| {
                record
                    .decisions
                    .iter()
                    .find(|decision| decision.change == change.id)
                    .is_some_and(|decision| decision.accepted)
            })
            .collect();
        let accepted = votes.iter().any(|accepted| *accepted);
        let origin = RevisionOrigin {
            chapter: record.chapter,
            acceptance: record.acceptance,
        };
        let next = if accepted {
            Some(apply_changes(&base, &record.changes, &votes, origin, now)?)
        } else {
            None
        };
        if next
            .as_ref()
            .is_some_and(|next| next.entries == base.entries)
            || next.is_none()
        {
            let mut finished = record.clone();
            if let Some(note) = reconciliation {
                finished.note_reconciliation(note, now)?;
            }
            finished.finish_no_change(now)?;
            store.save(&record, &finished)?;
            return Ok(KnowledgeRevisionApproval::NoChange { record: finished });
        }
        let next = next.expect("accepted changes produce a file");
        let pending = PendingKnowledgeApplication {
            expected_knowledge_revision: current.as_ref().map(|file| file.revision),
            next: next.clone(),
        };
        let mut applying = record.clone();
        if let Some(note) = reconciliation {
            applying.note_reconciliation(note, now)?;
        }
        applying.begin_apply(pending, now)?;
        store.save(&record, &applying)?;
        KnowledgeStore::new(edition).write(current.as_ref(), &next)?;
        let mut applied = applying.clone();
        applied.finish_apply(next.revision, Utc::now())?;
        store.save(&applying, &applied)?;
        Ok(KnowledgeRevisionApproval::Applied {
            record: applied,
            knowledge: next,
        })
    }
}

struct CurrentBaseline {
    knowledge: Option<KnowledgeFile>,
    knowledge_snapshot: Option<SnapshotId>,
    instructions: Option<SnapshotId>,
}

fn changed_baseline(
    record: &KnowledgeRevisionRecord,
    current: &CurrentBaseline,
) -> Vec<ChangedKnowledgeBaseline> {
    let mut changed = Vec::new();
    if record.baseline.knowledge != current.knowledge_snapshot {
        changed.push(ChangedKnowledgeBaseline::Knowledge);
    }
    if record.baseline.instructions != current.instructions {
        changed.push(ChangedKnowledgeBaseline::Instructions);
    }
    changed
}

fn change_targets(action: &KnowledgeChangeAction) -> Vec<KnowledgeId> {
    use KnowledgeChangeAction::*;
    match action {
        Add { .. } => Vec::new(),
        Revise { target, .. } | Remove { target, .. } => vec![*target],
        Merge { keep, remove, .. } => {
            let mut targets = Vec::with_capacity(remove.len() + 1);
            targets.push(*keep);
            targets.extend(remove.iter().copied());
            targets
        }
    }
}
