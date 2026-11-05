//! Knowledge revision orchestration over durable operations.
//!
//! The manager plans one bounded consolidation call, freezes the acceptance and the knowledge
//! baseline, records the model's proposal, and applies only the reviewed changes in one atomic
//! knowledge publication. It never rewrites manual instructions, never learns the same acceptance
//! twice, and refuses to overwrite knowledge that changed after the proposal was made.

use crate::{
    engines::{
        traits::TranslationContextEngine,
        translation::{
            context_budget::{ContextBudget, estimate_tokens, segmentation_digest},
            knowledge_revision_prompt::{self, KnowledgeRevisionPrompt},
        },
    },
    managers::{
        editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks,
        operation_runs::{self, OperationRuns, RunPreparation},
        translation_guidance::TranslationGuidanceManager,
        translation_knowledge::TranslationKnowledgeManager,
    },
    resource_access::{
        chapter_operations::OperationStore,
        editorial_store::EditorialStore,
        knowledge_revision_store::KnowledgeRevisionStore,
        translation_knowledge::KnowledgeStore,
        translation_provider::{ProviderErrorKind, TranslationProvider, TranslationRequest},
        translation_store::TranslationStore,
    },
    utilities::{
        chapter_operations::{
            BatchScope, ChapterOperation, KnowledgeRevisionInputs, KnowledgeRevisionPlan,
            KnowledgeRevisionWork, ModelProvenance, OperationBudget, OperationId, OperationKind,
            OperationStatus, OperationWork, Partition, PlannedBatch, ReasoningEffort,
            ResumeVerdict,
        },
        editorial::SnapshotId,
        knowledge_revision::{
            KnowledgeChangeId, KnowledgeDecision, KnowledgeReconciliation,
            KnowledgeRevisionBaseline, KnowledgeRevisionRecord, KnowledgeRevisionStatus,
            PendingKnowledgeApplication, RevisionOrigin, apply_changes, resolve_changes,
        },
        translation::{EditionManifest, LanguageTag},
        translation_chapters::ChapterId,
        translation_knowledge::KnowledgeFile,
    },
};
use anyhow::{Context, Result, ensure};
use chrono::Utc;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub struct TranslationKnowledgeRevisionManager {
    editorial: Arc<EditorialManager>,
    contexts: Arc<dyn TranslationContextEngine>,
    locks: Arc<ChapterGenerationLocks>,
    runs: OperationRuns,
}

/// What the caller asks for. The model and review language arrive resolved; the manager records
/// them rather than choosing them. `proposal` is the AI text the editor began from when the
/// caller retained it; it is snapshotted before the model call and is never treated as truth.
pub struct KnowledgeRevisionRequest {
    pub chapter: ChapterId,
    pub acceptance: uuid::Uuid,
    pub model: ModelProvenance,
    pub budget: ContextBudget,
    pub effort: ReasoningEffort,
    pub review_language: String,
    /// The original book this edition descends from, validated against durable lineage before
    /// shared guidance is read.
    pub source: PathBuf,
    pub proposal: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeRevisionSummary {
    pub estimator: String,
    pub context_window: u32,
    pub reserved_output: u32,
    pub available_input: u32,
    pub estimated_input: u32,
    pub knowledge_entries: u32,
    pub active_entries: u32,
    pub instructions_chars: u32,
    pub source_chars: u32,
    pub proposal_chars: u32,
    pub accepted_chars: u32,
    pub passage_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnowledgeRevisionRefusalReason {
    WindowTooSmall,
    EssentialContextExceedsBudget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeRevisionRefusal {
    pub message: String,
    pub reason: KnowledgeRevisionRefusalReason,
    pub available_input: u32,
    pub required_input: u32,
}

// Shaped for one call at a time; boxing would only add indirection.
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum KnowledgeRevisionPreview {
    Planned {
        operation: ChapterOperation,
        record: KnowledgeRevisionRecord,
        summary: KnowledgeRevisionSummary,
    },
    Refused(KnowledgeRevisionRefusal),
    /// The acceptance already has a revision attempt. A completed review is returned as
    /// `Finished`; an unfinished one stays resumable.
    Existing {
        operation: ChapterOperation,
        record: Option<KnowledgeRevisionRecord>,
    },
    Finished(KnowledgeRevisionRecord),
}

#[derive(Debug)]
pub enum KnowledgeRevisionOutcome {
    Completed {
        operation: ChapterOperation,
        record: KnowledgeRevisionRecord,
    },
    AlreadyFinished {
        operation: ChapterOperation,
        record: KnowledgeRevisionRecord,
    },
    Incomplete(ChapterOperation),
    Cancelled(ChapterOperation),
    NeedsAcknowledgement {
        operation: ChapterOperation,
        batches: Vec<u32>,
    },
    InputsChanged(ChapterOperation),
    SegmentationChanged(ChapterOperation),
    KnowledgeSelectionChanged(ChapterOperation),
}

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
        target: crate::utilities::translation_knowledge::KnowledgeId,
    },
}

impl TranslationKnowledgeRevisionManager {
    pub fn new(
        editorial: Arc<EditorialManager>,
        contexts: Arc<dyn TranslationContextEngine>,
        locks: Arc<ChapterGenerationLocks>,
    ) -> Self {
        Self {
            editorial,
            contexts,
            locks,
            runs: OperationRuns::new(),
        }
    }

