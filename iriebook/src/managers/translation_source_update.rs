//! Source-update orchestration over durable operations.
//!
//! The manager recomputes the source diff, plans bounded change clusters, freezes the
//! selected knowledge and guidance, dispatches only missing batches, resolves every model
//! response against the exact change set, and publishes one immutable proposal. It holds no
//! edition lease across a provider call and never applies an edit itself.

use crate::{
    engines::{
        traits::{
            SourceEvolutionEngine, SourceUpdatePlanningEngine, SourceUpdatePromptEngine,
            TranslationContextEngine,
        },
        translation::{
            context_budget::ContextBudget,
            knowledge_selection,
            source_update_planning::{
                SourceUpdateBatch, SourceUpdatePlanOutcome, SourceUpdatePlanningRequest,
                SourceUpdateRefusal, SourceUpdateRefusalReason,
            },
            source_update_prompt::{SourceUpdatePrompt, budget_counts},
        },
    },
    managers::{
        editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks,
        operation_runs::{self, OperationRuns, RunPreparation},
        translation_evidence,
    },
    resource_access::{
        chapter_operations::OperationStore,
        editorial_store::EditorialStore,
        source_update_proposal_store::SourceUpdateProposalStore,
        translation_provider::{ProviderErrorKind, TranslationProvider, TranslationRequest},
        translation_store::TranslationStore,
    },
    utilities::{
        chapter_operations::{
            BatchOutcome, BatchScope, ChapterOperation, ModelProvenance, OperationBudget,
            OperationId, OperationKind, OperationStatus, OperationWork, PlannedBatch,
            ReasoningEffort, ResumeVerdict, SourceUpdateInputs, SourceUpdatePlan, SourceUpdateWork,
        },
        editorial::SnapshotId,
        source_evolution::SourceChangeSet,
        source_update_proposal::{
            SourceUpdateProposal, SourceUpdateProvenance, resolve_model_response,
        },
        translation::{EditionManifest, LanguageTag},
        translation_chapters::ChapterId,
    },
};
use anyhow::{Context, Result, ensure};
use chrono::Utc;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub struct TranslationSourceUpdateManager {
    editorial: Arc<EditorialManager>,
    contexts: Arc<dyn TranslationContextEngine>,
    changes: Arc<dyn SourceEvolutionEngine>,
    planner: Arc<dyn SourceUpdatePlanningEngine>,
    prompts: Arc<dyn SourceUpdatePromptEngine>,
    locks: Arc<ChapterGenerationLocks>,
    runs: OperationRuns,
}

