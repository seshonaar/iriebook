//! Generation orchestration over durable operations.
//!
//! The manager owns the hold-and-release of the chapter-local lock and the ordering of
//! dispatch markers versus records; the store exposes primitives and never decides locking.
//! No edition lease is held across a provider call.

use crate::{
    engines::{
        traits::{TranslationContextEngine, TranslationPromptEngine, TranslationValidationEngine},
        translation::{
            context_budget::{
                Assembly, ContextBudget, ContextRefusal, ContextRequest, ContextSummary,
                RefusalReason, segmentation_digest,
            },
            generation_validation::ValidationRequest,
            knowledge_selection,
            prompt_assembly::BatchPrompt,
        },
    },
    managers::{
        editorial_manager::EditorialManager,
        generation_locks::{ChapterGenerationLease, ChapterGenerationLocks},
        operation_runs::{OperationRuns, RunSignal},
        translation_evidence,
    },
    resource_access::{
        chapter_operations::OperationStore,
        editorial_store::EditorialStore,
        translation_provider::{ProviderErrorKind, TranslationProvider, TranslationRequest},
        translation_store::TranslationStore,
    },
    utilities::{
        chapter_operations::{
            ChapterOperation, ModelProvenance, OperationBudget, OperationId, OperationKind,
            OperationStatus, OperationWork, Partition, PlannedBatch, ReasoningEffort,
            ResumeVerdict, TranslationInputs, TranslationPlan, TranslationWork,
        },
        editorial::{EditorialWorkspace, SnapshotId},
        translation::EditionId,
        translation_chapters::ChapterId,
    },
};
use anyhow::{Context, Result, ensure};
use chrono::Utc;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub struct TranslationGenerationManager {
    editorial: Arc<EditorialManager>,
    contexts: Arc<dyn TranslationContextEngine>,
    prompts: Arc<dyn TranslationPromptEngine>,
    validator: Arc<dyn TranslationValidationEngine>,
    locks: Arc<ChapterGenerationLocks>,
    /// Live translation runs in this process. Shared with assessment through one registry;
    /// no durable fact is reconstructed from it.
    runs: OperationRuns,
}

/// What the caller asks for. Role and model selection arrive resolved; the manager records
/// them as provenance rather than resolving them again.
pub struct GenerationRequest {
    pub chapter: ChapterId,
    pub model: ModelProvenance,
    pub budget: ContextBudget,
    /// The effort this plan is made under. Recorded on the budget so a resume uses the number
    /// the plan reserved against rather than whatever the connection says today.
    pub effort: ReasoningEffort,
    /// The original book this edition descends from. Caller-supplied context, not durable
    /// evidence: the manager validates it against the edition manifest before reading shared
    /// guidance from it, so a wrong path refuses rather than silently dropping book guidance.
    pub source: PathBuf,
}

// Shaped for one call at a time; boxing would only add indirection.
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum GenerationPreview {
    Planned {
        operation: ChapterOperation,
        summary: ContextSummary,
    },
    Refused(ContextRefusal),
}

#[derive(Debug)]
pub enum GenerationOutcome {
    Completed(ChapterOperation),
    Incomplete(ChapterOperation),
    Cancelled(ChapterOperation),
    /// A dispatched batch may already have run and been billed. Nothing is resent until a
    /// human acknowledges each of these.
    NeedsAcknowledgement {
        operation: ChapterOperation,
        batches: Vec<u32>,
    },
    /// The evidence the plan was made from has changed. A new attempt is required.
    InputsChanged {
        operation: ChapterOperation,
    },
    /// A different segmentation would send different text for the same plan. Refuse rather
    /// than silently translating a different division of the source.
    SegmentationChanged {
        operation: ChapterOperation,
    },
    /// The build would select knowledge differently for the same frozen evidence. Refuse
    /// rather than silently send a different block.
    KnowledgeSelectionChanged {
        operation: ChapterOperation,
    },
    AlreadyFinished(ChapterOperation),
}

impl TranslationGenerationManager {
    pub fn new(
        editorial: Arc<EditorialManager>,
        contexts: Arc<dyn TranslationContextEngine>,
        prompts: Arc<dyn TranslationPromptEngine>,
        validator: Arc<dyn TranslationValidationEngine>,
        locks: Arc<ChapterGenerationLocks>,
    ) -> Self {
        Self {
            editorial,
            contexts,
            prompts,
            validator,
            locks,
            runs: OperationRuns::new(),
        }
    }