    pub fn locks(&self) -> &Arc<ChapterGenerationLocks> {
        &self.locks
    }

    /// Plan one bounded consolidation attempt and persist it. A refusal persists nothing.
    pub fn preview(
        &self,
        edition: &Path,
        request: KnowledgeRevisionRequest,
    ) -> Result<KnowledgeRevisionPreview> {
        let manifest = self.lineage(edition, &request.source)?;
        let review_language = LanguageTag::parse(&request.review_language)?
            .as_str()
            .to_owned();

        if let Some(preview) = self.existing(edition, request.acceptance)? {
            return Ok(preview);
        }

        let workspace = self.editorial.open(edition)?;
        let chapter = workspace
            .state
            .chapters
            .iter()
            .find(|candidate| candidate.id == request.chapter)
            .context("Chapter does not belong to this edition")?;
        let acceptance = chapter
            .acceptances
            .iter()
            .find(|candidate| candidate.acceptance_id == request.acceptance)
            .cloned()
            .context("The acceptance does not belong to this chapter")?;
        let accepted = EditorialStore::read_snapshot(edition, &acceptance.translation)?;
        ensure!(
            !accepted.trim().is_empty(),
            "An empty accepted chapter cannot teach knowledge"
        );
        let source_text = EditorialStore::read_snapshot(edition, &acceptance.source)?;

        let knowledge = TranslationKnowledgeManager.read(edition)?;
        let guidance = TranslationGuidanceManager.read(&request.source, edition)?;
        let proposal = request
            .proposal
            .as_deref()
            .filter(|text| !text.trim().is_empty());
        let baseline_knowledge = knowledge
            .clone()
            .unwrap_or_else(|| KnowledgeFile::empty(manifest.edition_id));

        let prompt = KnowledgeRevisionPrompt {
            source_language: manifest.source_language.as_str(),
            target_language: manifest.target_language.as_str(),
            review_language: &review_language,
            instructions: &guidance.composed.text,
            knowledge: &baseline_knowledge,
            source: &source_text,
            proposal,
            accepted: &accepted,
        };
        let messages = knowledge_revision_prompt::messages(&prompt);
        let estimated_input = messages.iter().fold(0u32, |total, message| {
            total.saturating_add(estimate_tokens(&message.content))
        });
        let available_input = request.budget.available_input();
        if let Err(error) = request.budget.validate() {
            return Ok(KnowledgeRevisionPreview::Refused(
                KnowledgeRevisionRefusal {
                    message: format!(
                        "{error}. Choose a model with a larger window or a smaller output reservation."
                    ),
                    reason: KnowledgeRevisionRefusalReason::WindowTooSmall,
                    available_input,
                    required_input: estimated_input,
                },
            ));
        }
        if estimated_input > available_input {
            return Ok(KnowledgeRevisionPreview::Refused(
                KnowledgeRevisionRefusal {
                    message: format!(
                        "The source, accepted chapter, proposal and knowledge baseline need \
                     {estimated_input} input tokens, but this model leaves {available_input} for \
                     context. Nothing was truncated; choose a larger model or a smaller output \
                     reservation."
                    ),
                    reason: KnowledgeRevisionRefusalReason::EssentialContextExceedsBudget,
                    available_input,
                    required_input: estimated_input,
                },
            ));
        }

        let segments = self.contexts.segment(&accepted);
        ensure!(
            !segments.is_empty(),
            "An accepted chapter must have at least one passage"
        );
        let passage_count = u32::try_from(segments.len())
            .context("Accepted chapter has too many passages to plan")?;
        let facts = knowledge_revision_prompt::summary(&prompt);
        let summary = KnowledgeRevisionSummary {
            estimator: self.contexts.estimator().to_owned(),
            context_window: request.budget.context_window,
            reserved_output: request.budget.reserved_output,
            available_input,
            estimated_input,
            knowledge_entries: facts.knowledge_entries,
            active_entries: facts.active_entries,
            instructions_chars: facts.instructions_chars,
            source_chars: facts.source_chars,
            proposal_chars: facts.proposal_chars,
            accepted_chars: facts.accepted_chars,
            passage_count,
        };

        let store = OperationStore::new(edition);
        let lease = store.lease()?;
        let instructions = if guidance.composed.text.trim().is_empty() {
            None
        } else {
            Some(lease.store_snapshot(&guidance.composed.text)?)
        };
        let knowledge_snapshot = match &knowledge {
            Some(file) => Some(lease.store_snapshot(&serde_json::to_string(file)?)?),
            None => None,
        };
        let proposal_snapshot = match proposal {
            Some(text) => Some(lease.store_snapshot(text)?),
            None => None,
        };
        let baseline = KnowledgeRevisionBaseline {
            knowledge_revision: knowledge.as_ref().map(|file| file.revision),
            knowledge: knowledge_snapshot.clone(),
            instructions: instructions.clone(),
            source_manuscript: acceptance.source_manuscript.clone(),
            chapter_source: acceptance.source.clone(),
            accepted: acceptance.translation.clone(),
            proposal: proposal_snapshot.clone(),
            source_language: manifest.source_language.as_str().to_owned(),
            target_language: manifest.target_language.as_str().to_owned(),
            review_language: review_language.clone(),
        };
        let inputs = KnowledgeRevisionInputs {
            source_manuscript: acceptance.source_manuscript,
            chapter_source: acceptance.source,
            acceptance: request.acceptance,
            accepted: acceptance.translation,
            proposal: proposal_snapshot,
            instructions,
            knowledge: knowledge_snapshot,
            knowledge_revision: knowledge.as_ref().map(|file| file.revision),
            source_language: baseline.source_language.clone(),
            target_language: baseline.target_language.clone(),
            review_language,
        };
        let operation = ChapterOperation::revise_knowledge(
            KnowledgeRevisionPlan {
                edition_id: manifest.edition_id,
                chapter: request.chapter,
                attempt: 1,
                supersedes: None,
                model: request.model,
                budget: OperationBudget {
                    context_window: request.budget.context_window,
                    reserved_output: request.budget.reserved_output,
                    safety_headroom: request.budget.safety_headroom,
                    protocol_overhead: request.budget.protocol_overhead,
                    reasoning_effort: request.effort,
                },
                inputs,
                batches: vec![
                    PlannedBatch::planned(
                        0,
                        0,
                        passage_count,
                        estimated_input,
                        request.budget.reserved_output,
                    )
                    .with_scope(BatchScope::paired_passages(0, passage_count)),
                ],
                estimator: self.contexts.estimator().to_owned(),
                partition: Partition::new(
                    self.contexts.segmenter(),
                    segmentation_digest(&segments),
                )?,
            },
            Utc::now(),
        )?;
        lease.save_new(&operation)?;
        drop(lease);

        let record = KnowledgeRevisionRecord::new(
            operation.id,
            operation.edition_id,
            operation.chapter,
            request.acceptance,
            baseline,
            baseline_knowledge,
            operation.created_at,
        )?;
        KnowledgeRevisionStore::new(edition).publish(&record)?;
        Ok(KnowledgeRevisionPreview::Planned {
            operation,
            record,
            summary,
        })
    }

