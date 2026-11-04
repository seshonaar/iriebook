//! Translation generation service for presentation adapters.
//!
//! The service resolves a connection, builds the adapter through the one factory, and hands
//! the work to the core manager. It owns no durable truth: every read goes back to the store,
//! so a status shown here is the status on disk. The only process-local state is the set of
//! cancellation signals for runs that are actually in flight — a live handle, not a cache.

use crate::edition_lineage::resolve_edition_source;
use anyhow::{Context, Result, ensure};
use iriebook::engines::translation::{
    context_budget::ContextSummary, generation_validation::StructuralValidator,
    prompt_assembly::PromptAssembler,
};
use iriebook::managers::translation_generation::{
    GenerationOutcome, GenerationPreview, GenerationRequest, TranslationGenerationManager,
};
use iriebook::resource_access::translation_connections::{
    ConnectionId, ConnectionSettings, TranslationConnections,
};
use iriebook::resource_access::translation_providers::{ProviderConfig, ProviderKind, build};
use iriebook::utilities::{
    chapter_operations::{BatchOutcome, ChapterOperation, OperationId, OperationStatus},
    translation_chapters::ChapterId,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tauri_specta::Event;

const PROGRESS_INTERVAL: std::time::Duration = std::time::Duration::from_millis(300);

#[derive(Debug, Clone, Serialize, Type)]
pub struct BatchKnowledgeView {
    pub selected_tokens: u32,
    pub guidance_entries: u32,
    pub terminology_included: u32,
    pub terminology_omitted: u32,
    pub terminology_irrelevant: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct GenerationBatchView {
    pub index: u32,
    /// Present only for translation batches: half-open source passage range. Other kinds scope
    /// their batches differently and must not be handed a made-up range.
    pub passage_start: Option<u32>,
    pub passage_end: Option<u32>,
    pub estimated_input_tokens: u32,
    pub reserved_output_tokens: u32,
    /// The selection actually frozen with this batch; `None` when the plan used no knowledge.
    pub knowledge: Option<BatchKnowledgeView>,
    /// `planned | dispatched | completed | failed | rejected | outcome_unknown`
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PlanKnowledgeView {
    /// The per-batch cap the plan reserved for knowledge.
    pub allowance_tokens: u32,
    pub guidance_entries: u32,
    pub active_terminology: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct GenerationOperationView {
    pub id: String,
    pub chapter: String,
    pub attempt: u32,
    pub supersedes: Option<String>,
    /// `planned | running | cancel_requested | incomplete | completed | superseded`
    pub status: String,
    pub provider: String,
    pub model: String,
    pub created_at: String,
    pub updated_at: String,
    pub total_batches: u32,
    pub completed_batches: u32,
    pub resumable_batches: Vec<u32>,
    pub failed_batches: Vec<u32>,
    pub rejected_batches: Vec<u32>,
    /// Dispatched but unresolved: may already have run and been billed.
    pub unknown_batches: Vec<u32>,
    pub acknowledged_batches: Vec<u32>,
    /// The cap and active population this attempt's selection was drawn from.
    pub knowledge: Option<PlanKnowledgeView>,
    pub batches: Vec<GenerationBatchView>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PlanSummaryView {
    pub estimator: String,
    pub context_window: u32,
    pub reserved_output_per_batch: u32,
    pub available_input: u32,
    pub passage_count: u32,
    pub batch_count: u32,
    pub instructions_tokens: u32,
    pub previous_accepted_tokens: u32,
    /// Input space this plan reserved for per-batch knowledge.
    pub knowledge_reserve_tokens: u32,
    /// Fixed prompt scaffolding, including the knowledge section label. Not part of the reserve.
    pub protocol_overhead: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct GenerationRefusalView {
    pub message: String,
    /// Machine-readable reason tag, so the presentation layer can translate it.
    pub reason: String,
    pub context_window: u32,
    pub available_input: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct GenerationPreviewView {
    /// Present only when a plan was persisted. A refusal persists nothing.
    pub operation: Option<GenerationOperationView>,
    pub summary: Option<PlanSummaryView>,
    pub refusal: Option<GenerationRefusalView>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct GenerationOutcomeView {
    /// `completed | incomplete | cancelled | needs_acknowledgement | inputs_changed |
    /// segmentation_changed | knowledge_selection_changed | already_finished`
    pub state: String,
    pub operation: GenerationOperationView,
    /// Batches whose outcome is unknown and which still need a human acknowledgement.
    pub acknowledgement_required: Vec<u32>,
    /// Batches whose stored output did not pass structural validation.
    pub rejected_batches: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct GenerationStartRequest {
    pub chapter: String,
    /// `None` uses the translator role. An explicit identity is never silently replaced.
    pub connection: Option<String>,
    /// The active library. The service resolves this edition's source through it before the
    /// plan reads shared guidance; without it there is no honest way to find the book half.
    pub library_path: String,
}

/// Emitted while a run is in flight, with the durable record as it stands.
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct TranslationGenerationProgressEvent(pub GenerationOperationView);

/// Emitted once when a run settles, whatever the verdict.
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct TranslationGenerationFinishedEvent(pub GenerationOutcomeView);

/// Emitted when the run could not start or had to stop because of an error, never a verdict.
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct TranslationGenerationFailedEvent(pub String);

/// Where progress goes while a run is in flight. Typed by the caller, owned by the service.
pub type ProgressSink = Arc<dyn Fn(GenerationOperationView) + Send + Sync>;

/// Where the verdict goes once the run settles. Exactly once, whatever the outcome.
pub type FinishSink = Box<dyn FnOnce(Result<GenerationOutcomeView, String>) + Send>;

pub struct TranslationGenerationService {
    manager: Arc<TranslationGenerationManager>,
    connections: Arc<TranslationConnections>,
}

impl TranslationGenerationService {
    pub fn new(
        manager: Arc<TranslationGenerationManager>,
        connections: Arc<TranslationConnections>,
    ) -> Self {
        Self {
            manager,
            connections,
        }
    }

    pub fn connections(&self) -> Arc<TranslationConnections> {
        self.connections.clone()
    }

    pub fn preview(
        &self,
        book_path: &str,
        request: GenerationStartRequest,
    ) -> Result<GenerationPreviewView> {
        let (edition, request) = self.resolve(book_path, request)?;
        preview_view(self.manager.preview(&edition, request)?)
    }

    /// Start an attempt that supersedes a previous one. The previous record is retained.
    pub fn regenerate(
        &self,
        book_path: &str,
        superseded: &str,
        request: GenerationStartRequest,
    ) -> Result<GenerationPreviewView> {
        let (edition, request) = self.resolve(book_path, request)?;
        let superseded = OperationId::try_from(superseded)?;
        preview_view(self.manager.regenerate(&edition, superseded, request)?)
    }

    /// Run or resume the missing batches of one operation. `progress` is called with the
    /// durable record as it changes; it is never called with anything that is not on disk.
    pub async fn run(
        &self,
        book_path: &str,
        operation: &str,
        connection: Option<&str>,
        progress: Option<&(dyn Fn(GenerationOperationView) + Send + Sync)>,
    ) -> Result<GenerationOutcomeView> {
        let edition = edition(book_path)?;
        let id = OperationId::try_from(operation)?;
        let config = self.compose(connection)?;
        let provider = build(config).map_err(|error| anyhow::anyhow!(error.to_string()))?;
        self.drive(edition, id, &*provider, progress).await
    }

    async fn drive(
        &self,
        edition: &Path,
        id: OperationId,
        provider: &dyn iriebook::resource_access::translation_provider::TranslationProvider,
        progress: Option<&(dyn Fn(GenerationOperationView) + Send + Sync)>,
    ) -> Result<GenerationOutcomeView> {
        let future = self.manager.run(edition, id, provider);
        tokio::pin!(future);
        // Tell the caller what the record says before the first dispatch, so a slow adapter
        // shows a truthful starting state instead of an empty panel.
        if let Some(progress) = progress
            && let Ok(operation) = self.manager.read(edition, id)
        {
            progress(operation_view(&operation));
        }
        loop {
            tokio::select! {
                result = &mut future => return outcome_view(result?),
                _ = tokio::time::sleep(PROGRESS_INTERVAL) => {
                    if let Some(progress) = progress {
                        // A plain read: the live dispatch marker must not be mistaken for a crash.
                        if let Ok(operation) = self.manager.read(edition, id) {
                            progress(operation_view(&operation));
                        }
                    }
                }
            }
        }
    }

    /// Start a run and detach it from the caller.
    ///
    /// Detachment is a guarantee about billable work — a dispatched batch must not vanish
    /// because the surface that asked for it went away — so it belongs to the service rather
    /// than to whichever host happens to spawn things. A second host gets the same guarantee
    /// by calling this, and a host that awaits the future directly is choosing to opt out.
    pub fn start(
        self: &Arc<Self>,
        book_path: String,
        operation: String,
        connection: Option<String>,
        progress: ProgressSink,
        finish: FinishSink,
    ) -> Result<tokio::task::JoinHandle<()>> {
        // Refuse rather than panic: a host that calls this outside a runtime would otherwise
        // abort the process, because a panic cannot unwind across the FFI/command boundary.
        let runtime = tokio::runtime::Handle::try_current().context(
            "Generation must be started from an async host context; the run has not begun",
        )?;
        let service = Arc::clone(self);
        Ok(runtime.spawn(async move {
            let result = service
                .run(
                    &book_path,
                    &operation,
                    connection.as_deref(),
                    Some(progress.as_ref()),
                )
                .await
                .map_err(|error| format!("{error:#}"));
            finish(result);
        }))
    }

    /// Stop new dispatch and let the adapter observe cancellation. Returns the settled record.
    pub fn cancel(&self, book_path: &str, operation: &str) -> Result<GenerationOperationView> {
        let edition = edition(book_path)?;
        let id = OperationId::try_from(operation)?;
        Ok(operation_view(&self.manager.cancel(edition, id)?))
    }

    /// Acknowledge batches whose outcome is unknown. This unlocks an explicit retry; it never
    /// resends anything by itself.
    pub fn acknowledge(
        &self,
        book_path: &str,
        operation: &str,
        batches: &[u32],
    ) -> Result<GenerationOperationView> {
        let edition = edition(book_path)?;
        let id = OperationId::try_from(operation)?;
        ensure!(
            !batches.is_empty(),
            "Acknowledge at least one batch, or leave the operation alone"
        );
        Ok(operation_view(
            &self.manager.acknowledge(edition, id, batches)?,
        ))
    }

    /// Every attempt this edition remembers, newest first. Resuming starts here.
    pub fn operations(&self, book_path: &str) -> Result<Vec<GenerationOperationView>> {
        let edition = edition(book_path)?;
        Ok(self
            .manager
            .operations(edition)?
            .iter()
            .map(operation_view)
            .collect())
    }

    pub fn operation(&self, book_path: &str, operation: &str) -> Result<GenerationOperationView> {
        let edition = edition(book_path)?;
        let id = OperationId::try_from(operation)?;
        Ok(operation_view(&self.manager.inspect(edition, id)?))
    }

    /// Resolve the request against the connection settings as they are *now*. Nothing is
    /// remembered between calls: an endpoint or model edited a second ago is what this reads.
    fn resolve(
        &self,
        book_path: &str,
        request: GenerationStartRequest,
    ) -> Result<(PathBuf, GenerationRequest)> {
        let config = self.compose(request.connection.as_deref())?;
        let chapter = ChapterId::try_from(request.chapter.as_str())?;
        let effort = config.reasoning_effort.unwrap_or_default();
        // Lineage is resolved where discovery lives, through the same function the editorial
        // workspace uses. The core manager validates the IDs again before reading guidance.
        let (edition, source_manuscript) =
            resolve_edition_source(Path::new(&request.library_path), edition(book_path)?)?;
        let source = source_manuscript
            .parent()
            .context("Source manuscript has no book folder")?
            .to_path_buf();
        let request = GenerationRequest {
            chapter,
            source,
            model: iriebook::utilities::chapter_operations::ModelProvenance::new(
                kind_label(config.kind),
                config.model.clone(),
            )?,
            // The connection declares its window and effort when it knows them; otherwise the
            // domain policy answers. Nothing here picks a number by hand.
            budget: iriebook::engines::translation::context_budget::ContextBudget::for_window(
                config.context_window,
                effort,
            ),
            effort,
        };
        Ok((edition, request))
    }

    fn compose(&self, connection: Option<&str>) -> Result<ProviderConfig> {
        let settings: ConnectionSettings = self.connections.load()?;
        let id = match connection {
            Some(id) => ConnectionId::try_from(id)?,
            None => settings
                .roles
                .translator
                .context("Choose a translator connection before generating")?,
        };
        self.connections.compose(&settings, id)
    }
}

fn edition(book_path: &str) -> Result<&Path> {
    Path::new(book_path)
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .context("An edition manuscript path is required")
}

fn kind_label(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::OpenRouter => "open_router",
        ProviderKind::OpenCodeGo => "open_code_go",
        ProviderKind::OpenAiCompatible => "open_ai_compatible",
        ProviderKind::Deterministic => "deterministic",
    }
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

/// Exhaustive on purpose: a new batch outcome must force a decision here rather than fall
/// through to a label nobody chose. A structurally rejected response is stored as a failure
/// *with a retained output*; that retained evidence is exactly what separates it from a
/// provider failure that produced no text.
fn batch_label(outcome: &BatchOutcome) -> &'static str {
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

fn operation_view(operation: &ChapterOperation) -> GenerationOperationView {
    let resumable = operation.resumable_batches();
    GenerationOperationView {
        id: operation.id.to_string(),
        chapter: operation.chapter.to_string(),
        attempt: operation.attempt,
        supersedes: operation.supersedes.map(|id| id.to_string()),
        status: status_label(operation.status).into(),
        provider: operation.model.provider.clone(),
        model: operation.model.model.clone(),
        created_at: operation.created_at.to_rfc3339(),
        updated_at: operation.updated_at.to_rfc3339(),
        total_batches: operation.batches.len() as u32,
        completed_batches: operation.completed_outputs().len() as u32,
        resumable_batches: resumable,
        failed_batches: indices(operation, |outcome| {
            matches!(outcome, BatchOutcome::Failed { .. })
        }),
        rejected_batches: indices(operation, |outcome| {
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
        knowledge: operation
            .translation()
            .ok()
            .and_then(|work| work.knowledge_facts)
            .map(|facts| PlanKnowledgeView {
                allowance_tokens: facts.allowance_tokens,
                guidance_entries: facts.guidance_entries,
                active_terminology: facts.active_terminology,
            }),
        batches: operation
            .batches
            .iter()
            .map(|batch| GenerationBatchView {
                index: batch.index,
                passage_start: batch.scope.as_source_passages().map(|(start, _)| start),
                passage_end: batch.scope.as_source_passages().map(|(_, end)| end),
                estimated_input_tokens: batch.estimated_input_tokens,
                reserved_output_tokens: batch.reserved_output_tokens,
                knowledge: batch.knowledge_facts.map(|facts| BatchKnowledgeView {
                    selected_tokens: facts.selected_tokens,
                    guidance_entries: facts.guidance_entries,
                    terminology_included: facts.terminology_included,
                    terminology_omitted: facts.terminology_omitted,
                    terminology_irrelevant: facts.terminology_irrelevant,
                }),
                state: batch_label(&batch.outcome).into(),
            })
            .collect(),
    }
}

fn indices(operation: &ChapterOperation, predicate: impl Fn(&BatchOutcome) -> bool) -> Vec<u32> {
    operation
        .batches
        .iter()
        .filter(|batch| predicate(&batch.outcome))
        .map(|batch| batch.index)
        .collect()
}

fn summary_view(summary: &ContextSummary) -> PlanSummaryView {
    PlanSummaryView {
        estimator: summary.estimator.clone(),
        context_window: summary.context_window,
        reserved_output_per_batch: summary.reserved_output_per_batch,
        available_input: summary.available_input,
        passage_count: summary.passage_count,
        batch_count: summary.batches.len() as u32,
        instructions_tokens: summary.instructions_tokens,
        previous_accepted_tokens: summary.previous_accepted_tokens,
        knowledge_reserve_tokens: summary.knowledge_reserve_tokens,
        protocol_overhead: summary.protocol_overhead,
    }
}

fn preview_view(preview: GenerationPreview) -> Result<GenerationPreviewView> {
    Ok(match preview {
        GenerationPreview::Planned { operation, summary } => GenerationPreviewView {
            operation: Some(operation_view(&operation)),
            summary: Some(summary_view(&summary)),
            refusal: None,
        },
        GenerationPreview::Refused(refusal) => GenerationPreviewView {
            operation: None,
            summary: None,
            refusal: Some(GenerationRefusalView {
                message: refusal.message,
                reason: refusal_reason(&refusal.reason),
                context_window: refusal.summary.context_window,
                available_input: refusal.summary.available_input,
            }),
        },
    })
}

fn refusal_reason(
    reason: &iriebook::engines::translation::context_budget::RefusalReason,
) -> String {
    use iriebook::engines::translation::context_budget::RefusalReason::*;
    match reason {
        EssentialContextExceedsBudget { .. } => "essential_context_exceeds_budget",
        PassageExceedsBudget { .. } => "passage_exceeds_budget",
        WindowTooSmall { .. } => "window_too_small",
        EmptyChapter => "empty_chapter",
        KnowledgeReserveExceedsBudget { .. } => "knowledge_reserve_exceeds_budget",
        KnowledgeExceedsReserve { .. } => "knowledge_exceeds_reserve",
    }
    .into()
}

fn outcome_view(outcome: GenerationOutcome) -> Result<GenerationOutcomeView> {
    let (state, operation) = match outcome {
        GenerationOutcome::Completed(operation) => ("completed", operation),
        GenerationOutcome::Incomplete(operation) => ("incomplete", operation),
        GenerationOutcome::Cancelled(operation) => ("cancelled", operation),
        GenerationOutcome::NeedsAcknowledgement { operation, .. } => {
            ("needs_acknowledgement", operation)
        }
        GenerationOutcome::InputsChanged { operation } => ("inputs_changed", operation),
        GenerationOutcome::SegmentationChanged { operation } => ("segmentation_changed", operation),
        GenerationOutcome::KnowledgeSelectionChanged { operation } => {
            ("knowledge_selection_changed", operation)
        }
        GenerationOutcome::AlreadyFinished(operation) => ("already_finished", operation),
    };
    let view = operation_view(&operation);
    Ok(GenerationOutcomeView {
        state: state.into(),
        acknowledgement_required: view.unknown_batches.clone(),
        rejected_batches: view.rejected_batches.clone(),
        operation: view,
    })
}

/// Assemble the production manager. `locks` must be the application's single registry, so the
/// editor and generation observe the same chapter ownership.
pub fn production_manager(
    editorial: Arc<iriebook::managers::editorial_manager::EditorialManager>,
    locks: Arc<iriebook::managers::generation_locks::ChapterGenerationLocks>,
) -> Arc<TranslationGenerationManager> {
    Arc::new(TranslationGenerationManager::new(
        editorial,
        Arc::new(iriebook::engines::translation::context_budget::ContextBudgetEngine),
        Arc::new(PromptAssembler),
        Arc::new(StructuralValidator),
        locks,
    ))
}