    pub fn locks(&self) -> &Arc<ChapterGenerationLocks> {
        &self.locks
    }

    /// Assemble the bounded plan, persist it durably, and return the safe summary. A refusal
    /// persists nothing: there is no half-planned operation to clean up.
    pub fn preview(&self, edition: &Path, request: GenerationRequest) -> Result<GenerationPreview> {
        self.plan(edition, request, None)
    }

    /// Start a new attempt that supersedes a previous one. The previous record is retained by
    /// identity with all of its outputs; only its status changes. Recovery runs first, so an
    /// outcome a crash left unknown is visible to the aggregate's policy rather than hidden.
    pub fn regenerate(
        &self,
        edition: &Path,
        superseded: OperationId,
        request: GenerationRequest,
    ) -> Result<GenerationPreview> {
        let store = OperationStore::new(edition);
        let mut prior = store.lease()?.load(superseded)?;
        // Ownership before recovery, as everywhere else. This site predates the rule. Without it,
        // regenerating during a live run would mark that run's dispatch marker as an unknown
        // outcome, block the regeneration on the acknowledgement gate, and then fail the live run
        // on its next save — after a request that may already have been billed. The guard is held
        // through the plan step because planning writes both the prior and its successor, and both
        // belong to this chapter.
        let _owned = self.locks.acquire(prior.edition_id, prior.chapter)?;
        if let Some(recovered) = store.lease()?.recover(&prior, Utc::now())? {
            prior = recovered;
        }
        // Two records are involved, so the manager is the only place that can ask these. The
        // rules themselves stay on the aggregate.
        let existing: Vec<ChapterOperation> = store
            .list()?
            .into_iter()
            .filter(|operation| operation.kind() == OperationKind::TranslateChapter)
            .collect();
        // Heal an interrupted supersede before deciding: if a child already exists, this
        // attempt is superseded in fact even when the crash lost the status write. Without
        // this the record would keep looking current for as long as the child lived.
        if let Some(child) = existing
            .iter()
            .find(|operation| operation.supersedes == Some(prior.id))
            .cloned()
        {
            if prior.status != OperationStatus::Superseded {
                let mut healed = prior.clone();
                healed.reconcile_supersession(&child, Utc::now())?;
                store.lease()?.save(&prior, &healed)?;
                prior = healed;
            }
            let tip = ChapterOperation::live_tip(&existing, prior.id);
            let advice = tip
                .map(|tip| format!(" Regenerate attempt {} ({}) instead.", tip.attempt, tip.id))
                .unwrap_or_default();
            anyhow::bail!(
                "Attempt {} has already been superseded by a later attempt.{advice}",
                prior.attempt
            );
        }
        prior.ensure_regenerable()?;
        // Defensive: the healing above should make this unreachable, but a fork must remain
        // inexpressible even if a future entry point skips the healing step.
        ChapterOperation::ensure_no_successor(&existing, prior.id)?;
        self.plan(edition, request, Some(prior))
    }