    /// Run or resume the missing work of one revision.
    pub async fn run(
        &self,
        edition: &Path,
        id: OperationId,
        provider: &dyn TranslationProvider,
    ) -> Result<KnowledgeRevisionOutcome> {
        let store = OperationStore::new(edition);
        let (mut operation, guard) = match operation_runs::prepare(
            &self.runs,
            &self.locks,
            &store,
            id,
            OperationKind::ReviseKnowledge,
            "knowledge revision",
        )? {
            RunPreparation::Completed { guard, operation } => {
                let record = self.publish_proposal(edition, &operation)?;
                drop(guard);
                return Ok(KnowledgeRevisionOutcome::AlreadyFinished { operation, record });
            }
            RunPreparation::Superseded { .. } => {
                anyhow::bail!("This knowledge revision has been superseded");
            }
            RunPreparation::NeedsAcknowledgement {
                operation,
                batches,
                guard,
            } => {
                drop(guard);
                return Ok(KnowledgeRevisionOutcome::NeedsAcknowledgement { operation, batches });
            }
            RunPreparation::Ready { guard, operation } => (operation, guard),
        };
        let current_work = self.current_work(edition, &operation)?;
        match operation.resume_verdict(&current_work) {
            ResumeVerdict::Matches => {}
            ResumeVerdict::EvidenceChanged => {
                return Ok(KnowledgeRevisionOutcome::InputsChanged(operation));
            }
            ResumeVerdict::PartitionChanged => {
                return Ok(KnowledgeRevisionOutcome::SegmentationChanged(operation));
            }
            ResumeVerdict::KnowledgeSelectionChanged => {
                return Ok(KnowledgeRevisionOutcome::KnowledgeSelectionChanged(
                    operation,
                ));
            }
        }

        let work = operation.knowledge_revision()?.clone();
        let instructions = match &work.inputs.instructions {
            Some(snapshot) => EditorialStore::read_snapshot(edition, snapshot)?,
            None => String::new(),
        };
        let baseline = self.baseline_knowledge(edition, &operation)?;
        let source = EditorialStore::read_snapshot(edition, &work.inputs.chapter_source)?;
        let accepted = EditorialStore::read_snapshot(edition, &work.inputs.accepted)?;
        let proposal = match &work.inputs.proposal {
            Some(snapshot) => Some(EditorialStore::read_snapshot(edition, snapshot)?),
            None => None,
        };

        if let Some(reset) = operation_runs::reset_retryable(&store, &operation)? {
            operation = reset;
        }

        for index in operation.resumable_batches() {
            if guard.signal().is_cancelled() {
                operation = crate::managers::operation_runs::cancel_owned(edition, operation)?;
                return Ok(KnowledgeRevisionOutcome::Cancelled(operation));
            }
            let batch = operation.batch(index)?;
            let _ = batch
                .scope
                .as_paired_passages()
                .context("A knowledge revision batch needs its bounded chapter geometry")?;
            let messages = knowledge_revision_prompt::messages(&KnowledgeRevisionPrompt {
                source_language: &work.inputs.source_language,
                target_language: &work.inputs.target_language,
                review_language: &work.inputs.review_language,
                instructions: &instructions,
                knowledge: &baseline,
                source: &source,
                proposal: proposal.as_deref(),
                accepted: &accepted,
            });
            let request = TranslationRequest {
                model: operation.model.model.clone(),
                messages,
                reserved_output_tokens: batch.reserved_output_tokens,
                reasoning_effort: Some(operation.budget.reasoning_effort),
            };
            let digest = format!(
                "sha256:{}",
                SnapshotId::for_text(
                    &serde_json::to_string(&request).context("Cannot digest the request")?
                )
                .as_str()
            );

            operation = store
                .lease()?
                .dispatch(&operation, index, digest, Utc::now())?;
            match provider.translate(request, guard.signal().clone()).await {
                Ok(response) => {
                    let origin = RevisionOrigin {
                        chapter: operation.chapter,
                        acceptance: work.inputs.acceptance,
                    };
                    match resolve_changes(&baseline, &response.text, origin, Utc::now()) {
                        Ok(_) => {
                            operation = store.lease()?.record_output(
                                &operation,
                                index,
                                &response.text,
                                response.usage,
                                Utc::now(),
                            )?;
                        }
                        Err(violation) => {
                            operation = store.lease()?.record_rejection(
                                &operation,
                                index,
                                &response.text,
                                violation.detail(),
                                Utc::now(),
                            )?;
                            break;
                        }
                    }
                }
                Err(error) if error.kind == ProviderErrorKind::Cancelled => {
                    operation = crate::managers::operation_runs::cancel_owned(edition, operation)?;
                    return Ok(KnowledgeRevisionOutcome::Cancelled(operation));
                }
                Err(error) => {
                    operation = store.lease()?.record_failure(
                        &operation,
                        index,
                        error.to_string(),
                        Utc::now(),
                    )?;
                    break;
                }
            }
        }

        operation = operation_runs::settle(&store, &operation)?;
        if operation.status == OperationStatus::Completed {
            let record = self.publish_proposal(edition, &operation)?;
            Ok(KnowledgeRevisionOutcome::Completed { operation, record })
        } else {
            Ok(KnowledgeRevisionOutcome::Incomplete(operation))
        }
    }

