//! Presentation-facing knowledge-revision review.
//!
//! Planning, decisions, approval and reconciliation stay in the core manager. This module
//! resolves the edition/source paths, projects the durable record into owned review values,
//! parses the small decision vocabulary and detaches the run through the shared progress driver.

use crate::{
    edition_lineage::{edition_folder, source_folder},
    translation_generation::{kind_label, status_label},
    translation_knowledge::{KnowledgeEntryView, entry_view, kind_fields},
};
use anyhow::{Context, Result, ensure};
use iriebook::{
    managers::translation_knowledge_revision::{
        KnowledgeRevisionApproval, KnowledgeRevisionOutcome, KnowledgeRevisionPreview,
        KnowledgeRevisionRefusalReason, KnowledgeRevisionRequest, KnowledgeRevisionSummary,
        TranslationKnowledgeRevisionManager,
    },
    resource_access::{
        editorial_store::EditorialStore,
        translation_connections::TranslationConnections,
        translation_providers::{ProviderConfig, build},
        translation_store::TranslationStore,
    },
    utilities::{
        chapter_operations::{
            BatchOutcome, ChapterOperation, ModelProvenance, OperationId, OperationKind,
        },
        knowledge_revision::{
            KnowledgeChange, KnowledgeChangeAction, KnowledgeChangeId, KnowledgeDecision,
            KnowledgeRevisionRecord, KnowledgeRevisionStatus,
        },
        translation_chapters::ChapterId,
    },
};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{path::Path, sync::Arc};
use tauri_specta::Event;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Type)]
pub struct KnowledgeRevisionOperationView {
    pub id: String,
    pub chapter: String,
    pub acceptance: String,
    /// `planned | running | cancel_requested | incomplete | completed | superseded`
    pub status: String,
    pub provider: String,
    pub model: String,
    pub created_at: String,
    pub updated_at: String,
    pub total_batches: u32,
    pub completed_batches: u32,
    pub failed_batches: Vec<u32>,
    pub rejected_batches: Vec<u32>,
    pub unknown_batches: Vec<u32>,
    pub acknowledged_batches: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct KnowledgeChangeView {
    pub id: String,
    /// `add | revise | merge | remove`
    pub action: String,
    /// `authorial_voice | world_fact | edition_guidance | terminology`; absent for a removal,
    /// which has no new kind of its own.
    pub category: Option<String>,
    pub text: Option<String>,
    pub source_term: Option<String>,
    pub preferred: Option<String>,
    pub rationale: String,
    /// Entries this change revises, keeps or removes, as they stood in the frozen baseline.
    pub targets: Vec<KnowledgeEntryView>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct KnowledgeDecisionView {
    pub change: String,
    pub accepted: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct KnowledgeRevisionRecordView {
    pub revision: String,
    pub operation: String,
    /// `draft | proposed | applying | applied | no_change`
    pub status: String,
    pub acceptance: String,
    pub baseline_knowledge_revision: Option<String>,
    pub changes: Vec<KnowledgeChangeView>,
    pub decisions: Vec<KnowledgeDecisionView>,
    pub applied_knowledge_revision: Option<String>,
    pub reconciled: bool,
    pub can_review: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct KnowledgeRevisionView {
    pub chapter: String,
    /// Every revision operation for this chapter, newest first.
    pub operations: Vec<KnowledgeRevisionOperationView>,
    /// The newest operation and its durable review record.
    pub latest: Option<KnowledgeRevisionRecordView>,
    /// An explicit pre-edit draft was saved for the chapter's current source, so review can
    /// compare target-language wording rather than only source against acceptance.
    pub before_available: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct KnowledgeRevisionStartRequest {
    pub chapter: String,
    pub acceptance: String,
    pub library_path: String,
    pub connection: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct KnowledgeRevisionStartView {
    /// `planned | refused | existing | finished`
    pub state: String,
    pub operation: Option<KnowledgeRevisionOperationView>,
    pub message: Option<String>,
    pub reason: Option<String>,
    pub summary: Option<KnowledgeRevisionSummaryView>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct KnowledgeRevisionSummaryView {
    pub estimator: String,
    pub context_window: u32,
    pub available_input: u32,
    pub estimated_input: u32,
    pub knowledge_entries: u32,
    pub active_entries: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct KnowledgeRevisionOutcomeView {
    pub state: String,
    pub operation: KnowledgeRevisionOperationView,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct KnowledgeRevisionApprovalView {
    /// `applied | no_change | already_finished | already_learned | needs_reconciliation | conflict`
    pub state: String,
    pub record: Option<KnowledgeRevisionRecordView>,
    pub knowledge_revision: Option<String>,
    pub changed: Vec<String>,
    pub conflict_change: Option<String>,
    pub conflict_target: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct KnowledgeDecisionInput {
    pub change: String,
    pub accepted: bool,
}

#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct KnowledgeRevisionProgressEvent(pub KnowledgeRevisionOperationView);

#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct KnowledgeRevisionFinishedEvent(pub KnowledgeRevisionOutcomeView);

#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct KnowledgeRevisionFailedEvent(pub String);

pub type ProgressSink = Arc<dyn Fn(KnowledgeRevisionOperationView) + Send + Sync>;
pub type FinishSink = Box<dyn FnOnce(Result<KnowledgeRevisionOutcomeView, String>) + Send>;

pub struct TranslationKnowledgeRevisionService {
    manager: Arc<TranslationKnowledgeRevisionManager>,
    connections: Arc<TranslationConnections>,
}

impl TranslationKnowledgeRevisionService {
    pub fn new(
        manager: Arc<TranslationKnowledgeRevisionManager>,
        connections: Arc<TranslationConnections>,
    ) -> Self {
        Self {
            manager,
            connections,
        }
    }

    pub fn view(&self, book_path: &str, chapter: &str) -> Result<KnowledgeRevisionView> {
        let edition = edition_folder(book_path)?;
        let chapter = ChapterId::try_from(chapter)?;
        let operations: Vec<ChapterOperation> = self
            .manager
            .operations(&edition)?
            .into_iter()
            .filter(|operation| operation.chapter == chapter)
            .collect();
        let latest = operations
            .first()
            .map(|operation| {
                self.manager
                    .record(&edition, operation.id)
                    .and_then(|record| record_view(&record))
            })
            .transpose()?;
        let current_source = EditorialStore::read_state(&edition)?
            .chapters
            .iter()
            .find(|candidate| candidate.id == chapter)
            .map(|candidate| candidate.source.clone());
        let before_available = match current_source {
            Some(source) => EditorialStore::knowledge_before(&edition, chapter, &source)?.is_some(),
            None => false,
        };
        Ok(KnowledgeRevisionView {
            chapter: chapter.to_string(),
            operations: operations.iter().map(operation_view).collect(),
            latest,
            before_available,
        })
    }

    /// Plan and detach one review. The provider role defaults to the knowledge role, then the
    /// translator role, as the product plan allows for knowledge revision.
    pub fn start(
        self: &Arc<Self>,
        book_path: &str,
        request: KnowledgeRevisionStartRequest,
        progress: ProgressSink,
        finish: FinishSink,
    ) -> Result<KnowledgeRevisionStartView> {
        let edition = edition_folder(book_path)?;
        let config = self.compose(request.connection.as_deref())?;
        let effort = config.reasoning_effort.unwrap_or_default();
        let source = source_folder(&request.library_path, &edition)?;
        let manifest =
            TranslationStore::load_edition(&edition)?.context("Edition manifest is missing")?;
        let chapter = ChapterId::try_from(request.chapter.as_str())?;
        let acceptance = Uuid::parse_str(&request.acceptance)
            .with_context(|| format!("Invalid acceptance id {:?}", request.acceptance))?;
        let provider = build(config.clone()).map_err(|error| anyhow::anyhow!(error.to_string()))?;
        let review = KnowledgeRevisionRequest {
            chapter,
            acceptance,
            model: ModelProvenance::new(kind_label(config.kind), config.model.clone())?,
            // A review reads source, accepted text and the before draft, but returns changes
            // with short quotes rather than a full translation. Budgeting it like translation
            // output reserves an answer it never writes and refuses whole chapters for lack of
            // input room.
            budget:
                iriebook::engines::translation::context_budget::ContextBudget::for_assessment_window(
                    config.context_window,
                    effort,
                ),
            effort,
            review_language: manifest.target_language.as_str().to_owned(),
            source,
            proposal: None,
        };

        match self.manager.preview(&edition, review)? {
            KnowledgeRevisionPreview::Planned {
                operation, summary, ..
            } => {
                let view = operation_view(&operation);
                let id = operation.id;
                let service = Arc::clone(self);
                crate::run_progress::spawn_detached(
                    "Knowledge revision must be started from an async host context",
                    async move {
                        service
                            .drive(&edition, id, &*provider, Some(progress.as_ref()))
                            .await
                    },
                    finish,
                )?;
                Ok(KnowledgeRevisionStartView {
                    state: "planned".into(),
                    operation: Some(view),
                    message: None,
                    reason: None,
                    summary: Some(summary_view(summary)),
                })
            }
            KnowledgeRevisionPreview::Refused(refusal) => Ok(KnowledgeRevisionStartView {
                state: "refused".into(),
                operation: None,
                message: Some(refusal.message),
                reason: Some(refusal_reason(refusal.reason)),
                summary: None,
            }),
            KnowledgeRevisionPreview::Existing { operation, .. } => {
                if operation.status
                    == iriebook::utilities::chapter_operations::OperationStatus::Completed
                {
                    return Ok(KnowledgeRevisionStartView {
                        state: "existing".into(),
                        operation: Some(operation_view(&operation)),
                        message: None,
                        reason: None,
                        summary: None,
                    });
                }
                // An unfinished review is resumed through the same explicit start action; the
                // user should not have to know whether the app restarted between attempts.
                let view = operation_view(&operation);
                let id = operation.id;
                let service = Arc::clone(self);
                crate::run_progress::spawn_detached(
                    "Knowledge revision must be started from an async host context",
                    async move {
                        service
                            .drive(&edition, id, &*provider, Some(progress.as_ref()))
                            .await
                    },
                    finish,
                )?;
                Ok(KnowledgeRevisionStartView {
                    state: "planned".into(),
                    operation: Some(view),
                    message: None,
                    reason: None,
                    summary: None,
                })
            }
            KnowledgeRevisionPreview::Finished(record) => {
                let operation = self.manager.read(&edition, record.operation)?;
                Ok(KnowledgeRevisionStartView {
                    state: "finished".into(),
                    operation: Some(operation_view(&operation)),
                    message: None,
                    reason: None,
                    summary: None,
                })
            }
        }
    }

    /// Record the complete per-item review and immediately approve the accepted subset. This is
    /// the one UI workflow: no durable decision is written until the reviewer names every item.
    pub fn apply(
        &self,
        book_path: &str,
        library_path: &str,
        operation: &str,
        decisions: Vec<KnowledgeDecisionInput>,
    ) -> Result<KnowledgeRevisionApprovalView> {
        let edition = edition_folder(book_path)?;
        let source = source_folder(library_path, &edition)?;
        let id = OperationId::try_from(operation)?;
        // A crash between decision persistence and publication leaves the record Applying.
        // Approval must finish that intent from the stored decisions rather than trying to
        // decide an already-applying record.
        let status = self.manager.record(&edition, id)?.status;
        if status != KnowledgeRevisionStatus::Applying {
            let decisions = decisions
                .into_iter()
                .map(|decision| {
                    Ok(KnowledgeDecision {
                        change: KnowledgeChangeId::try_from(decision.change.as_str())?,
                        accepted: decision.accepted,
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            self.manager.decide(&edition, id, &decisions)?;
        }
        approval_view(self.manager.approve(&edition, &source, id)?)
    }

    pub fn reconcile(
        &self,
        book_path: &str,
        library_path: &str,
        operation: &str,
    ) -> Result<KnowledgeRevisionApprovalView> {
        let edition = edition_folder(book_path)?;
        let source = source_folder(library_path, &edition)?;
        let id = OperationId::try_from(operation)?;
        approval_view(self.manager.reconcile(&edition, &source, id)?)
    }

    pub fn cancel(
        &self,
        book_path: &str,
        operation: &str,
    ) -> Result<KnowledgeRevisionOperationView> {
        let edition = edition_folder(book_path)?;
        let id = OperationId::try_from(operation)?;
        let operation = self.manager.cancel(&edition, id)?;
        ensure!(
            operation.kind() == OperationKind::ReviseKnowledge,
            "This operation is not a knowledge revision"
        );
        Ok(operation_view(&operation))
    }

    pub fn acknowledge(
        &self,
        book_path: &str,
        operation: &str,
        batches: &[u32],
    ) -> Result<KnowledgeRevisionOperationView> {
        let edition = edition_folder(book_path)?;
        let id = OperationId::try_from(operation)?;
        let operation = self.manager.acknowledge(&edition, id, batches)?;
        ensure!(
            operation.kind() == OperationKind::ReviseKnowledge,
            "This operation is not a knowledge revision"
        );
        Ok(operation_view(&operation))
    }

    async fn drive(
        &self,
        edition: &Path,
        id: OperationId,
        provider: &dyn iriebook::resource_access::translation_provider::TranslationProvider,
        progress: Option<&(dyn Fn(KnowledgeRevisionOperationView) + Send + Sync)>,
    ) -> Result<KnowledgeRevisionOutcomeView> {
        let future = self.manager.run(edition, id, provider);
        let outcome = crate::run_progress::drive(
            &id.to_string(),
            future,
            || {
                self.manager
                    .read(edition, id)
                    .map(|operation| operation_view(&operation))
            },
            progress,
        )
        .await?;
        outcome_view(outcome)
    }

    fn compose(&self, connection: Option<&str>) -> Result<ProviderConfig> {
        self.connections.compose_for(
            connection,
            |settings| settings.roles.knowledge.or(settings.roles.translator),
            "Choose a knowledge-revision or translator connection before reviewing knowledge",
        )
    }
}

fn operation_view(operation: &ChapterOperation) -> KnowledgeRevisionOperationView {
    let work = operation
        .knowledge_revision()
        .expect("a knowledge revision view receives only revision operations");
    KnowledgeRevisionOperationView {
        id: operation.id.to_string(),
        chapter: operation.chapter.to_string(),
        acceptance: work.inputs.acceptance.to_string(),
        status: status_label(operation.status).into(),
        provider: operation.model.provider.clone(),
        model: operation.model.model.clone(),
        created_at: operation.created_at.to_rfc3339(),
        updated_at: operation.updated_at.to_rfc3339(),
        total_batches: operation.batches.len() as u32,
        completed_batches: operation.completed_outputs().len() as u32,
        failed_batches: batch_indices(operation, |outcome| {
            matches!(outcome, BatchOutcome::Failed { .. })
        }),
        rejected_batches: batch_indices(operation, |outcome| {
            matches!(
                outcome,
                BatchOutcome::Failed {
                    output: Some(_),
                    ..
                }
            )
        }),
        unknown_batches: operation.unacknowledged_unknown(),
        acknowledged_batches: operation.acknowledged_unknown.clone(),
    }
}

fn batch_indices(
    operation: &ChapterOperation,
    predicate: impl Fn(&BatchOutcome) -> bool,
) -> Vec<u32> {
    operation
        .batches
        .iter()
        .filter(|batch| predicate(&batch.outcome))
        .map(|batch| batch.index)
        .collect()
}

fn record_view(record: &KnowledgeRevisionRecord) -> Result<KnowledgeRevisionRecordView> {
    Ok(KnowledgeRevisionRecordView {
        revision: record.revision.to_string(),
        operation: record.operation.to_string(),
        status: revision_status(record.status),
        acceptance: record.acceptance.to_string(),
        baseline_knowledge_revision: record.baseline.knowledge_revision.map(|id| id.to_string()),
        changes: record
            .changes
            .iter()
            .map(|change| change_view(change, record))
            .collect(),
        decisions: record
            .decisions
            .iter()
            .map(|decision| KnowledgeDecisionView {
                change: decision.change.to_string(),
                accepted: decision.accepted,
            })
            .collect(),
        applied_knowledge_revision: record
            .applied
            .as_ref()
            .map(|applied| applied.knowledge_revision.to_string()),
        reconciled: record.reconciled.is_some(),
        can_review: record.status == KnowledgeRevisionStatus::Proposed,
    })
}

fn change_view(change: &KnowledgeChange, record: &KnowledgeRevisionRecord) -> KnowledgeChangeView {
    let (action, kind, target_ids) = match &change.action {
        KnowledgeChangeAction::Add { kind, .. } => ("add", Some(kind), Vec::new()),
        KnowledgeChangeAction::Revise { target, kind, .. } => ("revise", Some(kind), vec![*target]),
        KnowledgeChangeAction::Merge {
            keep, remove, kind, ..
        } => {
            let mut targets = Vec::with_capacity(remove.len() + 1);
            targets.push(*keep);
            targets.extend(remove.iter().copied());
            ("merge", Some(kind), targets)
        }
        KnowledgeChangeAction::Remove { target, .. } => ("remove", None, vec![*target]),
    };
    let (category, text, source_term, preferred) = match kind {
        Some(kind) => {
            let (category, text, source_term, preferred) = kind_fields(kind);
            (Some(category), text, source_term, preferred)
        }
        None => (None, None, None, None),
    };
    KnowledgeChangeView {
        id: change.id.to_string(),
        action: action.into(),
        category,
        text,
        source_term,
        preferred,
        rationale: change_rationale(&change.action).to_owned(),
        targets: target_ids
            .iter()
            .filter_map(|id| record.baseline_knowledge.entry(*id))
            .map(entry_view)
            .collect(),
    }
}

fn change_rationale(action: &KnowledgeChangeAction) -> &str {
    match action {
        KnowledgeChangeAction::Add { rationale, .. }
        | KnowledgeChangeAction::Revise { rationale, .. }
        | KnowledgeChangeAction::Merge { rationale, .. }
        | KnowledgeChangeAction::Remove { rationale, .. } => rationale,
    }
}

fn summary_view(summary: KnowledgeRevisionSummary) -> KnowledgeRevisionSummaryView {
    KnowledgeRevisionSummaryView {
        estimator: summary.estimator,
        context_window: summary.context_window,
        available_input: summary.available_input,
        estimated_input: summary.estimated_input,
        knowledge_entries: summary.knowledge_entries,
        active_entries: summary.active_entries,
    }
}

fn outcome_view(outcome: KnowledgeRevisionOutcome) -> Result<KnowledgeRevisionOutcomeView> {
    let (state, operation) = match outcome {
        KnowledgeRevisionOutcome::Completed { operation, .. } => ("completed", operation),
        KnowledgeRevisionOutcome::AlreadyFinished { operation, .. } => {
            ("already_finished", operation)
        }
        KnowledgeRevisionOutcome::Incomplete(operation) => ("incomplete", operation),
        KnowledgeRevisionOutcome::Cancelled(operation) => ("cancelled", operation),
        KnowledgeRevisionOutcome::NeedsAcknowledgement { operation, .. } => {
            ("needs_acknowledgement", operation)
        }
        KnowledgeRevisionOutcome::InputsChanged(operation) => ("inputs_changed", operation),
        KnowledgeRevisionOutcome::SegmentationChanged(operation) => {
            ("segmentation_changed", operation)
        }
        KnowledgeRevisionOutcome::KnowledgeSelectionChanged(operation) => {
            ("knowledge_selection_changed", operation)
        }
    };
    Ok(KnowledgeRevisionOutcomeView {
        state: state.into(),
        operation: operation_view(&operation),
    })
}

fn approval_view(approval: KnowledgeRevisionApproval) -> Result<KnowledgeRevisionApprovalView> {
    Ok(match approval {
        KnowledgeRevisionApproval::Applied { record, knowledge } => {
            KnowledgeRevisionApprovalView {
                state: "applied".into(),
                record: Some(record_view(&record)?),
                knowledge_revision: Some(knowledge.revision.to_string()),
                changed: Vec::new(),
                conflict_change: None,
                conflict_target: None,
            }
        }
        KnowledgeRevisionApproval::NoChange { record } => KnowledgeRevisionApprovalView {
            state: "no_change".into(),
            record: Some(record_view(&record)?),
            knowledge_revision: None,
            changed: Vec::new(),
            conflict_change: None,
            conflict_target: None,
        },
        KnowledgeRevisionApproval::AlreadyFinished { record } => KnowledgeRevisionApprovalView {
            state: "already_finished".into(),
            record: Some(record_view(&record)?),
            knowledge_revision: None,
            changed: Vec::new(),
            conflict_change: None,
            conflict_target: None,
        },
        KnowledgeRevisionApproval::AlreadyLearned { record } => KnowledgeRevisionApprovalView {
            state: "already_learned".into(),
            record: Some(record_view(&record)?),
            knowledge_revision: None,
            changed: Vec::new(),
            conflict_change: None,
            conflict_target: None,
        },
        KnowledgeRevisionApproval::NeedsReconciliation { record, changed } => {
            KnowledgeRevisionApprovalView {
                state: "needs_reconciliation".into(),
                record: Some(record_view(&record)?),
                knowledge_revision: None,
                changed: changed
                    .into_iter()
                    .map(|fact| match fact {
                        iriebook::utilities::knowledge_revision::ChangedKnowledgeBaseline::Knowledge => {
                            "knowledge".into()
                        }
                        iriebook::utilities::knowledge_revision::ChangedKnowledgeBaseline::Instructions => {
                            "instructions".into()
                        }
                    })
                    .collect(),
                conflict_change: None,
                conflict_target: None,
            }
        }
        KnowledgeRevisionApproval::Conflict {
            record,
            change,
            target,
        } => KnowledgeRevisionApprovalView {
            state: "conflict".into(),
            record: Some(record_view(&record)?),
            knowledge_revision: None,
            changed: Vec::new(),
            conflict_change: Some(change.to_string()),
            conflict_target: Some(target.to_string()),
        },
    })
}

fn revision_status(status: KnowledgeRevisionStatus) -> String {
    match status {
        KnowledgeRevisionStatus::Draft => "draft",
        KnowledgeRevisionStatus::Proposed => "proposed",
        KnowledgeRevisionStatus::Applying => "applying",
        KnowledgeRevisionStatus::Applied => "applied",
        KnowledgeRevisionStatus::NoChange => "no_change",
    }
    .into()
}

fn refusal_reason(reason: KnowledgeRevisionRefusalReason) -> String {
    match reason {
        KnowledgeRevisionRefusalReason::WindowTooSmall => "window_too_small",
        KnowledgeRevisionRefusalReason::EssentialContextExceedsBudget => {
            "essential_context_exceeds_budget"
        }
    }
    .into()
}