    fn plan(
        &self,
        edition: &Path,
        request: GenerationRequest,
        prior: Option<ChapterOperation>,
    ) -> Result<GenerationPreview> {
        let manifest =
            TranslationStore::load_edition(edition)?.context("Edition manifest is missing")?;
        // Lineage before reading. Shared guidance belongs to exactly one source book, so a
        // caller-supplied path that does not match the edition's durable lineage must refuse:
        // quietly planning with edition guidance alone would hide the missing half.
        let source = TranslationStore::load_source(&request.source).with_context(|| {
            format!(
                "The source book for this edition is unavailable: {}",
                request.source.display()
            )
        })?;
        let source = source.context("The source book is not registered")?;
        ensure!(
            source.source_id == manifest.source_id,
            "The source book does not belong to this edition's lineage"
        );
        // Both homes, labelled and verbatim, through the one canonical reader assessment also
        // uses. Callers supply no guidance text: the plan reads what is durable now.
        let sources = translation_evidence::read(edition, &request.source)?;
        let knowledge_allowance = sources.allowance(request.budget);
        let plan_knowledge = sources.plan_knowledge(knowledge_allowance);

        let workspace = self.editorial.open(edition)?;
        let chapter_source = workspace
            .chapters
            .iter()
            .find(|candidate| candidate.id == request.chapter)
            .map(|candidate| candidate.source.clone())
            .context("Chapter source text is unavailable")?;
        let previous_accepted = workspace
            .state
            .chapters
            .iter()
            .find(|chapter| chapter.id == request.chapter)
            .and_then(|chapter| chapter.acceptances.last())
            .map(|accepted| accepted.translation.clone());
        let previous_text = previous_accepted
            .as_ref()
            .map(|id| EditorialStore::read_snapshot(edition, id))
            .transpose()?;

        let assembly = self.contexts.assemble(&ContextRequest {
            budget: request.budget,
            instructions: &sources.instructions,
            chapter_source: &chapter_source,
            previous_accepted: previous_text.as_deref(),
            // Surrounding material is optional and currently omitted: the workspace cannot
            // yet offer adjacent chapters without inventing relevance.
            neighbours: &[],
            knowledge_reserve_tokens: knowledge_allowance,
        })?;
        let plan = match assembly {
            Assembly::Refused(refusal) => return Ok(GenerationPreview::Refused(refusal)),
            Assembly::Fits(plan) => plan,
        };
        // Guidance goes in first and refuses if it cannot fit. Terminology is trimmed instead,
        // and the trim is disclosed by the preview. Never the other way round.
        let guidance_tokens = sources.guidance_tokens();
        if guidance_tokens > knowledge_allowance {
            return Ok(GenerationPreview::Refused(ContextRefusal {
                message: format!(
                    "Active authorial guidance needs {guidance_tokens} tokens but one batch's \
                     knowledge allowance is {knowledge_allowance}. Disable knowledge entries or \
                     choose a model with a larger window; guidance is never shortened silently."
                ),
                reason: RefusalReason::KnowledgeExceedsReserve {
                    knowledge_tokens: guidance_tokens,
                    allowance_tokens: knowledge_allowance,
                },
                summary: plan.summary,
            }));
        }

        let store = OperationStore::new(edition);
        let lease = store.lease()?;

        let frozen = translation_evidence::freeze(&lease, &sources)?;
        let instructions = frozen.instructions;
        let knowledge_snapshot = frozen.knowledge;
        let knowledge_selector = sources.selector(self.contexts.estimator());
        let inputs = self
            .evidence(
                &workspace,
                request.chapter,
                instructions,
                knowledge_snapshot,
            )?
            .context("Chapter does not belong to this edition")?;
        let segmented = self.contexts.segment(&chapter_source);
        // Freeze what each batch will send. The selection is computed once, here, from the
        // snapshot and the planned passage range; a resume reads it instead of asking a later
        // build to agree.
        let mut planned_batches = Vec::with_capacity(plan.batches.len());
        for batch in &plan.batches {
            let slice: Vec<&str> = segmented
                .get(batch.passage_start as usize..batch.passage_end as usize)
                .context("Planned passage range is outside the captured chapter")?
                .iter()
                .map(|passage| passage.text)
                .collect();
            let frozen =
                translation_evidence::freeze_batch(&lease, &sources, knowledge_allowance, &slice)?;
            planned_batches.push(
                PlannedBatch::planned(
                    batch.index,
                    batch.passage_start,
                    batch.passage_end,
                    batch.estimated_input_tokens,
                    batch.reserved_output_tokens,
                )
                .with_knowledge(frozen.knowledge)
                .with_knowledge_facts(frozen.facts),
            );
        }

        let (attempt, supersedes) = match &prior {
            Some(prior) => (prior.regeneration_attempt()?, Some(prior.id)),
            None => (1, None),
        };
        let operation = ChapterOperation::translate(
            TranslationPlan {
                edition_id: manifest.edition_id,
                chapter: request.chapter,
                attempt,
                supersedes,
                model: request.model,
                budget: OperationBudget {
                    context_window: request.budget.context_window,
                    reserved_output: request.budget.reserved_output,
                    safety_headroom: request.budget.safety_headroom,
                    protocol_overhead: request.budget.protocol_overhead,
                    reasoning_effort: request.effort,
                },
                inputs,
                batches: planned_batches,
                estimator: plan.summary.estimator.clone(),
                partition: Partition::new(
                    self.contexts.segmenter(),
                    segmentation_digest(&segmented),
                )?,
                knowledge_selector,
                knowledge_facts: plan_knowledge,
            },
            Utc::now(),
        )?;
        if let Some(prior) = &prior {
            ChapterOperation::ensure_supersedes(&operation, prior)?;
        }
        lease.save_new(&operation)?;
        if let Some(prior) = prior {
            let mut superseded = prior.clone();
            superseded.supersede(Utc::now())?;
            lease.save(&prior, &superseded)?;
        }
        Ok(GenerationPreview::Planned {
            operation,
            summary: plan.summary,
        })
    }