pub struct SourceUpdateRequest {
    pub chapter: ChapterId,
    pub model: ModelProvenance,
    pub budget: ContextBudget,
    pub effort: ReasoningEffort,
    pub review_language: String,
    /// The original book this edition descends from. Validated against durable lineage before
    /// shared guidance is read, so a wrong path refuses rather than silently dropping it.
    pub source: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceUpdateSummary {
    pub change_count: u32,
    pub batches: Vec<SourceUpdateBatch>,
    pub essential_input_tokens: u32,
    pub per_change_context_tokens: u32,
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum SourceUpdatePreview {
    Planned {
        operation: ChapterOperation,
        summary: SourceUpdateSummary,
    },
    NoChanges,
    Refused(SourceUpdateRefusal),
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum SourceUpdateOutcome {
    Completed {
        operation: ChapterOperation,
        proposal: SourceUpdateProposal,
    },
    AlreadyFinished {
        operation: ChapterOperation,
        proposal: SourceUpdateProposal,
    },
    Incomplete(ChapterOperation),
    Cancelled(ChapterOperation),
    NeedsAcknowledgement {
        operation: ChapterOperation,
        batches: Vec<u32>,
    },
    InputsChanged(ChapterOperation),
    PartitionChanged(ChapterOperation),
    KnowledgeSelectionChanged(ChapterOperation),
    Refused(SourceUpdateRefusal),
}

struct ChapterSources {
    manifest: EditionManifest,
    covered_source: SnapshotId,
    observed_source: SnapshotId,
    observed_manuscript: SnapshotId,
    change_set: SourceChangeSet,
    working: SnapshotId,
    working_text: String,
    previous_accepted: Option<SnapshotId>,
    accepted_text: Option<String>,
}

struct ChapterEvidence {
    chapter: ChapterSources,
    instructions: String,
    knowledge: String,
    knowledge_selector: Option<String>,
    knowledge_facts: Option<crate::utilities::chapter_operations::PlanKnowledge>,
    counts: crate::engines::translation::source_update_prompt::SourceUpdateBudgetCounts,
}

#[allow(clippy::large_enum_variant)]
enum EvidenceLoad {
    Ready(ChapterEvidence),
    NoChanges,
    KnowledgeRefused {
        guidance_tokens: u32,
        allowance_tokens: u32,
    },
}

#[allow(clippy::large_enum_variant)]
enum CurrentWork {
    Ready {
        work: SourceUpdateWork,
        change_set: SourceChangeSet,
    },
    NoChanges,
    Refused(SourceUpdateRefusal),
}

impl Default for TranslationSourceUpdateManager {
    fn default() -> Self {
        use crate::engines::translation::contracts::{
            SourceChanges, SourceUpdatePlanner, SourceUpdatePrompts,
        };
        Self::new(
            Arc::new(EditorialManager::default()),
            Arc::new(crate::engines::translation::context_budget::ContextBudgetEngine),
            Arc::new(SourceChanges),
            Arc::new(SourceUpdatePlanner),
            Arc::new(SourceUpdatePrompts),
            Arc::new(ChapterGenerationLocks::new()),
        )
    }
}

impl TranslationSourceUpdateManager {
    pub fn new(
        editorial: Arc<EditorialManager>,
        contexts: Arc<dyn TranslationContextEngine>,
        changes: Arc<dyn SourceEvolutionEngine>,
        planner: Arc<dyn SourceUpdatePlanningEngine>,
        prompts: Arc<dyn SourceUpdatePromptEngine>,
        locks: Arc<ChapterGenerationLocks>,
    ) -> Self {
        Self {
            editorial,
            contexts,
            changes,
            planner,
            prompts,
            locks,
            runs: OperationRuns::new(),
        }
    }

    pub fn locks(&self) -> &Arc<ChapterGenerationLocks> {
        &self.locks
    }

    pub fn preview(
        &self,
        edition: &Path,
        request: SourceUpdateRequest,
    ) -> Result<SourceUpdatePreview> {
        let review_language = LanguageTag::parse(&request.review_language)?
            .as_str()
            .to_owned();
        let evidence = match self.load_evidence(
            edition,
            &request.source,
            request.chapter,
            request.budget,
            &review_language,
        )? {
            EvidenceLoad::Ready(evidence) => evidence,
            EvidenceLoad::NoChanges => return Ok(SourceUpdatePreview::NoChanges),
            EvidenceLoad::KnowledgeRefused {
                guidance_tokens,
                allowance_tokens,
            } => {
                return Ok(SourceUpdatePreview::Refused(SourceUpdateRefusal {
                    message: format!(
                        "Active guidance needs {guidance_tokens} tokens but the knowledge allowance \
                         is {allowance_tokens}; guidance is never shortened silently."
                    ),
                    reason: SourceUpdateRefusalReason::KnowledgeSelectionExceedsAllowance {
                        guidance_tokens,
                        allowance_tokens,
                    },
                }));
            }
        };

        let planner_request = SourceUpdatePlanningRequest {
            changes: &evidence.chapter.change_set,
            budget: request.budget,
            essential_input_tokens: evidence.counts.essential_input_tokens,
            per_change_context_tokens: evidence.counts.per_change_context_tokens,
            estimator: self.contexts.estimator(),
        };
        let packing = match self.planner.plan(&planner_request)? {
            SourceUpdatePlanOutcome::Planned(packing) => packing,
            SourceUpdatePlanOutcome::NoChanges => return Ok(SourceUpdatePreview::NoChanges),
            SourceUpdatePlanOutcome::Refused(refusal) => {
                return Ok(SourceUpdatePreview::Refused(refusal));
            }
        };

        let store = OperationStore::new(edition);
        let lease = store.lease()?;
        let instructions = if evidence.instructions.trim().is_empty() {
            None
        } else {
            Some(lease.store_snapshot(&evidence.instructions)?)
        };
        let knowledge = if evidence.knowledge.trim().is_empty() {
            None
        } else {
            Some(lease.store_snapshot(&evidence.knowledge)?)
        };
        let inputs = SourceUpdateInputs::new(
            evidence.chapter.observed_manuscript.clone(),
            evidence.chapter.covered_source.clone(),
            evidence.chapter.observed_source.clone(),
            evidence.chapter.previous_accepted.clone(),
            evidence.chapter.working.clone(),
            instructions,
            knowledge.clone(),
            evidence.chapter.manifest.source_language.as_str(),
            evidence.chapter.manifest.target_language.as_str(),
            review_language,
            &evidence.chapter.change_set,
        )?;
        let batches: Vec<PlannedBatch> = packing
            .batches
            .iter()
            .map(|batch| {
                PlannedBatch::planned(
                    batch.index,
                    0,
                    0,
                    batch.estimated_input_tokens,
                    batch.reserved_output_tokens,
                )
                .with_scope(BatchScope::change_clusters(
                    batch.change_start,
                    batch.change_end,
                ))
                .with_knowledge(knowledge.clone())
            })
            .collect();
        let operation = ChapterOperation::update_source(
            SourceUpdatePlan {
                edition_id: evidence.chapter.manifest.edition_id,
                chapter: request.chapter,
                attempt: 1,
                supersedes: None,
                model: request.model,
                budget: operation_budget(request.budget, request.effort),
                inputs,
                batches,
                estimator: self.contexts.estimator().to_owned(),
                partition: packing.partition.clone(),
                knowledge_selector: evidence.knowledge_selector,
                knowledge_facts: evidence.knowledge_facts,
            },
            Utc::now(),
        )?;
        lease.save_new(&operation)?;
        Ok(SourceUpdatePreview::Planned {
            operation,
            summary: SourceUpdateSummary {
                change_count: evidence.chapter.change_set.changes.len() as u32,
                batches: packing.batches,
                essential_input_tokens: evidence.counts.essential_input_tokens,
                per_change_context_tokens: evidence.counts.per_change_context_tokens,
            },
        })
    }

    pub async fn run(
        &self,
        edition: &Path,
        id: OperationId,
        provider: &dyn TranslationProvider,
    ) -> Result<SourceUpdateOutcome> {
        let store = OperationStore::new(edition);
        let (mut operation, guard) = match operation_runs::prepare(
            &self.runs,
            &self.locks,
            &store,
            id,
            OperationKind::SourceUpdate,
            "source update",
        )? {
            RunPreparation::Completed { guard, operation } => {
                let proposal = self.publish_proposal(edition, &operation)?;
                drop(guard);
                return Ok(SourceUpdateOutcome::AlreadyFinished {
                    operation,
                    proposal,
                });
            }
            RunPreparation::Superseded { .. } => {
                anyhow::bail!("This source-update attempt has been superseded");
            }
            RunPreparation::NeedsAcknowledgement {
                operation,
                batches,
                guard,
            } => {
                drop(guard);
                return Ok(SourceUpdateOutcome::NeedsAcknowledgement { operation, batches });
            }
            RunPreparation::Ready { guard, operation } => (operation, guard),
        };

        let current = match self.current_work(edition, &operation)? {
            CurrentWork::Ready { work, change_set } => (work, change_set),
            CurrentWork::NoChanges => {
                return Ok(SourceUpdateOutcome::InputsChanged(operation));
            }
            CurrentWork::Refused(refusal) => {
                return Ok(SourceUpdateOutcome::Refused(refusal));
            }
        };
        let (work, change_set) = current;
        match operation.resume_verdict(&OperationWork::SourceUpdate(work.clone())) {
            ResumeVerdict::Matches => {}
            ResumeVerdict::EvidenceChanged => {
                return Ok(SourceUpdateOutcome::InputsChanged(operation));
            }
            ResumeVerdict::PartitionChanged => {
                return Ok(SourceUpdateOutcome::PartitionChanged(operation));
            }
            ResumeVerdict::KnowledgeSelectionChanged => {
                return Ok(SourceUpdateOutcome::KnowledgeSelectionChanged(operation));
            }
        }

        let planned = operation.source_update()?.inputs.clone();
        let instructions = match &planned.instructions {
            Some(id) => EditorialStore::read_snapshot(edition, id)?,
            None => String::new(),
        };
        let knowledge = match &planned.knowledge {
            Some(id) => EditorialStore::read_snapshot(edition, id)?,
            None => String::new(),
        };
        let accepted = match &planned.previous_accepted {
            Some(id) => Some(EditorialStore::read_snapshot(edition, id)?),
            None => None,
        };
        let working = EditorialStore::read_snapshot(edition, &planned.working)?;

        if let Some(reset) = operation_runs::reset_retryable(&store, &operation)? {
            operation = reset;
        }

        for index in operation.resumable_batches() {
            if guard.signal().is_cancelled() {
                operation = operation_runs::cancel_owned(edition, operation)?;
                return Ok(SourceUpdateOutcome::Cancelled(operation));
            }
            let batch = operation.batch(index)?;
            let (start, end) = batch.scope.as_change_clusters().context(
                "A source-update runner cannot dispatch a batch without change clusters",
            )?;
            let batch_changes = change_set
                .changes
                .get(start as usize..end as usize)
                .context("Planned change cluster is outside the source change set")?;
            let messages = self.prompts.messages(&SourceUpdatePrompt {
                source_language: planned.source_language.as_str(),
                target_language: planned.target_language.as_str(),
                review_language: planned.review_language.as_str(),
                instructions: &instructions,
                knowledge: &knowledge,
                accepted: accepted.as_deref(),
                working: &working,
                changes: batch_changes,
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
                    match resolve_model_response(operation.id, &response.text, &change_set) {
                        Ok(edits)
                            if edits.iter().all(|edit| {
                                batch_changes.iter().any(|change| change.id == edit.change)
                            }) =>
                        {
                            operation = store.lease()?.record_output(
                                &operation,
                                index,
                                &response.text,
                                response.usage,
                                Utc::now(),
                            )?;
                        }
                        Ok(_) => {
                            operation = store.lease()?.record_rejection(
                                &operation,
                                index,
                                &response.text,
                                "The response addressed a change outside its batch",
                                Utc::now(),
                            )?;
                            break;
                        }
                        Err(violation) => {
                            operation = store.lease()?.record_rejection(
                                &operation,
                                index,
                                &response.text,
                                format!("{violation:?}"),
                                Utc::now(),
                            )?;
                            break;
                        }
                    }
                }
                Err(error) if error.kind == ProviderErrorKind::Cancelled => {
                    operation = operation_runs::cancel_owned(edition, operation)?;
                    return Ok(SourceUpdateOutcome::Cancelled(operation));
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
            let proposal = self.publish_proposal(edition, &operation)?;
            Ok(SourceUpdateOutcome::Completed {
                operation,
                proposal,
            })
        } else {
            Ok(SourceUpdateOutcome::Incomplete(operation))
        }
    }

    pub fn read(&self, edition: &Path, id: OperationId) -> Result<ChapterOperation> {
        OperationStore::new(edition).read(id)
    }

    pub fn inspect(&self, edition: &Path, id: OperationId) -> Result<ChapterOperation> {
        let operation = self.read(edition, id)?;
        ensure!(
            operation.kind() == OperationKind::SourceUpdate,
            "This operation is not a source update"
        );
        let Ok(_owned) = self.locks.acquire(operation.edition_id, operation.chapter) else {
            return Ok(operation);
        };
        let store = OperationStore::new(edition);
        if !store.has_pending(id)? {
            return Ok(operation);
        }
        match store.lease_wait()?.recover(&operation, Utc::now())? {
            Some(recovered) => Ok(recovered),
            None => Ok(operation),
        }
    }

    pub fn operations(&self, edition: &Path) -> Result<Vec<ChapterOperation>> {
        let mut operations: Vec<ChapterOperation> = OperationStore::new(edition)
            .list()?
            .into_iter()
            .filter(|operation| operation.kind() == OperationKind::SourceUpdate)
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

    pub fn acknowledge(
        &self,
        edition: &Path,
        id: OperationId,
        batches: &[u32],
    ) -> Result<ChapterOperation> {
        let store = OperationStore::new(edition);
        let mut operation = store.lease()?.load(id)?;
        ensure!(
            operation.kind() == OperationKind::SourceUpdate,
            "This operation is not a source update"
        );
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

    pub fn cancel(&self, edition: &Path, id: OperationId) -> Result<ChapterOperation> {
        let store = OperationStore::new(edition);
        let current = store.lease()?.load(id)?;
        ensure!(
            current.kind() == OperationKind::SourceUpdate,
            "This operation is not a source update"
        );
        self.runs.cancel(&self.locks, edition, current)
    }

    pub fn running_operations(&self) -> Vec<OperationId> {
        self.runs.ids()
    }

    fn chapter_sources(
        &self,
        edition: &Path,
        chapter: ChapterId,
    ) -> Result<Option<ChapterSources>> {
        let manifest =
            TranslationStore::load_edition(edition)?.context("Edition manifest is missing")?;
        let workspace = self.editorial.open(edition)?;
        let Some(found) = workspace
            .state
            .chapters
            .iter()
            .find(|candidate| candidate.id == chapter)
        else {
            return Ok(None);
        };
        let structure = workspace.state.source_structure.as_ref();
        let observed = structure.and_then(|structure| {
            structure
                .chapters
                .iter()
                .chain(&structure.retained)
                .find(|descriptor| descriptor.id == chapter)
        });
        let observed_source = observed
            .map(|descriptor| descriptor.source.clone())
            .unwrap_or_else(|| found.source.clone());
        let observed_manuscript = structure
            .map(|structure| structure.source.clone())
            .unwrap_or_else(|| workspace.state.source.clone());
        let covered_source = found.covered_source().clone();
        let covered_text = EditorialStore::read_snapshot(edition, &covered_source)?;
        let observed_text = EditorialStore::read_snapshot(edition, &observed_source)?;
        let change_set = self.changes.diff(&covered_text, &observed_text)?;
        if change_set.is_empty() {
            return Ok(None);
        }
        let working_text = EditorialStore::read_snapshot(edition, &found.working)?;
        let previous_accepted = found
            .acceptances
            .last()
            .map(|acceptance| acceptance.translation.clone());
        let accepted_text = previous_accepted
            .as_ref()
            .map(|id| EditorialStore::read_snapshot(edition, id))
            .transpose()?;
        Ok(Some(ChapterSources {
            manifest,
            covered_source,
            observed_source,
            observed_manuscript,
            change_set,
            working: found.working.clone(),
            working_text,
            previous_accepted,
            accepted_text,
        }))
    }

    fn load_evidence(
        &self,
        edition: &Path,
        source: &Path,
        chapter: ChapterId,
        budget: ContextBudget,
        review_language: &str,
    ) -> Result<EvidenceLoad> {
        let chapter = match self.chapter_sources(edition, chapter)? {
            Some(chapter) => chapter,
            None => return Ok(EvidenceLoad::NoChanges),
        };
        let source_book = TranslationStore::load_source(source).with_context(|| {
            format!(
                "The source book for this edition is unavailable: {}",
                source.display()
            )
        })?;
        let source_book = source_book.context("The source book is not registered")?;
        ensure!(
            source_book.source_id == chapter.manifest.source_id,
            "The source book does not belong to this edition's lineage"
        );
        let sources = translation_evidence::read(edition, source)?;
        let allowance = sources.allowance(budget);
        let passages: Vec<&str> = chapter
            .change_set
            .changes
            .iter()
            .flat_map(|change| [change.old.text.as_str(), change.new.text.as_str()])
            .filter(|text| !text.is_empty())
            .collect();
        let selected = match knowledge_selection::select(&sources.active, &passages, allowance) {
            Ok(selected) => selected,
            Err(refusal) => {
                return Ok(EvidenceLoad::KnowledgeRefused {
                    guidance_tokens: refusal.guidance_tokens,
                    allowance_tokens: refusal.allowance_tokens,
                });
            }
        };
        let knowledge_selector = if selected.text.trim().is_empty() {
            None
        } else {
            Some(knowledge_selection::selector_identity(
                self.contexts.estimator(),
            ))
        };
        let knowledge_facts = if selected.text.trim().is_empty() {
            None
        } else {
            sources.plan_knowledge(allowance)
        };
        let counts = budget_counts(&SourceUpdatePrompt {
            source_language: chapter.manifest.source_language.as_str(),
            target_language: chapter.manifest.target_language.as_str(),
            review_language,
            instructions: &sources.instructions,
            knowledge: &selected.text,
            accepted: chapter.accepted_text.as_deref(),
            working: &chapter.working_text,
            changes: &chapter.change_set.changes,
        });
        Ok(EvidenceLoad::Ready(ChapterEvidence {
            chapter,
            instructions: sources.instructions,
            knowledge: selected.text,
            knowledge_selector,
            knowledge_facts,
            counts,
        }))
    }

    fn current_work(&self, edition: &Path, operation: &ChapterOperation) -> Result<CurrentWork> {
        let planned = operation.source_update()?.clone();
        let chapter = match self.chapter_sources(edition, operation.chapter)? {
            Some(chapter) => chapter,
            None => return Ok(CurrentWork::NoChanges),
        };
        let instructions = match &planned.inputs.instructions {
            Some(id) => EditorialStore::read_snapshot(edition, id)?,
            None => String::new(),
        };
        let knowledge = match &planned.inputs.knowledge {
            Some(id) => EditorialStore::read_snapshot(edition, id)?,
            None => String::new(),
        };
        let counts = budget_counts(&SourceUpdatePrompt {
            source_language: chapter.manifest.source_language.as_str(),
            target_language: chapter.manifest.target_language.as_str(),
            review_language: &planned.inputs.review_language,
            instructions: &instructions,
            knowledge: &knowledge,
            accepted: chapter.accepted_text.as_deref(),
            working: &chapter.working_text,
            changes: &chapter.change_set.changes,
        });
        let inputs = SourceUpdateInputs::new(
            chapter.observed_manuscript.clone(),
            chapter.covered_source.clone(),
            chapter.observed_source.clone(),
            chapter.previous_accepted.clone(),
            chapter.working.clone(),
            planned.inputs.instructions.clone(),
            planned.inputs.knowledge.clone(),
            chapter.manifest.source_language.as_str(),
            chapter.manifest.target_language.as_str(),
            planned.inputs.review_language.clone(),
            &chapter.change_set,
        )?;
        let planner_request = SourceUpdatePlanningRequest {
            changes: &chapter.change_set,
            budget: context_budget(&operation.budget),
            essential_input_tokens: counts.essential_input_tokens,
            per_change_context_tokens: counts.per_change_context_tokens,
            estimator: &operation.estimator,
        };
        let partition = match self.planner.plan(&planner_request)? {
            SourceUpdatePlanOutcome::Planned(packing) => packing.partition,
            SourceUpdatePlanOutcome::NoChanges => return Ok(CurrentWork::NoChanges),
            SourceUpdatePlanOutcome::Refused(refusal) => {
                return Ok(CurrentWork::Refused(refusal));
            }
        };
        let knowledge_selector = planned
            .inputs
            .knowledge
            .is_some()
            .then(|| knowledge_selection::selector_identity(self.contexts.estimator()));
        Ok(CurrentWork::Ready {
            work: SourceUpdateWork {
                inputs,
                partition,
                knowledge_selector,
                knowledge_facts: planned.knowledge_facts,
            },
            change_set: chapter.change_set,
        })
    }

    fn publish_proposal(
        &self,
        edition: &Path,
        operation: &ChapterOperation,
    ) -> Result<SourceUpdateProposal> {
        let store = SourceUpdateProposalStore::new(edition);
        if let Some(existing) = store.read(operation.id)? {
            return Ok(existing);
        }
        ensure!(
            operation.status == OperationStatus::Completed,
            "A source-update proposal can only be published from a completed operation"
        );
        let work = operation.source_update()?.clone();
        let change_set = self.current_change_set(edition, operation)?;
        ensure!(
            work.inputs.change_evidence_matches(&change_set),
            "The source changes moved after this operation completed; the proposal cannot be published"
        );
        let mut edits = Vec::new();
        for batch in &operation.batches {
            let BatchOutcome::Completed { output, .. } = &batch.outcome else {
                anyhow::bail!("A completed source update has a batch without output");
            };
            let (start, end) = batch
                .scope
                .as_change_clusters()
                .context("A source-update proposal batch has no change cluster")?;
            let allowed = change_set
                .changes
                .get(start as usize..end as usize)
                .context("A source-update proposal batch is outside the change set")?;
            let text = EditorialStore::read_snapshot(edition, output)?;
            let resolved =
                resolve_model_response(operation.id, &text, &change_set).map_err(|violation| {
                    anyhow::anyhow!("Stored proposal batch is invalid: {violation:?}")
                })?;
            ensure!(
                resolved
                    .iter()
                    .all(|edit| allowed.iter().any(|change| change.id == edit.change)),
                "A stored source-update edit addresses a change outside its batch"
            );
            edits.extend(resolved);
        }
        let proposal = SourceUpdateProposal::new(
            SourceUpdateProvenance {
                operation: operation.id,
                edition_id: operation.edition_id,
                chapter: operation.chapter,
                model: operation.model.clone(),
                budget: operation.budget,
                prompt: String::new(),
                created_at: operation.created_at,
                inputs: work.inputs,
            },
            change_set,
            edits,
        )?;
        if let Err(error) = store.publish(&proposal) {
            if let Some(existing) = store.read(operation.id)? {
                return Ok(existing);
            }
            return Err(error);
        }
        Ok(proposal)
    }

    fn current_change_set(
        &self,
        edition: &Path,
        operation: &ChapterOperation,
    ) -> Result<SourceChangeSet> {
        self.chapter_sources(edition, operation.chapter)?
            .map(|chapter| chapter.change_set)
            .context("The chapter has no current source changes")
    }
}

fn operation_budget(budget: ContextBudget, effort: ReasoningEffort) -> OperationBudget {
    OperationBudget {
        context_window: budget.context_window,
        reserved_output: budget.reserved_output,
        safety_headroom: budget.safety_headroom,
        protocol_overhead: budget.protocol_overhead,
        reasoning_effort: effort,
    }
}

fn context_budget(budget: &OperationBudget) -> ContextBudget {
    ContextBudget {
        context_window: budget.context_window,
        reserved_output: budget.reserved_output,
        safety_headroom: budget.safety_headroom,
        protocol_overhead: budget.protocol_overhead,
    }
}
