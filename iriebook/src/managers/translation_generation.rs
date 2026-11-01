//! Generation orchestration over durable operations.
//!
//! The manager owns the hold-and-release of the chapter-local lock and the ordering of
//! dispatch markers versus records; the store exposes primitives and never decides locking.
//! No edition lease is held across a provider call.

use crate::{
    engines::{
        traits::TranslationContextEngine,
        translation::{
            context_budget::{
                Assembly, ContextBudget, ContextRefusal, ContextRequest, ContextSummary, passages,
            },
            prompt_assembly::{self, BatchPrompt},
        },
    },
    managers::{
        editorial_manager::EditorialManager,
        generation_locks::{ChapterGenerationLease, ChapterGenerationLocks},
    },
    resource_access::{
        editorial_store::EditorialStore,
        translation_operations::OperationStore,
        translation_provider::{
            CancellationSignal, ProviderErrorKind, TranslationProvider, TranslationRequest,
        },
        translation_store::TranslationStore,
    },
    utilities::{
        translation_chapters::ChapterId,
        translation_operations::{
            BatchOutcome, OperationBudget, OperationId, OperationInputs, OperationKind,
            OperationPlan, OperationStatus, PlannedBatch, TranslationOperation,
        },
    },
};
use anyhow::{Context, Result};
use chrono::Utc;
use std::{path::Path, sync::Arc};

pub struct TranslationGenerationManager {
    editorial: Arc<EditorialManager>,
    contexts: Arc<dyn TranslationContextEngine>,
    locks: Arc<ChapterGenerationLocks>,
}

/// What the caller asks for. Role and model selection arrive resolved; the manager records
/// them as provenance rather than resolving them again.
pub struct GenerationRequest {
    pub chapter: ChapterId,
    pub model: crate::utilities::translation_operations::ModelProvenance,
    pub budget: ContextBudget,
    pub instructions: String,
}

// Shaped for one call at a time; boxing would only add indirection.
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum GenerationPreview {
    Planned {
        operation: TranslationOperation,
        summary: ContextSummary,
    },
    Refused(ContextRefusal),
}

#[derive(Debug)]
pub enum GenerationOutcome {
    Completed(TranslationOperation),
    Incomplete(TranslationOperation),
    Cancelled(TranslationOperation),
    /// A dispatched batch may already have run and been billed. Nothing is resent until a
    /// human acknowledges each of these.
    NeedsAcknowledgement {
        operation: TranslationOperation,
        batches: Vec<u32>,
    },
    /// The evidence the plan was made from has changed. A new attempt is required.
    InputsChanged {
        operation: TranslationOperation,
    },
    AlreadyFinished(TranslationOperation),
}

impl TranslationGenerationManager {
    pub fn new(
        editorial: Arc<EditorialManager>,
        contexts: Arc<dyn TranslationContextEngine>,
        locks: Arc<ChapterGenerationLocks>,
    ) -> Self {
        Self {
            editorial,
            contexts,
            locks,
        }
    }

    pub fn locks(&self) -> &Arc<ChapterGenerationLocks> {
        &self.locks
    }