    /// Run or resume the missing batches of one operation.
    pub async fn run(
        &self,
        edition: &Path,
        id: OperationId,
        provider: &dyn TranslationProvider,
    ) -> Result<GenerationOutcome> {
        let store = OperationStore::new(edition);
        let mut operation = store.lease()?.load(id)?;
        // Ownership and the stop handle begin together. A dispatch marker can only be abandoned
        // if no live run owns the chapter, and ownership is the only thing that proves that: a
        // second run for a busy chapter fails here, before it can mark a live request's outcome
        // unknown. Registering inside the same critical section means there is no instant where
        // the chapter is owned but nothing can stop it.
        let (_owned, signal) = self.begin_run(operation.edition_id, operation.chapter, id)?;

        // Disclose an outcome a crash left unknown before anything else happens.
        let recovered = store.lease()?.recover(&operation, Utc::now())?;
        if let Some(recovered) = recovered {
            operation = recovered;
        }
        if matches!(
            operation.status,
            OperationStatus::Completed | OperationStatus::Superseded
        ) {
            return Ok(GenerationOutcome::AlreadyFinished(operation));
        }
        let unknown = operation.unacknowledged_unknown();
        if !unknown.is_empty() {
            return Ok(GenerationOutcome::NeedsAcknowledgement {
                operation,
                batches: unknown,
            });
        }
        let current = self
            .current_inputs(edition, &operation)?
            .context("The chapter no longer exists in this edition")?;

        let manifest =
            TranslationStore::load_edition(edition)?.context("Edition manifest is missing")?;
        let source_text = EditorialStore::read_snapshot(edition, &current.chapter_source)?;
        let segmented = self.contexts.segment(&source_text);
        // The whole resume decision is one call: inputs and partition together, compared by
        // the aggregate over the kind-exhaustive pair. This loop holds no half of the rule.
        // The selector is part of the work identity: a build that would choose differently must
        // refuse the resume rather than send a block the plan never saw.
        let knowledge_selector = operation
            .translation()?
            .inputs
            .knowledge
            .is_some()
            .then(|| knowledge_selection::selector_identity(self.contexts.estimator()));
        // The facts are frozen plan state, not something a resume recomputes; carry the
        // recorded value so the comparison stays about evidence and partition.
        let knowledge_facts = operation.translation()?.knowledge_facts;
        let current_work = OperationWork::TranslateChapter(TranslationWork {
            inputs: current,
            partition: Partition::new(self.contexts.segmenter(), segmentation_digest(&segmented))?,
            knowledge_selector,
            knowledge_facts,
        });
        match operation.resume_verdict(&current_work) {
            ResumeVerdict::Matches => {}
            ResumeVerdict::EvidenceChanged => {
                return Ok(GenerationOutcome::InputsChanged { operation });
            }
            ResumeVerdict::PartitionChanged => {
                return Ok(GenerationOutcome::SegmentationChanged { operation });
            }
            ResumeVerdict::KnowledgeSelectionChanged => {
                return Ok(GenerationOutcome::KnowledgeSelectionChanged { operation });
            }
        }
        let instructions = match &operation.translation()?.inputs.instructions {
            Some(id) => EditorialStore::read_snapshot(edition, id)?,
            None => String::new(),
        };
        // The selection is frozen with the plan: the run reads exactly the block the plan
        // recorded, never today's knowledge and never a fresh recomputation.
        let accepted = operation
            .translation()?
            .inputs
            .previous_accepted
            .as_ref()
            .map(|id| EditorialStore::read_snapshot(edition, id))
            .transpose()?;

        // A resume dispatches only what the record says is missing. Explicitly retryable
        // batches are returned to `Planned` here; nothing else is ever re-queued.
        let resumable = operation.resumable_batches();
        if resumable.iter().any(|index| operation.needs_reset(*index)) {
            let mut reset = operation.clone();
            for index in &resumable {
                if reset.needs_reset(*index) {
                    reset.reset_for_retry(*index, Utc::now())?;
                }
            }
            store.lease()?.save(&operation, &reset)?;
            operation = reset;
        }

        for index in operation.resumable_batches() {
            if signal.signal().is_cancelled() {
                operation = crate::managers::operation_runs::cancel_owned(edition, operation)?;
                return Ok(GenerationOutcome::Cancelled(operation));
            }
            let batch = operation.batch(index)?;
            let (start, end) = batch
                .scope
                .as_source_passages()
                .context("A translation runner cannot dispatch a batch without source passages")?;
            let slice: Vec<&str> = segmented
                .get(start as usize..end as usize)
                .context("Planned passage range is outside the captured chapter")?
                .iter()
                .map(|passage| passage.text)
                .collect();
            let knowledge = match &batch.knowledge {
                Some(id) => EditorialStore::read_snapshot(edition, id)?,
                None => String::new(),
            };
            let messages = self.prompts.messages(&BatchPrompt {
                instructions: &instructions,
                knowledge: &knowledge,
                source_language: manifest.source_language.as_str(),
                target_language: manifest.target_language.as_str(),
                previous_accepted: accepted.as_deref(),
                neighbours: &[],
                passages: &slice,
            });
            let request = TranslationRequest {
                model: operation.model.model.clone(),
                messages,
                reserved_output_tokens: batch.reserved_output_tokens,
                // The plan's fact, not the connection's current setting.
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
            match provider.translate(request, signal.signal().clone()).await {
                Ok(response) => {
                    // The response contract numbers the passages of this batch from one;
                    // the batch index itself is not part of what a model sees.
                    let numbered: Vec<(u32, &str)> = (1..=slice.len() as u32)
                        .zip(slice.iter().copied())
                        .collect();
                    let report = self.validator.validate(&ValidationRequest {
                        passages: &numbered,
                        response: &response.text,
                    });
                    if report.accepted() {
                        operation = store.lease()?.record_output(
                            &operation,
                            index,
                            &response.text,
                            response.usage,
                            Utc::now(),
                        )?;
                    } else {
                        operation = store.lease()?.record_rejection(
                            &operation,
                            index,
                            &response.text,
                            report.summary(),
                            Utc::now(),
                        )?;
                        break;
                    }
                }
                Err(error) if error.kind == ProviderErrorKind::Cancelled => {
                    operation = crate::managers::operation_runs::cancel_owned(edition, operation)?;
                    return Ok(GenerationOutcome::Cancelled(operation));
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

        let mut settled = operation.clone();
        settled.settle(Utc::now())?;
        store.lease()?.save(&operation, &settled)?;
        operation = settled;
        Ok(match operation.status {
            OperationStatus::Completed => GenerationOutcome::Completed(operation),
            _ => GenerationOutcome::Incomplete(operation),
        })
    }

    /// A plain read: no recovery, no writes. Progress display must use this, because the
    /// dispatch marker of a request that is still in flight is indistinguishable from the
    /// marker of a crashed one. Recovery belongs to `inspect`, which knows whether anything
    /// owns the chapter.
    pub fn read(&self, edition: &Path, id: OperationId) -> Result<ChapterOperation> {
        OperationStore::new(edition).lease()?.load(id)
    }

    /// Read one operation, disclosing any outcome a crash left unknown first. Recovery is
    /// part of reading because a status must never be presented as current when the durable
    /// evidence already says the outcome is unknown — but only when nothing in this process
    /// still owns the chapter. Otherwise a live request's marker would be read as a crash.
    pub fn inspect(&self, edition: &Path, id: OperationId) -> Result<ChapterOperation> {
        let operation = self.read(edition, id)?;
        // Recovering is a write, so a reader that wants to recover must briefly own the chapter.
        // If a live run owns it, the read stays as it is: "dispatched" is true and the outcome is
        // simply not known yet. This closes the window where a run could acquire between an idle
        // check and the recovery write.
        let Ok(_owned) = self.locks.acquire(operation.edition_id, operation.chapter) else {
            return Ok(operation);
        };
        let store = OperationStore::new(edition);
        match store.lease()?.recover(&operation, Utc::now())? {
            Some(recovered) => Ok(recovered),
            None => Ok(operation),
        }
    }

    /// Every attempt this edition remembers, newest first. Each record is recovered before it
    /// is returned, for the same reason `inspect` does: the list is what a user resumes from.
    pub fn operations(&self, edition: &Path) -> Result<Vec<ChapterOperation>> {
        let mut operations: Vec<ChapterOperation> = OperationStore::new(edition)
            .list()?
            .into_iter()
            // Attempts of other kinds are different work; showing them among translation
            // attempts would offer the wrong thing to regenerate or resume.
            .filter(|operation| operation.kind() == OperationKind::TranslateChapter)
            .collect();
        for operation in &mut operations {
            *operation = self.inspect(edition, operation.id)?;
        }
        operations.sort_by(|left, right| {
            right
                .created_at
                .cmp(&left.created_at)
                .then(right.attempt.cmp(&left.attempt))
        });
        Ok(operations)
    }

    /// Record that a human accepted the possible cost of a batch whose outcome is unknown.
    /// Nothing is resent here; this only unlocks an explicit retry.
    pub fn acknowledge(
        &self,
        edition: &Path,
        id: OperationId,
        batches: &[u32],
    ) -> Result<ChapterOperation> {
        let store = OperationStore::new(edition);
        let mut operation = store.lease()?.load(id)?;
        // Acknowledging may write recovery, so it must own the chapter. A busy chapter fails
        // fast with the registry's own message instead of racing the live run.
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

    /// Stop new dispatch. Active requests are not interrupted here; adapters observe the
    /// shared cancellation signal.
    pub fn cancel(&self, edition: &Path, id: OperationId) -> Result<ChapterOperation> {
        let store = OperationStore::new(edition);
        let current = store.lease()?.load(id)?;
        // The same discriminator as everywhere else: can this caller take ownership? If it can,
        // nothing is running and settling is safe. If it cannot, the live run owns the record,
        // so it observes the signal and settles itself — writing here would invalidate the
        // revision it holds and could fail it after a request was already billed.
        self.runs.cancel(&self.locks, edition, current)
    }

    /// What this process is running right now, and the handle that stops it.
    pub fn running_operations(&self) -> Vec<OperationId> {
        self.runs.ids()
    }

    fn begin_run(
        &self,
        edition: EditionId,
        chapter: ChapterId,
        id: OperationId,
    ) -> Result<(ChapterGenerationLease<'_>, RunSignal<'_>)> {
        self.runs.begin(&self.locks, edition, chapter, id)
    }

    /// The one place editorial facts become operation evidence. Preview and resume both use
    /// it, so a future field cannot be set in one and forgotten in the other.
    fn evidence(
        &self,
        workspace: &EditorialWorkspace,
        chapter: ChapterId,
        instructions: Option<SnapshotId>,
        knowledge: Option<SnapshotId>,
    ) -> Result<Option<TranslationInputs>> {
        let Some(found) = workspace
            .state
            .chapters
            .iter()
            .find(|candidate| candidate.id == chapter)
        else {
            return Ok(None);
        };
        Ok(Some(TranslationInputs {
            source_manuscript: workspace.state.manuscript.clone(),
            chapter_source: found.source.clone(),
            previous_source: None,
            previous_accepted: found.acceptances.last().map(|a| a.translation.clone()),
            instructions,
            knowledge,
        }))
    }

    /// Recompute the evidence a resume must still match. Instructions and knowledge are
    /// pinned by the plan itself, so only editorial state can drift here.
    fn current_inputs(
        &self,
        edition: &Path,
        operation: &ChapterOperation,
    ) -> Result<Option<TranslationInputs>> {
        let workspace = self.editorial.open(edition)?;
        self.evidence(
            &workspace,
            operation.chapter,
            operation.translation()?.inputs.instructions.clone(),
            operation.translation()?.inputs.knowledge.clone(),
        )
    }
}
