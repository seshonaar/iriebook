//! Presentation seam for source freshness, narrow source updates and publication
//! retirement.
//!
//! The core managers own planning, durable operations, proposals and retirement writes.
//! This module owns only the owned shapes a surface can keep: coverage projections,
//! operation records, and the explicit retire/restore transition. It never predicts an
//! operation state; every read goes back to the durable store.

use crate::{
    edition_lineage::{edition_folder, resolve_edition_source},
    editorial_commands::{self, EditorWorkspace},
    editorial_sessions::EditorialSessions,
};
use anyhow::{Context, Result, ensure};
use iriebook::{
    engines::translation::{
        context_budget::ContextBudget,
        contracts::{
            SourceChanges, SourceCoverages, SourceUpdateApplications, SourceUpdatePlanner,
            SourceUpdatePrompts,
        },
        source_update_planning::{SourceUpdateBatch, SourceUpdateRefusalReason},
    },
    managers::{
        generation_locks::ChapterGenerationLocks,
        source_coverage::SourceCoverageManager,
        translation_source_update::{
            SourceUpdateOutcome, SourceUpdatePreview, SourceUpdateRequest, SourceUpdateSummary,
            TranslationSourceUpdateManager,
        },
    },
    resource_access::{
        translation_connections::TranslationConnections,
        translation_providers::{ProviderConfig, build},
        translation_store::TranslationStore,
    },
    utilities::{
        chapter_operations::{
            BatchOutcome, ChapterOperation, ModelProvenance, OperationId, OperationStatus,
        },
        editorial_drafts::EditorialToken,
        source_coverage::{
            ChapterSourceCoverage, SourceChangeCoverage, SourceCoverageReport, SourceCoverageStatus,
        },
        source_evolution::SourceResolutionKind,
        translation::EditionId,
        translation_chapters::ChapterId,
    },
};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{path::Path, sync::Arc};
use tauri_specta::Event;