    /// A plain read: no recovery, no writes.
    pub fn read(&self, edition: &Path, id: OperationId) -> Result<ChapterOperation> {
        OperationStore::new(edition).lease()?.load(id)
    }

    /// Read one revision, disclosing an unknown outcome first when nothing owns the chapter.
    pub fn inspect(&self, edition: &Path, id: OperationId) -> Result<ChapterOperation> {
        let operation = self.read(edition, id)?;
        let Ok(_owned) = self.locks.acquire(operation.edition_id, operation.chapter) else {
            return Ok(operation);
        };
        let store = OperationStore::new(edition);
        match store.lease()?.recover(&operation, Utc::now())? {
            Some(recovered) => Ok(recovered),
            None => Ok(operation),
        }
    }

    /// Every knowledge revision this edition remembers, newest first.
    pub fn operations(&self, edition: &Path) -> Result<Vec<ChapterOperation>> {
        let mut operations: Vec<ChapterOperation> = OperationStore::new(edition)
            .list()?
            .into_iter()
            .filter(|operation| operation.kind() == OperationKind::ReviseKnowledge)
            .collect();
        for operation in &mut operations {
            *operation = self.inspect(edition, operation.id)?;
        }
        operations.sort_by(|left, right| {
            right
                .created_at
                .cmp(&left.created_at)
                .then(right.id.cmp(&left.id))
        });
        Ok(operations)
    }