    /// Assemble the bounded plan, persist it durably, and return the safe summary. A refusal
    /// persists nothing: there is no half-planned operation to clean up.
    pub fn preview(&self, edition: &Path, request: GenerationRequest) -> Result<GenerationPreview> {
        let workspace = self.editorial.open(edition)?;
        let chapter = workspace
            .state
            .chapters
            .iter()
            .find(|chapter| chapter.id == request.chapter)
            .context("Chapter does not belong to this edition")?;
        let source_text = workspace
            .chapters
            .iter()
            .find(|candidate| candidate.id == request.chapter)
            .map(|candidate| candidate.source.clone())
            .context("Chapter source text is unavailable")?;
        let previous_accepted = chapter
            .acceptances
            .last()
            .map(|accepted| &accepted.translation);
        let previous_text = previous_accepted
            .map(|id| EditorialStore::read_snapshot(edition, id))
            .transpose()?;

        let assembly = self.contexts.assemble(&ContextRequest {
            budget: request.budget,
            instructions: &request.instructions,
            chapter_source: &source_text,
            previous_accepted: previous_text.as_deref(),
            // Surrounding material is optional and currently omitted: the workspace cannot
            // yet offer adjacent chapters without inventing relevance.
            neighbours: &[],
        })?;

        let plan = match assembly {
            Assembly::Refused(refusal) => return Ok(GenerationPreview::Refused(refusal)),
            Assembly::Fits(plan) => plan,
        };

        let manifest =
            TranslationStore::load_edition(edition)?.context("Edition manifest is missing")?;
        let store = OperationStore::new(edition);
        let lease = store.lease()?;

        let instructions = if request.instructions.trim().is_empty() {
            None
        } else {
            Some(lease.store_snapshot(&request.instructions)?)
        };

        let operation = TranslationOperation::plan(
            OperationPlan {
                kind: OperationKind::TranslateChapter,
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
                },
                inputs: OperationInputs {
                    source_manuscript: workspace.state.manuscript.clone(),
                    chapter_source: chapter.source.clone(),
                    previous_source: None,
                    previous_accepted: previous_accepted.cloned(),
                    instructions,
                    knowledge: None,
                },
                batches: plan
                    .batches
                    .iter()
                    .map(|batch| {
                        PlannedBatch::planned(
                            batch.index,
                            batch.passage_start,
                            batch.passage_end,
                            batch.estimated_input_tokens,
                            batch.reserved_output_tokens,
                        )
                    })
                    .collect(),
                estimator: plan.summary.estimator.clone(),
            },
            Utc::now(),
        )?;
        lease.save_new(&operation)?;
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
        cancellation: &CancellationSignal,
    ) -> Result<GenerationOutcome> {
        let store = OperationStore::new(edition);
        let mut operation = store.lease()?.load(id)?;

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
        let unknown: Vec<u32> = operation
            .batches
            .iter()
            .filter(|batch| {
                matches!(
                    batch.outcome,
                    crate::utilities::translation_operations::BatchOutcome::OutcomeUnknown { .. }
                )
            })
            .filter(|batch| !operation.acknowledged_unknown.contains(&batch.index))
            .map(|batch| batch.index)
            .collect();
        if !unknown.is_empty() {
            return Ok(GenerationOutcome::NeedsAcknowledgement {
                operation,
                batches: unknown,
            });
        }
        if !operation.resumes_with(
            &self
                .current_inputs(edition, &operation)?
                .context("The chapter no longer exists in this edition")?,
        ) {
            return Ok(GenerationOutcome::InputsChanged { operation });
        }

        // A resume dispatches only what the record says is missing. Explicitly retryable
        // batches (a recorded failure, or an unknown outcome a human acknowledged) are
        // returned to `Planned` here; nothing else is ever re-queued.
        let resumable = operation.resumable_batches();
        if resumable.iter().any(|index| {
            operation
                .batch(*index)
                .map(|batch| batch.outcome != BatchOutcome::Planned)
                .unwrap_or(false)
        }) {
            let mut reset = operation.clone();
            for index in &resumable {
                if reset.batch(*index)?.outcome != BatchOutcome::Planned {
                    reset.reset_for_retry(*index, Utc::now())?;
                }
            }
            store.lease()?.save(&operation, &reset)?;
            operation = reset;
        }

        let _held: ChapterGenerationLease<'_> = self
            .locks
            .acquire(operation.edition_id, operation.chapter)?;
        let manifest =
            TranslationStore::load_edition(edition)?.context("Edition manifest is missing")?;
        let source_text = EditorialStore::read_snapshot(edition, &operation.inputs.chapter_source)?;
        let segmented = passages(&source_text);
        let instructions = match &operation.inputs.instructions {
            Some(id) => EditorialStore::read_snapshot(edition, id)?,
            None => String::new(),
        };
        let accepted = operation
            .inputs
            .previous_accepted
            .as_ref()
            .map(|id| EditorialStore::read_snapshot(edition, id))
            .transpose()?;

        for index in operation.resumable_batches() {
            if cancellation.is_cancelled() {
                operation = self.cancel_locked(edition, operation)?;
                return Ok(GenerationOutcome::Cancelled(operation));
            }
            let batch = operation.batch(index)?;
            let slice: Vec<&str> = segmented
                .get(batch.passage_start as usize..batch.passage_end as usize)
                .context("Planned passage range is outside the captured chapter")?
                .iter()
                .map(|passage| passage.text)
                .collect();
            let messages = prompt_assembly::messages(&BatchPrompt {
                instructions: &instructions,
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
            };
            let digest = format!(
                "sha256:{}",
                crate::utilities::editorial::SnapshotId::for_text(
                    &serde_json::to_string(&request).context("Cannot digest the request")?
                )
                .as_str()
            );

            operation = store
                .lease()?
                .dispatch(&operation, index, digest, Utc::now())?;
            match provider.translate(request, cancellation.clone()).await {
                Ok(response) if response.text.trim().is_empty() => {
                    operation = store.lease()?.record_failure(
                        &operation,
                        index,
                        "The provider returned no translatable text; nothing was accepted",
                        Utc::now(),
                    )?;
                    break;
                }
                Ok(response) => {
                    operation = store.lease()?.record_output(
                        &operation,
                        index,
                        &response.text,
                        response.usage,
                        Utc::now(),
                    )?;
                }
                Err(error) if error.kind == ProviderErrorKind::Cancelled => {
                    operation = self.cancel_locked(edition, operation)?;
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

    /// Stop new dispatch. Active requests are not interrupted here; adapters observe the
    /// shared cancellation signal.
    pub fn cancel(&self, edition: &Path, id: OperationId) -> Result<TranslationOperation> {
        let store = OperationStore::new(edition);
        let current = store.lease()?.load(id)?;
        self.cancel_locked(edition, current)
    }

    fn cancel_locked(
        &self,
        edition: &Path,
        current: TranslationOperation,
    ) -> Result<TranslationOperation> {
        let store = OperationStore::new(edition);
        let mut cancelled = current.clone();
        cancelled.request_cancel(Utc::now())?;
        store.lease()?.save(&current, &cancelled)?;
        let mut settled = cancelled.clone();
        settled.settle(Utc::now())?;
        store.lease()?.save(&cancelled, &settled)?;
        Ok(settled)
    }

    /// Recompute the evidence a resume must still match. Instructions and knowledge are
    /// pinned by the plan itself, so only editorial state can drift here.
    fn current_inputs(
        &self,
        edition: &Path,
        operation: &TranslationOperation,
    ) -> Result<Option<OperationInputs>> {
        let workspace = self.editorial.open(edition)?;
        let Some(chapter) = workspace
            .state
            .chapters
            .iter()
            .find(|chapter| chapter.id == operation.chapter)
        else {
            return Ok(None);
        };
        Ok(Some(OperationInputs {
            source_manuscript: workspace.state.manuscript.clone(),
            chapter_source: chapter.source.clone(),
            previous_source: None,
            previous_accepted: chapter.acceptances.last().map(|a| a.translation.clone()),
            instructions: operation.inputs.instructions.clone(),
            knowledge: operation.inputs.knowledge.clone(),
        }))
    }
}