/// One source change as the coverage surface renders it. Full spans are returned because
/// the same projection is the review evidence for a later proposal; the surface decides
/// how much to display.
#[derive(Debug, Clone, Serialize, Type)]
pub struct SourceCoverageChangeView {
    pub id: String,
    /// `insert | replace | delete`
    pub kind: String,
    pub old_start: u32,
    pub old_end: u32,
    pub old_text: String,
    pub new_start: u32,
    pub new_end: u32,
    pub new_text: String,
    pub resolved: bool,
    /// `applied | manual | no_change_needed` when a resolution exists.
    pub resolution: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SourceCoverageChapterView {
    pub chapter: String,
    /// `unknown | current | stale`
    pub status: String,
    pub retained: bool,
    pub retired: bool,
    pub published: bool,
    pub affected: bool,
    pub can_retire: bool,
    pub can_restore: bool,
    pub covered_source: String,
    pub observed_source: Option<String>,
    pub change_count: u32,
    pub unresolved_count: u32,
    pub changes: Vec<SourceCoverageChangeView>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SourceCoverageView {
    pub chapters: Vec<SourceCoverageChapterView>,
    pub current_count: u32,
    pub stale_count: u32,
    pub unknown_count: u32,
    pub affected_count: u32,
    pub retained_count: u32,
    pub retired_count: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SourceUpdateBatchView {
    pub index: u32,
    pub change_start: u32,
    pub change_end: u32,
    pub estimated_input_tokens: u32,
    pub reserved_output_tokens: u32,
    /// `planned | dispatched | completed | failed | rejected | outcome_unknown | cancelled`
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SourceUpdateKnowledgeView {
    pub allowance_tokens: u32,
    pub guidance_entries: u32,
    pub active_terminology: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SourceUpdateOperationView {
    pub id: String,
    pub chapter: String,
    pub attempt: u32,
    /// `planned | running | cancel_requested | incomplete | completed | superseded`
    pub status: String,
    pub provider: String,
    pub model: String,
    pub created_at: String,
    pub updated_at: String,
    pub total_batches: u32,
    pub completed_batches: u32,
    pub can_resume: bool,
    pub can_stop: bool,
    pub resumable_batches: Vec<u32>,
    pub failed_batches: Vec<u32>,
    pub rejected_batches: Vec<u32>,
    /// Dispatched but unresolved: may already have run and been billed.
    pub unknown_batches: Vec<u32>,
    pub acknowledged_batches: Vec<u32>,
    pub knowledge: Option<SourceUpdateKnowledgeView>,
    pub batches: Vec<SourceUpdateBatchView>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SourceUpdateSummaryView {
    pub change_count: u32,
    pub batches: Vec<SourceUpdateBatchView>,
    pub essential_input_tokens: u32,
    pub per_change_context_tokens: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SourceUpdatePreviewView {
    /// `planned | no_changes | refused`
    pub state: String,
    pub operation: Option<SourceUpdateOperationView>,
    pub summary: Option<SourceUpdateSummaryView>,
    pub message: Option<String>,
    /// Machine-readable reason for a planner refusal.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct SourceUpdateStartRequest {
    pub chapter: String,
    /// `None` uses the translator role. An explicit identity is never silently replaced.
    pub connection: Option<String>,
    pub library_path: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct SourceRetirementRequest {
    #[specta(type = String)]
    pub edition_id: EditionId,
    #[specta(type = String)]
    pub expected_revision: EditorialToken,
    pub chapter: String,
    pub retired: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SourceUpdateOutcomeView {
    /// `completed | already_finished | incomplete | cancelled | needs_acknowledgement |
    /// inputs_changed | partition_changed | knowledge_selection_changed | refused`
    pub state: String,
    pub operation: Option<SourceUpdateOperationView>,
    /// Batches whose outcome is unknown and which still need a human acknowledgement.
    pub acknowledgement_required: Vec<u32>,
    /// Machine-readable planner refusal. The surface localises this, not the core prose.
    pub reason: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct TranslationSourceUpdateProgressEvent(pub SourceUpdateOperationView);

#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct TranslationSourceUpdateFinishedEvent(pub SourceUpdateOutcomeView);

#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct TranslationSourceUpdateFailedEvent(pub String);

pub type ProgressSink = Arc<dyn Fn(SourceUpdateOperationView) + Send + Sync>;
pub type FinishSink = Box<dyn FnOnce(Result<SourceUpdateOutcomeView, String>) + Send>;

pub struct TranslationSourceUpdateService {
    manager: Arc<TranslationSourceUpdateManager>,
    coverage: Arc<SourceCoverageManager>,
    sessions: Arc<EditorialSessions>,
    connections: Arc<TranslationConnections>,
}

impl TranslationSourceUpdateService {
    pub fn new(
        manager: Arc<TranslationSourceUpdateManager>,
        coverage: Arc<SourceCoverageManager>,
        sessions: Arc<EditorialSessions>,
        connections: Arc<TranslationConnections>,
    ) -> Self {
        Self {
            manager,
            coverage,
            sessions,
            connections,
        }
    }

    /// Every chapter's freshness and explicit resolution ledger, read through the same
    /// editorial evidence a reviewer sees. This is a read-only projection.
    pub fn view(&self, book_path: &str) -> Result<SourceCoverageView> {
        let edition = edition_folder(book_path)?;
        self.coverage_view(&edition)
    }

    /// Plan one narrow update. A planned preview persists a durable operation; a refusal
    /// or a no-change result persists nothing.
    pub fn preview(
        &self,
        book_path: &str,
        request: SourceUpdateStartRequest,
    ) -> Result<SourceUpdatePreviewView> {
        let edition = edition_folder(book_path)?;
        let config = self.compose(request.connection.as_deref())?;
        let effort = config.reasoning_effort.unwrap_or_default();
        let (_, source_manuscript) =
            resolve_edition_source(Path::new(&request.library_path), &edition)?;
        let source = source_manuscript
            .parent()
            .context("Source manuscript has no book folder")?
            .to_path_buf();
        let manifest =
            TranslationStore::load_edition(&edition)?.context("Edition manifest is missing")?;
        let chapter = ChapterId::try_from(request.chapter.as_str())?;
        let update = SourceUpdateRequest {
            chapter,
            model: ModelProvenance::new(model_kind(&config), config.model.clone())?,
            budget: ContextBudget::for_window(config.context_window, effort),
            effort,
            // Current product default: proposal rationales are written in the target language.
            // M5.9 must reuse this choice rather than invent a second default.
            review_language: manifest.target_language.as_str().to_owned(),
            source,
        };
        preview_view(self.manager.preview(&edition, update)?)
    }

    /// Start or resume the missing batches of one durable operation. Progress and the
    /// verdict arrive through the supplied sinks; this returns as soon as the run is
    /// scheduled, so navigating away cannot silently abort a dispatched batch.
    pub fn start(
        self: &Arc<Self>,
        book_path: &str,
        operation: &str,
        connection: Option<&str>,
        progress: ProgressSink,
        finish: FinishSink,
    ) -> Result<()> {
        let edition = edition_folder(book_path)?;
        let id = OperationId::try_from(operation)?;
        let config = self.compose(connection)?;
        let provider = build(config).map_err(|error| anyhow::anyhow!(error.to_string()))?;
        let service = Arc::clone(self);
        crate::run_progress::spawn_detached(
            "Source update must be started from an async host context; the run has not begun",
            async move {
                service
                    .drive(&edition, id, &*provider, Some(progress.as_ref()))
                    .await
            },
            finish,
        )?;
        Ok(())
    }

    async fn drive(
        &self,
        edition: &Path,
        id: OperationId,
        provider: &dyn iriebook::resource_access::translation_provider::TranslationProvider,
        progress: Option<&(dyn Fn(SourceUpdateOperationView) + Send + Sync)>,
    ) -> Result<SourceUpdateOutcomeView> {
        let future = self.manager.run(edition, id, provider);
        let outcome = crate::run_progress::drive(
            &id.to_string(),
            future,
            || {
                self.manager
                    .read(edition, id)
                    .and_then(|operation| operation_view(&operation))
            },
            progress,
        )
        .await?;
        outcome_view(outcome)
    }

    pub fn cancel(&self, book_path: &str, operation: &str) -> Result<SourceUpdateOperationView> {
        let edition = edition_folder(book_path)?;
        let id = OperationId::try_from(operation)?;
        operation_view(&self.manager.cancel(&edition, id)?)
    }

    pub fn acknowledge(
        &self,
        book_path: &str,
        operation: &str,
        batches: &[u32],
    ) -> Result<SourceUpdateOperationView> {
        ensure!(
            !batches.is_empty(),
            "Acknowledge at least one batch, or leave the operation alone"
        );
        let edition = edition_folder(book_path)?;
        let id = OperationId::try_from(operation)?;
        operation_view(&self.manager.acknowledge(&edition, id, batches)?)
    }

    pub fn operations(&self, book_path: &str) -> Result<Vec<SourceUpdateOperationView>> {
        let edition = edition_folder(book_path)?;
        self.manager
            .operations(&edition)?
            .iter()
            .map(operation_view)
            .collect()
    }

    pub fn operation(&self, book_path: &str, operation: &str) -> Result<SourceUpdateOperationView> {
        let edition = edition_folder(book_path)?;
        let id = OperationId::try_from(operation)?;
        operation_view(&self.manager.inspect(&edition, id)?)
    }

    /// Keep or restore one chapter's publication decision through the open editor
    /// session. Pending wording and an unresolved Refresh review are refused so the
    /// transition never silently publishes a different checkpoint.
    pub fn set_retired(
        &self,
        book_path: &str,
        request: SourceRetirementRequest,
    ) -> Result<EditorWorkspace> {
        let edition = edition_folder(book_path)?;
        let manifest =
            TranslationStore::load_edition(&edition)?.context("Edition manifest is missing")?;
        ensure!(
            manifest.edition_id == request.edition_id,
            "The requested edition does not match this manuscript"
        );
        let revision = request.expected_revision;
        let chapter = ChapterId::try_from(request.chapter.as_str())?;
        let retired = request.retired;
        let manager = Arc::clone(&self.manager);
        let view = self.sessions.publication_transition(
            request.edition_id,
            revision,
            |edition, state| {
                let _owned = manager.locks().acquire(state.edition_id, chapter)?;
                manager.set_retired(edition, state, chapter, retired)
            },
        )?;
        editorial_commands::present_workspace(view)
    }

    fn coverage_view(&self, edition: &Path) -> Result<SourceCoverageView> {
        let report = self.coverage.project(edition)?;
        coverage_view(report)
    }

    fn compose(&self, connection: Option<&str>) -> Result<ProviderConfig> {
        self.connections.compose_for(
            connection,
            |settings| settings.roles.translator,
            "Choose a translator connection before updating the source",
        )
    }
}

pub fn production_manager(
    editorial: Arc<iriebook::managers::editorial_manager::EditorialManager>,
    locks: Arc<ChapterGenerationLocks>,
) -> Arc<TranslationSourceUpdateManager> {
    Arc::new(TranslationSourceUpdateManager::new(
        editorial,
        Arc::new(iriebook::engines::translation::context_budget::ContextBudgetEngine),
        Arc::new(SourceChanges),
        Arc::new(SourceUpdateApplications),
        Arc::new(SourceUpdatePlanner),
        Arc::new(SourceUpdatePrompts),
        locks,
    ))
}

pub fn production_coverage(
    editorial: Arc<iriebook::managers::editorial_manager::EditorialManager>,
) -> Arc<SourceCoverageManager> {
    Arc::new(SourceCoverageManager::new(
        editorial,
        Arc::new(SourceChanges),
        Arc::new(SourceCoverages),
    ))
}

fn coverage_view(report: SourceCoverageReport) -> Result<SourceCoverageView> {
    let current_count = report.current_count();
    let stale_count = report.stale_count();
    let unknown_count = report.unknown_count();
    let affected_count = report.affected().count();
    let retained_count = report.retained().count();
    let retired_count = report.retired().count();
    let chapters = report
        .chapters
        .iter()
        .map(chapter_view)
        .collect::<Result<_>>()?;
    Ok(SourceCoverageView {
        chapters,
        current_count: current_count as u32,
        stale_count: stale_count as u32,
        unknown_count: unknown_count as u32,
        affected_count: affected_count as u32,
        retained_count: retained_count as u32,
        retired_count: retired_count as u32,
    })
}

fn chapter_view(chapter: &ChapterSourceCoverage) -> Result<SourceCoverageChapterView> {
    let changes: Vec<SourceCoverageChangeView> = chapter
        .changes
        .iter()
        .map(change_view)
        .collect::<Result<_>>()?;
    Ok(SourceCoverageChapterView {
        chapter: chapter.chapter.to_string(),
        status: coverage_status(chapter.status).into(),
        retained: chapter.retained,
        retired: chapter.retired,
        published: chapter.is_published(),
        affected: chapter.is_affected(),
        can_retire: chapter.can_retire(),
        can_restore: chapter.can_restore(),
        covered_source: chapter.covered_source.as_str().to_owned(),
        observed_source: chapter
            .observed_source
            .as_ref()
            .map(|source| source.as_str().to_owned()),
        change_count: changes.len() as u32,
        unresolved_count: chapter.unresolved_count() as u32,
        changes,
    })
}

fn change_view(change: &SourceChangeCoverage) -> Result<SourceCoverageChangeView> {
    Ok(SourceCoverageChangeView {
        id: change.change.id.as_str().to_owned(),
        kind: change_kind(change),
        old_start: u32::try_from(change.change.old.start)?,
        old_end: u32::try_from(change.change.old.end)?,
        old_text: change.change.old.text.clone(),
        new_start: u32::try_from(change.change.new.start)?,
        new_end: u32::try_from(change.change.new.end)?,
        new_text: change.change.new.text.clone(),
        resolved: change.is_resolved(),
        resolution: change.resolution.map(resolution_label).map(str::to_owned),
    })
}

fn change_kind(change: &SourceChangeCoverage) -> String {
    use iriebook::utilities::source_evolution::SourceChangeKind;
    match change.change.kind {
        SourceChangeKind::Insert => "insert",
        SourceChangeKind::Replace => "replace",
        SourceChangeKind::Delete => "delete",
    }
    .into()
}

fn coverage_status(status: SourceCoverageStatus) -> &'static str {
    match status {
        SourceCoverageStatus::Unknown => "unknown",
        SourceCoverageStatus::Current => "current",
        SourceCoverageStatus::Stale => "stale",
    }
}

fn resolution_label(kind: SourceResolutionKind) -> &'static str {
    match kind {
        SourceResolutionKind::Applied => "applied",
        SourceResolutionKind::Manual => "manual",
        SourceResolutionKind::NoChangeNeeded => "no_change_needed",
    }
}

fn preview_view(preview: SourceUpdatePreview) -> Result<SourceUpdatePreviewView> {
    match preview {
        SourceUpdatePreview::Planned { operation, summary } => Ok(SourceUpdatePreviewView {
            state: "planned".into(),
            operation: Some(operation_view(&operation)?),
            summary: Some(summary_view(&summary)?),
            message: None,
            reason: None,
        }),
        SourceUpdatePreview::NoChanges => Ok(SourceUpdatePreviewView {
            state: "no_changes".into(),
            operation: None,
            summary: None,
            message: None,
            reason: None,
        }),
        SourceUpdatePreview::Refused(refusal) => Ok(SourceUpdatePreviewView {
            state: "refused".into(),
            operation: None,
            summary: None,
            message: Some(refusal.message),
            reason: Some(refusal_reason(&refusal.reason).into()),
        }),
    }
}

fn summary_view(summary: &SourceUpdateSummary) -> Result<SourceUpdateSummaryView> {
    Ok(SourceUpdateSummaryView {
        change_count: summary.change_count,
        batches: summary
            .batches
            .iter()
            .map(batch_view)
            .collect::<Result<_>>()?,
        essential_input_tokens: summary.essential_input_tokens,
        per_change_context_tokens: summary.per_change_context_tokens,
    })
}

fn batch_view(batch: &SourceUpdateBatch) -> Result<SourceUpdateBatchView> {
    Ok(SourceUpdateBatchView {
        index: batch.index,
        change_start: batch.change_start,
        change_end: batch.change_end,
        estimated_input_tokens: batch.estimated_input_tokens,
        reserved_output_tokens: batch.reserved_output_tokens,
        state: "planned".into(),
    })
}

fn operation_view(operation: &ChapterOperation) -> Result<SourceUpdateOperationView> {
    let work = operation
        .source_update()
        .context("Not a source-update operation")?;
    Ok(SourceUpdateOperationView {
        id: operation.id.to_string(),
        chapter: operation.chapter.to_string(),
        attempt: operation.attempt,
        status: status_label(operation.status).into(),
        provider: operation.model.provider.clone(),
        model: operation.model.model.clone(),
        created_at: operation.created_at.to_rfc3339(),
        updated_at: operation.updated_at.to_rfc3339(),
        total_batches: operation.batches.len() as u32,
        completed_batches: operation.completed_outputs().len() as u32,
        can_resume: operation.can_resume(),
        can_stop: operation.can_stop(),
        resumable_batches: operation.resumable_batches(),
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
        knowledge: work.knowledge_facts.map(|facts| SourceUpdateKnowledgeView {
            allowance_tokens: facts.allowance_tokens,
            guidance_entries: facts.guidance_entries,
            active_terminology: facts.active_terminology,
        }),
        batches: operation
            .batches
            .iter()
            .map(|batch| {
                let (change_start, change_end) = batch
                    .scope
                    .as_change_clusters()
                    .context("A source-update batch must name change clusters")?;
                Ok(SourceUpdateBatchView {
                    index: batch.index,
                    change_start,
                    change_end,
                    estimated_input_tokens: batch.estimated_input_tokens,
                    reserved_output_tokens: batch.reserved_output_tokens,
                    state: batch_state(&batch.outcome).into(),
                })
            })
            .collect::<Result<_>>()?,
    })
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

fn status_label(status: OperationStatus) -> &'static str {
    match status {
        OperationStatus::Planned => "planned",
        OperationStatus::Running => "running",
        OperationStatus::CancelRequested => "cancel_requested",
        OperationStatus::Incomplete => "incomplete",
        OperationStatus::Completed => "completed",
        OperationStatus::Superseded => "superseded",
    }
}

fn batch_state(outcome: &BatchOutcome) -> &'static str {
    match outcome {
        BatchOutcome::Planned => "planned",
        BatchOutcome::Dispatched { .. } => "dispatched",
        BatchOutcome::Completed { .. } => "completed",
        BatchOutcome::Failed {
            output: Some(_), ..
        } => "rejected",
        BatchOutcome::Failed { output: None, .. } => "failed",
        BatchOutcome::OutcomeUnknown { .. } => "outcome_unknown",
        BatchOutcome::Cancelled => "cancelled",
    }
}

fn outcome_view(outcome: SourceUpdateOutcome) -> Result<SourceUpdateOutcomeView> {
    let (state, operation, acknowledgement_required, reason, message) = match outcome {
        SourceUpdateOutcome::Completed { operation, .. } => {
            ("completed", Some(operation), Vec::new(), None, None)
        }
        SourceUpdateOutcome::AlreadyFinished { operation, .. } => {
            ("already_finished", Some(operation), Vec::new(), None, None)
        }
        SourceUpdateOutcome::Incomplete(operation) => {
            ("incomplete", Some(operation), Vec::new(), None, None)
        }
        SourceUpdateOutcome::Cancelled(operation) => {
            ("cancelled", Some(operation), Vec::new(), None, None)
        }
        SourceUpdateOutcome::NeedsAcknowledgement { operation, batches } => (
            "needs_acknowledgement",
            Some(operation),
            batches,
            None,
            None,
        ),
        SourceUpdateOutcome::InputsChanged(operation) => {
            ("inputs_changed", Some(operation), Vec::new(), None, None)
        }
        SourceUpdateOutcome::PartitionChanged(operation) => {
            ("partition_changed", Some(operation), Vec::new(), None, None)
        }
        SourceUpdateOutcome::KnowledgeSelectionChanged(operation) => (
            "knowledge_selection_changed",
            Some(operation),
            Vec::new(),
            None,
            None,
        ),
        SourceUpdateOutcome::Refused(refusal) => (
            "refused",
            None,
            Vec::new(),
            Some(refusal_reason(&refusal.reason).to_owned()),
            Some(refusal.message),
        ),
    };
    Ok(SourceUpdateOutcomeView {
        state: state.into(),
        operation: operation.as_ref().map(operation_view).transpose()?,
        acknowledgement_required,
        reason,
        message,
    })
}

fn refusal_reason(reason: &SourceUpdateRefusalReason) -> &'static str {
    match reason {
        SourceUpdateRefusalReason::EssentialContextExceedsBudget { .. } => {
            "essential_context_exceeds_budget"
        }
        SourceUpdateRefusalReason::ChangeExceedsBudget { .. } => "change_exceeds_budget",
        SourceUpdateRefusalReason::KnowledgeSelectionExceedsAllowance { .. } => {
            "knowledge_selection_exceeds_allowance"
        }
    }
}

fn model_kind(config: &ProviderConfig) -> &'static str {
    crate::translation_generation::kind_label(config.kind)
}