    /// The durable proposal record, rebuilding it from the operation if a crash landed between
    /// planning the operation and publishing the record.
    pub fn record(&self, edition: &Path, id: OperationId) -> Result<KnowledgeRevisionRecord> {
        let operation = self.read(edition, id)?;
        ensure!(
            operation.kind() == OperationKind::ReviseKnowledge,
            "This operation is not a knowledge revision"
        );
        let record = self.ensure_record(edition, &operation)?;
        self.verify_record_operation(&operation, &record)?;
        self.verify_record_baseline(edition, &record)?;
        Ok(record)
    }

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
        let record = self.recover_application(edition, self.record(edition, id)?)?;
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
        let record = self.recover_application(edition, self.record(edition, id)?)?;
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

    /// Acknowledge batches whose outcome is unknown. This unlocks an explicit retry; it never
    /// resends anything by itself.
    pub fn acknowledge(
        &self,
        edition: &Path,
        id: OperationId,
        batches: &[u32],
    ) -> Result<ChapterOperation> {
        let store = OperationStore::new(edition);
        let mut operation = store.lease()?.load(id)?;
        let _owned = self
            .locks
            .acquire(operation.edition_id, operation.chapter)?;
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

    /// Stop new dispatch. Active requests observe the shared cancellation signal.
    pub fn cancel(&self, edition: &Path, id: OperationId) -> Result<ChapterOperation> {
        let store = OperationStore::new(edition);
        let current = store.lease()?.load(id)?;
        self.runs.cancel(&self.locks, edition, current)
    }

    pub fn running_operations(&self) -> Vec<OperationId> {
        self.runs.ids()
    }

    fn existing(
        &self,
        edition: &Path,
        acceptance: uuid::Uuid,
    ) -> Result<Option<KnowledgeRevisionPreview>> {
        let operations = OperationStore::new(edition).list()?;
        if let Some(operation) = operations.into_iter().find(|operation| {
            operation.kind() == OperationKind::ReviseKnowledge
                && operation
                    .knowledge_revision()
                    .is_ok_and(|work| work.inputs.acceptance == acceptance)
        }) {
            let record = KnowledgeRevisionStore::new(edition).read(operation.id)?;
            return Ok(Some(match &record {
                Some(record) if record.finished() => {
                    KnowledgeRevisionPreview::Finished(record.clone())
                }
                _ => KnowledgeRevisionPreview::Existing { operation, record },
            }));
        }
        if KnowledgeRevisionStore::new(edition)
            .for_acceptance(acceptance)?
            .is_some()
        {
            anyhow::bail!(
                "A knowledge revision record exists without its operation; preserve both and reconcile"
            );
        }
        Ok(None)
    }

    fn lineage(&self, edition: &Path, source: &Path) -> Result<EditionManifest> {
        let manifest =
            TranslationStore::load_edition(edition)?.context("Edition manifest is missing")?;
        let source = TranslationStore::load_source(source).with_context(|| {
            format!(
                "The source book for this edition is unavailable: {}",
                source.display()
            )
        })?;
        let source = source.context("The source book is not registered")?;
        ensure!(
            source.source_id == manifest.source_id,
            "The source book does not belong to this edition's lineage"
        );
        Ok(manifest)
    }

    fn current_work(&self, edition: &Path, operation: &ChapterOperation) -> Result<OperationWork> {
        let work = operation.knowledge_revision()?;
        let accepted = EditorialStore::read_snapshot(edition, &work.inputs.accepted)?;
        let segments = self.contexts.segment(&accepted);
        Ok(OperationWork::ReviseKnowledge(KnowledgeRevisionWork {
            inputs: work.inputs.clone(),
            partition: Partition::new(self.contexts.segmenter(), segmentation_digest(&segments))?,
        }))
    }

    fn ensure_record(
        &self,
        edition: &Path,
        operation: &ChapterOperation,
    ) -> Result<KnowledgeRevisionRecord> {
        let store = KnowledgeRevisionStore::new(edition);
        if let Some(record) = store.read(operation.id)? {
            return Ok(record);
        }
        let work = operation.knowledge_revision()?;
        let baseline_knowledge = self.baseline_knowledge(edition, operation)?;
        let baseline = KnowledgeRevisionBaseline {
            knowledge_revision: work.inputs.knowledge_revision,
            knowledge: work.inputs.knowledge.clone(),
            instructions: work.inputs.instructions.clone(),
            source_manuscript: work.inputs.source_manuscript.clone(),
            chapter_source: work.inputs.chapter_source.clone(),
            accepted: work.inputs.accepted.clone(),
            proposal: work.inputs.proposal.clone(),
            source_language: work.inputs.source_language.clone(),
            target_language: work.inputs.target_language.clone(),
            review_language: work.inputs.review_language.clone(),
        };
        let record = KnowledgeRevisionRecord::new(
            operation.id,
            operation.edition_id,
            operation.chapter,
            work.inputs.acceptance,
            baseline,
            baseline_knowledge,
            operation.created_at,
        )?;
        store.publish(&record)?;
        Ok(record)
    }

    fn publish_proposal(
        &self,
        edition: &Path,
        operation: &ChapterOperation,
    ) -> Result<KnowledgeRevisionRecord> {
        let store = KnowledgeRevisionStore::new(edition);
        let record = self.ensure_record(edition, operation)?;
        self.verify_record_operation(operation, &record)?;
        self.verify_record_baseline(edition, &record)?;
        if record.status != KnowledgeRevisionStatus::Draft {
            return Ok(record);
        }
        let (_, output) = operation
            .completed_outputs()
            .into_iter()
            .next()
            .context("A completed knowledge revision needs its model output")?;
        let response = EditorialStore::read_snapshot(edition, &output)?;
        let baseline = self.baseline_knowledge(edition, operation)?;
        let changes = resolve_changes(
            &baseline,
            &response,
            RevisionOrigin {
                chapter: operation.chapter,
                acceptance: operation.knowledge_revision()?.inputs.acceptance,
            },
            Utc::now(),
        )
        .map_err(|violation| anyhow::anyhow!(violation.detail()))?;
        let mut next = record.clone();
        next.propose(changes, Utc::now())?;
        store.save(&record, &next)?;
        Ok(next)
    }

    /// The record must name the same evidence the immutable operation froze. This is a
    /// corruption/conflict check, not a second planning decision.
    fn verify_record_operation(
        &self,
        operation: &ChapterOperation,
        record: &KnowledgeRevisionRecord,
    ) -> Result<()> {
        let work = operation.knowledge_revision()?;
        ensure!(
            record.operation == operation.id
                && record.edition_id == operation.edition_id
                && record.chapter == operation.chapter
                && record.acceptance == work.inputs.acceptance,
            "Knowledge revision record does not match its operation"
        );
        ensure!(
            record.baseline.source_manuscript == work.inputs.source_manuscript
                && record.baseline.chapter_source == work.inputs.chapter_source
                && record.baseline.accepted == work.inputs.accepted
                && record.baseline.proposal == work.inputs.proposal
                && record.baseline.instructions == work.inputs.instructions
                && record.baseline.knowledge == work.inputs.knowledge
                && record.baseline.knowledge_revision == work.inputs.knowledge_revision
                && record.baseline.source_language == work.inputs.source_language
                && record.baseline.target_language == work.inputs.target_language
                && record.baseline.review_language == work.inputs.review_language,
            "Knowledge revision record baseline does not match its operation"
        );
        Ok(())
    }

    /// The record's copied baseline entries must still match the immutable snapshot they name.
    /// A Git conflict or a hand-edited record must not be able to make approval apply changes to
    /// a baseline the model never saw.
    fn verify_record_baseline(
        &self,
        edition: &Path,
        record: &KnowledgeRevisionRecord,
    ) -> Result<()> {
        match &record.baseline.knowledge {
            Some(snapshot) => {
                let text = EditorialStore::read_snapshot(edition, snapshot)?;
                let file: KnowledgeFile = serde_json::from_str(&text)
                    .context("The frozen knowledge baseline is not valid knowledge JSON")?;
                file.validate()?;
                ensure!(
                    file == record.baseline_knowledge,
                    "Knowledge revision record disagrees with its frozen baseline snapshot"
                );
            }
            None => ensure!(
                record.baseline_knowledge.entries.is_empty(),
                "A knowledge revision without a baseline snapshot cannot carry entries"
            ),
        }
        Ok(())
    }

    /// The frozen baseline file a run resolves against. It is read from the operation snapshot,
    /// not from today's knowledge file, so a concurrent edit cannot change the proposal.
    fn baseline_knowledge(
        &self,
        edition: &Path,
        operation: &ChapterOperation,
    ) -> Result<KnowledgeFile> {
        let work = operation.knowledge_revision()?;
        match &work.inputs.knowledge {
            Some(snapshot) => {
                let text = EditorialStore::read_snapshot(edition, snapshot)?;
                let file: KnowledgeFile = serde_json::from_str(&text)
                    .context("The frozen knowledge baseline is not valid knowledge JSON")?;
                file.validate()?;
                ensure!(
                    file.edition_id == operation.edition_id,
                    "The frozen knowledge baseline belongs to a different edition"
                );
                Ok(file)
            }
            None => Ok(KnowledgeFile::empty(operation.edition_id)),
        }
    }

    fn current_baseline(&self, edition: &Path, source: &Path) -> Result<CurrentBaseline> {
        let knowledge = TranslationKnowledgeManager.read(edition)?;
        let guidance = TranslationGuidanceManager.read(source, edition)?;
        let instructions = if guidance.composed.text.trim().is_empty() {
            None
        } else {
            Some(SnapshotId::for_text(&guidance.composed.text))
        };
        Ok(CurrentBaseline {
            knowledge,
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
    instructions: Option<SnapshotId>,
}

fn changed_baseline(
    record: &KnowledgeRevisionRecord,
    current: &CurrentBaseline,
) -> Vec<ChangedKnowledgeBaseline> {
    let mut changed = Vec::new();
    if record.baseline.knowledge_revision != current.knowledge.as_ref().map(|file| file.revision) {
        changed.push(ChangedKnowledgeBaseline::Knowledge);
    }
    if record.baseline.instructions != current.instructions {
        changed.push(ChangedKnowledgeBaseline::Instructions);
    }
    changed
}

fn change_targets(
    action: &crate::utilities::knowledge_revision::KnowledgeChangeAction,
) -> Vec<crate::utilities::translation_knowledge::KnowledgeId> {
    use crate::utilities::knowledge_revision::KnowledgeChangeAction::*;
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
