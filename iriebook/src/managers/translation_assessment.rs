//! Assessment orchestration over durable operations.
//!
//! The manager plans a bounded set of aligned source/translation pairs, runs or resumes the
//! missing batches through the shared operation lifecycle, consolidates only after every batch
//! has an outcome, and publishes one immutable report. It holds no edition lease across a
//! provider call and never renders a finding itself: discovery goes through the gate.

mod batch_output;

use crate::{
    engines::{
        traits::TranslationContextEngine,
        translation::{
            assessment_prompt::{self, AssessmentPrompt},
            assessment_verification::{Uninterpretable, VerifiedReport, verify},
            context_budget::{
                Assembly, ContextBudget, ContextRefusal, ContextRequest, ContextSummary,
                RefusalReason, segmentation_digest,
            },
            packing::{AlignmentRefusal, assessment_pairing, assessment_passages},
        },
    },
    managers::{
        editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks,
        operation_runs::{self, OperationRuns, RunPreparation},
        operation_surface, translation_evidence,
    },
    resource_access::{
        assessment_store::AssessmentStore,
        chapter_operations::OperationStore,
        editorial_store::EditorialStore,
        translation_provider::{
            CancellationSignal, FinishReason, ProviderError, ProviderErrorKind,
            TranslationProvider, TranslationRequest,
        },
        translation_store::TranslationStore,
    },
    utilities::{
        assessment::{
            self, AssessmentEvidence, AssessmentProvenance, AssessmentReport, AssessmentStaleness,
        },
        chapter_operations::{
            AssessmentInputs, AssessmentPlan, AssessmentWork, BatchScope, ChapterOperation,
            ModelProvenance, OperationBudget, OperationId, OperationKind, OperationStatus,
            OperationWork, Partition, PlannedBatch, ReasoningEffort, ResumeVerdict,
        },
        editorial::{EditorialWorkspace, SnapshotId},
        translation::LanguageTag,
        translation_chapters::ChapterId,
    },
};
use anyhow::{Context, Result, ensure};
use chrono::Utc;
use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

// Leave room for review reasoning even when the window can pack much more text.
const PREFERRED_REVIEW_INPUT_TOKENS: u32 = 8_000;

pub struct TranslationAssessmentManager {
    editorial: Arc<EditorialManager>,
    contexts: Arc<dyn TranslationContextEngine>,
    locks: Arc<ChapterGenerationLocks>,
    /// Live assessment runs in this process, through the shared registry.
    runs: OperationRuns,
}

async fn dispatch_review_batch(
    provider: &dyn TranslationProvider,
    cancellation: &CancellationSignal,
    range: Range<usize>,
    request: TranslationRequest,
    make_request: impl Fn(Range<usize>) -> TranslationRequest,
) -> Result<batch_output::BatchOutput, ProviderError> {
    let mut output = batch_output::BatchOutput::default();
    let mut pending = vec![range.clone()];
    let mut first_request = Some(request);
    while let Some(range) = pending.pop() {
        let request = first_request
            .take()
            .unwrap_or_else(|| make_request(range.clone()));
        let limit = request.reserved_output_tokens;
        let mut response = provider.translate(request, cancellation.clone()).await?;
        // Some endpoints omit the finish reason for an empty completion at the token limit.
        if response.finish == FinishReason::Complete
            && response.text.trim().is_empty()
            && response
                .usage
                .is_some_and(|usage| usage.output_tokens >= limit)
        {
            response.finish = FinishReason::Truncated;
        }
        let finish = response.finish.clone();
        output.record(range.clone(), response);
        if finish == FinishReason::Truncated && range.len() > 1 {
            let middle = range.start + range.len() / 2;
            tracing::info!(
                passages = range.len(),
                "retrying assessment at smaller passage groups"
            );
            pending.push(middle..range.end);
            pending.push(range.start..middle);
        } else if finish != FinishReason::Complete {
            break;
        }
    }
    Ok(output)
}

/// What the caller asks for. The assessor role is resolved by the caller; this manager records
/// the resolved model rather than choosing one.
pub struct AssessmentRequest {
    pub chapter: ChapterId,
    pub model: ModelProvenance,
    pub budget: ContextBudget,
    pub effort: ReasoningEffort,
    /// The language rationales must be written in, independent of the target language.
    pub review_language: String,
    /// The original book this edition descends from. Validated against durable lineage before
    /// shared guidance is read, so a wrong path refuses rather than silently dropping it.
    pub source: PathBuf,
}

// Shaped for one call at a time; boxing would only add indirection.
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum AssessmentPreview {
    Planned {
        operation: ChapterOperation,
        summary: ContextSummary,
    },
    Refused(ContextRefusal),
    /// The source and working translation do not divide into the same number of passages.
    /// Assessment cannot invent an alignment, so nothing is persisted.
    Unaligned(AlignmentRefusal),
}

// Shaped for one call at a time; boxing would only add indirection.
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum AssessmentOutcome {
    Completed {
        operation: ChapterOperation,
        report: AssessmentReport,
    },
    /// The operation was already complete; the report is returned or published if a crash
    /// happened between settlement and publication.
    AlreadyFinished {
        operation: ChapterOperation,
        report: AssessmentReport,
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

/// What a reader is allowed to do with a stored report. Only `Applicable` carries findings, and
/// it can only be produced by the gate.
#[derive(Debug)]
pub enum ReportReading {
    Applicable(VerifiedReport),
    Uninterpretable {
        report: AssessmentReport,
        reason: Uninterpretable,
    },
}

impl TranslationAssessmentManager {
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

    /// Plan one bounded assessment attempt and persist it. A refusal or misalignment persists
    /// nothing: there is no half-planned assessment to clean up.
    pub fn preview(&self, edition: &Path, request: AssessmentRequest) -> Result<AssessmentPreview> {
        let manifest =
            TranslationStore::load_edition(edition)?.context("Edition manifest is missing")?;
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
        let review_language = LanguageTag::parse(&request.review_language)?
            .as_str()
            .to_owned();

        let sources = translation_evidence::read(edition, &request.source)?;
        let knowledge_allowance = sources.allowance(request.budget);
        let workspace = self.editorial.open(edition)?;
        let chapter = workspace
            .state
            .chapters
            .iter()
            .find(|candidate| candidate.id == request.chapter)
            .context("Chapter source text is unavailable")?;
        let source_text = EditorialStore::read_snapshot(edition, &chapter.source)?;
        let translation_text = EditorialStore::read_snapshot(edition, &chapter.working)?;
        let mut pairing =
            match assessment_pairing(&source_text, &translation_text, self.contexts.as_ref()) {
                Ok(pairing) => pairing,
                Err(refusal) => return Ok(AssessmentPreview::Unaligned(refusal)),
            };
        let context = ContextRequest {
            budget: request.budget,
            preferred_input_tokens: Some(PREFERRED_REVIEW_INPUT_TOKENS),
            instructions: &sources.instructions,
            chapter_source: &source_text,
            previous_accepted: None,
            neighbours: &[],
            knowledge_reserve_tokens: knowledge_allowance,
        };
        let mut assembly = self.contexts.assemble_units(&context, &pairing.units())?;
        // Blank lines mark scene breaks; an oversized scene can still be reviewed in
        // batches if its existing manuscript lines can be paired on both sides.
        if matches!(
            &assembly,
            Assembly::Refused(ContextRefusal {
                reason: RefusalReason::PassageExceedsBudget { .. },
                ..
            })
        ) && let Some(finer) = pairing.finer_pairing(&source_text, &translation_text)
        {
            pairing = finer;
            assembly = self.contexts.assemble_units(&context, &pairing.units())?;
        }
        let plan = match assembly {
            Assembly::Refused(mut refusal) => {
                if let RefusalReason::PassageExceedsBudget {
                    passage,
                    passage_tokens,
                    available_input,
                } = refusal.reason
                {
                    refusal.message = format!(
                        "Review passage {} needs {passage_tokens} tokens, but only {available_input} \
                         fit in one batch. It cannot be safely split at existing line breaks. \
                         Try lowering the assessor's reasoning effort or using a larger context window.",
                        passage.saturating_add(1)
                    );
                }
                return Ok(AssessmentPreview::Refused(refusal));
            }
            Assembly::Fits(plan) => plan,
        };
        let guidance_tokens = sources.guidance_tokens();
        if guidance_tokens > knowledge_allowance {
            return Ok(AssessmentPreview::Refused(ContextRefusal {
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
        let inputs = self.evidence(
            &workspace,
            request.chapter,
            frozen.instructions,
            frozen.knowledge,
            manifest.source_language.as_str(),
            manifest.target_language.as_str(),
            &review_language,
        )?;
        let knowledge_selector = sources.selector(self.contexts.estimator());
        let mut batches = Vec::with_capacity(plan.batches.len());
        for batch in &plan.batches {
            let slice: Vec<&str> = pairing
                .source
                .get(batch.passage_start as usize..batch.passage_end as usize)
                .context("Planned passage range is outside the captured chapter")?
                .iter()
                .map(|passage| passage.text)
                .collect();
            let frozen =
                translation_evidence::freeze_batch(&lease, &sources, knowledge_allowance, &slice)?;
            batches.push(
                PlannedBatch::planned(
                    batch.index,
                    batch.passage_start,
                    batch.passage_end,
                    batch.estimated_input_tokens,
                    batch.reserved_output_tokens,
                )
                .with_scope(BatchScope::paired_passages(
                    batch.passage_start,
                    batch.passage_end,
                ))
                .with_knowledge(frozen.knowledge)
                .with_knowledge_facts(frozen.facts),
            );
        }

        let operation = ChapterOperation::assess(
            AssessmentPlan {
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
                batches,
                estimator: plan.summary.estimator.clone(),
                partition: Partition::new(pairing.algorithm, segmentation_digest(&pairing.source))?,
                knowledge_selector,
            },
            Utc::now(),
        )?;
        lease.save_new(&operation)?;
        Ok(AssessmentPreview::Planned {
            operation,
            summary: plan.summary,
        })
    }

    /// Run or resume the missing batches of one assessment.
    pub async fn run(
        &self,
        edition: &Path,
        id: OperationId,
        provider: &dyn TranslationProvider,
    ) -> Result<AssessmentOutcome> {
        let store = OperationStore::new(edition);
        let (mut operation, guard) = match operation_runs::prepare(
            &self.runs,
            &self.locks,
            &store,
            id,
            OperationKind::AssessChapter,
            "assessment",
        )? {
            RunPreparation::Completed { guard, operation } => {
                let report = self.publish_report(edition, &operation)?;
                drop(guard);
                return Ok(AssessmentOutcome::AlreadyFinished { operation, report });
            }
            RunPreparation::Superseded { .. } => {
                anyhow::bail!("This assessment attempt has been superseded");
            }
            RunPreparation::NeedsAcknowledgement {
                operation,
                batches,
                guard,
            } => {
                drop(guard);
                return Ok(AssessmentOutcome::NeedsAcknowledgement { operation, batches });
            }
            RunPreparation::Ready { guard, operation } => (operation, guard),
        };
        let current = self
            .current_inputs(edition, &operation)?
            .context("The chapter no longer exists in this edition")?;
        tracing::info!(
            operation = %id,
            "assessment run ownership acquired"
        );
        let source_text = EditorialStore::read_snapshot(edition, &current.chapter_source)?;
        let work = operation.assessment()?;
        let algorithm = &work.partition.algorithm;
        let Some(segmented) = assessment_passages(&source_text, self.contexts.as_ref(), algorithm)
        else {
            return Ok(AssessmentOutcome::SegmentationChanged(operation));
        };
        let knowledge_selector = translation_evidence::selector_identity(
            operation.assessment()?.inputs.knowledge.is_some(),
            self.contexts.estimator(),
        );
        let current_work = OperationWork::AssessChapter(AssessmentWork {
            inputs: current,
            partition: Partition::new(algorithm, segmentation_digest(&segmented))?,
            knowledge_selector,
        });
        match operation.resume_verdict(&current_work) {
            ResumeVerdict::Matches => {}
            ResumeVerdict::EvidenceChanged => {
                return Ok(AssessmentOutcome::InputsChanged(operation));
            }
            ResumeVerdict::PartitionChanged => {
                return Ok(AssessmentOutcome::SegmentationChanged(operation));
            }
            ResumeVerdict::KnowledgeSelectionChanged => {
                return Ok(AssessmentOutcome::KnowledgeSelectionChanged(operation));
            }
        }

        let work = operation.assessment()?.clone();
        let instructions = match &work.inputs.instructions {
            Some(snapshot) => EditorialStore::read_snapshot(edition, snapshot)?,
            None => String::new(),
        };
        let translation_text = EditorialStore::read_snapshot(edition, &work.inputs.translation)?;
        let translation_passages = assessment_passages(
            &translation_text,
            self.contexts.as_ref(),
            &work.partition.algorithm,
        )
        .context("The assessment uses an unsupported passage partition")?;

        if let Some(reset) = operation_runs::reset_retryable(&store, &operation)? {
            operation = reset;
        }

        for index in operation.resumable_batches() {
            if guard.signal().is_cancelled() {
                operation = crate::managers::operation_runs::cancel_owned(edition, operation)?;
                return Ok(AssessmentOutcome::Cancelled(operation));
            }
            let batch = operation.batch(index)?;
            let (start, end) = batch
                .scope
                .as_paired_passages()
                .context("An assessment runner cannot dispatch a batch without paired passages")?;
            let source_slice: Vec<&str> = segmented
                .get(start as usize..end as usize)
                .context("Planned passage range is outside the captured chapter")?
                .iter()
                .map(|passage| passage.text)
                .collect();
            let translation_slice: Vec<&str> = translation_passages
                .get(start as usize..end as usize)
                .context("The working translation no longer pairs with the captured chapter")?
                .iter()
                .map(|passage| passage.text)
                .collect();
            let knowledge = match &batch.knowledge {
                Some(snapshot) => EditorialStore::read_snapshot(edition, snapshot)?,
                None => String::new(),
            };
            let make_request = |range: Range<usize>| TranslationRequest {
                model: operation.model.model.clone(),
                messages: assessment_prompt::messages(&AssessmentPrompt {
                    source_language: &work.inputs.source_language,
                    target_language: &work.inputs.target_language,
                    review_language: &work.inputs.review_language,
                    instructions: &instructions,
                    knowledge: &knowledge,
                    source: &source_slice[range.clone()],
                    translation: &translation_slice[range],
                }),
                reserved_output_tokens: batch.reserved_output_tokens,
                reasoning_effort: Some(operation.budget.reasoning_effort),
            };
            let range = 0..source_slice.len();
            let request = make_request(range.clone());
            let digest = format!(
                "sha256:{}",
                SnapshotId::for_text(
                    &serde_json::to_string(&request).context("Cannot digest the request")?
                )
                .as_str()
            );

            tracing::info!(
                operation = %id,
                batch = index,
                "assessment dispatch beginning"
            );
            let dispatched = store
                .lease()?
                .dispatch(&operation, index, digest, Utc::now())?;
            tracing::info!(
                operation = %id,
                batch = index,
                "assessment dispatch recorded"
            );
            let response =
                dispatch_review_batch(provider, guard.signal(), range, request, make_request).await;
            operation = dispatched;
            match response {
                Ok(output) => {
                    operation = store.lease()?.record_output(
                        &operation,
                        index,
                        &output.snapshot()?,
                        output.usage(),
                        Utc::now(),
                    )?;
                }
                Err(error) if error.kind == ProviderErrorKind::Cancelled => {
                    operation = crate::managers::operation_runs::cancel_owned(edition, operation)?;
                    return Ok(AssessmentOutcome::Cancelled(operation));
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
            let report = self.publish_report(edition, &operation)?;
            Ok(AssessmentOutcome::Completed { operation, report })
        } else {
            Ok(AssessmentOutcome::Incomplete(operation))
        }
    }

    pub fn read(&self, edition: &Path, id: OperationId) -> Result<ChapterOperation> {
        operation_surface::read(edition, id, OperationKind::AssessChapter)
    }

    pub fn inspect(&self, edition: &Path, id: OperationId) -> Result<ChapterOperation> {
        operation_surface::inspect(edition, id, OperationKind::AssessChapter, &self.locks)
    }

    pub fn operations(&self, edition: &Path) -> Result<Vec<ChapterOperation>> {
        operation_surface::operations(edition, OperationKind::AssessChapter, &self.locks)
    }

    pub fn acknowledge(
        &self,
        edition: &Path,
        id: OperationId,
        batches: &[u32],
    ) -> Result<ChapterOperation> {
        operation_surface::acknowledge(
            edition,
            id,
            batches,
            OperationKind::AssessChapter,
            &self.locks,
        )
    }

    pub fn cancel(&self, edition: &Path, id: OperationId) -> Result<ChapterOperation> {
        operation_surface::cancel(
            edition,
            id,
            OperationKind::AssessChapter,
            &self.runs,
            &self.locks,
        )
    }

    pub fn running_operations(&self) -> Vec<OperationId> {
        operation_surface::running_operations(&self.runs)
    }

    /// The stored report's durable facts: provenance, coverage, verdict. Findings outside this
    /// crate are reachable only through [`Self::verified`] and [`Self::latest`].
    pub fn report(&self, edition: &Path, id: OperationId) -> Result<Option<AssessmentReport>> {
        AssessmentStore::new(edition).read(id)
    }

    /// Read one report through the gate. Missing operation or snapshots are gate refusals, not
    /// surface decisions.
    pub fn verified(&self, edition: &Path, id: OperationId) -> Result<Option<ReportReading>> {
        let Some(report) = self.report(edition, id)? else {
            return Ok(None);
        };
        Ok(Some(self.read_with_gate(edition, report)?))
    }

    /// The newest report's durable facts for one chapter. Same visibility rule as [`Self::report`].
    pub fn latest_report(
        &self,
        edition: &Path,
        chapter: ChapterId,
    ) -> Result<Option<AssessmentReport>> {
        Ok(assessment::latest_report(&AssessmentStore::new(edition).list()?, chapter).cloned())
    }

    /// Discovery feeds the gate: the newest report is returned as applicable findings only when
    /// it re-establishes its text, plan, segmentation and anchors against durable truth.
    pub fn latest(&self, edition: &Path, chapter: ChapterId) -> Result<Option<ReportReading>> {
        let Some(report) = self.latest_report(edition, chapter)? else {
            return Ok(None);
        };
        Ok(Some(self.read_with_gate(edition, report)?))
    }

    /// Whether a stored report still reflects the four text facts it assessed. Languages and the
    /// prompt policy are recorded but are not staleness facts (D5); a build update must not
    /// stale every report.
    pub fn staleness(
        &self,
        edition: &Path,
        source: &Path,
        report: &AssessmentReport,
    ) -> Result<AssessmentStaleness> {
        let sources = translation_evidence::read(edition, source)?;
        let workspace = self.editorial.open_readonly(edition)?;
        let chapter = workspace
            .state
            .chapters
            .iter()
            .find(|candidate| candidate.id == report.provenance.chapter)
            .context("The assessed chapter no longer exists in this edition")?;
        Ok(assessment::staleness(
            report,
            &AssessmentEvidence {
                chapter_source: chapter.source.clone(),
                translation: chapter.working.clone(),
                instructions: sources.instructions_snapshot(),
                knowledge: sources.knowledge_snapshot(),
            },
        ))
    }

    fn read_with_gate(
        &self,
        edition: &Path,
        mut report: AssessmentReport,
    ) -> Result<ReportReading> {
        // Absence is a gate refusal; an unreadable store or snapshot is an I/O error and must
        // not be reported as if the durable fact were gone.
        let operation = OperationStore::new(edition).read_optional(report.provenance.operation)?;
        let source =
            EditorialStore::read_snapshot_optional(edition, &report.provenance.chapter_source)?;
        let translation =
            EditorialStore::read_snapshot_optional(edition, &report.provenance.translation)?;
        let verify_report = |report: &AssessmentReport| {
            verify(
                report,
                operation.as_ref(),
                source.as_deref(),
                translation.as_deref(),
                self.contexts.as_ref(),
            )
        };
        let verified = match verify_report(&report) {
            Ok(verified) => verified,
            Err(reason) => return Ok(ReportReading::Uninterpretable { report, reason }),
        };
        if let (Some(operation), Some(translation)) = (&operation, &translation)
            && self.restore_legacy_findings(edition, operation, translation, &mut report)?
        {
            return Ok(match verify_report(&report) {
                Ok(recovered) => ReportReading::Applicable(recovered),
                Err(reason) => ReportReading::Uninterpretable { report, reason },
            });
        }
        Ok(ReportReading::Applicable(verified))
    }

    fn restore_legacy_findings(
        &self,
        edition: &Path,
        operation: &ChapterOperation,
        translation: &str,
        report: &mut AssessmentReport,
    ) -> Result<bool> {
        let batches = report.recoverable_batches();
        if batches.is_empty() || operation.status != OperationStatus::Completed {
            return Ok(false);
        }
        let work = operation.assessment()?;
        let passages = assessment_passages(
            translation,
            self.contexts.as_ref(),
            &work.partition.algorithm,
        )
        .context("The assessment uses an unsupported passage partition")?;
        let passages: Vec<_> = passages.iter().map(|passage| passage.text).collect();
        let mut restored = false;
        for index in batches {
            let batch = operation.batch(index)?;
            let (start, end) = batch
                .scope
                .as_paired_passages()
                .context("Expected paired assessment passages")?;
            let slice = passages
                .get(start as usize..end as usize)
                .context("Assessment batch is outside the saved translation")?;
            let crate::utilities::chapter_operations::BatchOutcome::Completed { output, .. } =
                &batch.outcome
            else {
                continue;
            };
            if let Some(response) = EditorialStore::read_snapshot_optional(edition, output)? {
                restored |= report
                    .restore_partial_batch(index, batch_output::resolve(index, slice, &response));
            }
        }
        Ok(restored)
    }

    /// Build and publish the report for a completed assessment. If a crash published it before
    /// the run returned, the immutable copy wins and is returned unchanged.
    fn publish_report(
        &self,
        edition: &Path,
        operation: &ChapterOperation,
    ) -> Result<AssessmentReport> {
        let store = AssessmentStore::new(edition);
        if let Some(existing) = store.read(operation.id)? {
            return Ok(existing);
        }
        let work = operation.assessment()?;
        let translation_text = EditorialStore::read_snapshot(edition, &work.inputs.translation)?;
        let passages = assessment_passages(
            &translation_text,
            self.contexts.as_ref(),
            &work.partition.algorithm,
        )
        .context("The assessment uses an unsupported passage partition")?;
        let mut outcomes = Vec::with_capacity(operation.batches.len());
        for batch in &operation.batches {
            let (start, end) = batch
                .scope
                .as_paired_passages()
                .context("An assessment report needs paired batch scopes")?;
            let slice: Vec<&str> = passages
                .get(start as usize..end as usize)
                .context("The working translation no longer pairs with the planned batch")?
                .iter()
                .map(|passage| passage.text)
                .collect();
            let output = match &batch.outcome {
                crate::utilities::chapter_operations::BatchOutcome::Completed {
                    output, ..
                } => output,
                _ => anyhow::bail!(
                    "Assessment batch {} has no outcome; a report needs every batch",
                    batch.index
                ),
            };
            let response = EditorialStore::read_snapshot(edition, output)?;
            let outcome = batch_output::resolve(batch.index, &slice, &response);
            match &outcome {
                assessment::BatchOutcome::Invalid(assessment::Violation::OutputLimit) => {
                    tracing::warn!(operation = %operation.id, batch = batch.index, "assessment passage reached the output limit")
                }
                assessment::BatchOutcome::Partial { findings, rejected } => {
                    tracing::warn!(operation = %operation.id, batch = batch.index, verified = findings.len(), rejected = rejected.len(), "assessment batch returned unverifiable findings")
                }
                _ => {}
            }
            outcomes.push(outcome);
        }
        let report = AssessmentReport::consolidate(
            AssessmentProvenance {
                operation: operation.id,
                edition_id: operation.edition_id,
                chapter: operation.chapter,
                model: operation.model.clone(),
                budget: operation.budget,
                source_manuscript: work.inputs.source_manuscript.clone(),
                chapter_source: work.inputs.chapter_source.clone(),
                translation: work.inputs.translation.clone(),
                instructions: work.inputs.instructions.clone(),
                knowledge: work.inputs.knowledge.clone(),
                source_language: work.inputs.source_language.clone(),
                target_language: work.inputs.target_language.clone(),
                review_language: work.inputs.review_language.clone(),
                // Stamped by consolidation from this build; never caller-supplied.
                prompt: String::new(),
                created_at: Utc::now(),
            },
            operation.batches.len() as u32,
            &outcomes,
        );
        store.publish(&report)?;
        Ok(report)
    }

    /// The one place editorial facts become assessment evidence. Preview and resume both use it.
    #[allow(clippy::too_many_arguments)]
    fn evidence(
        &self,
        workspace: &EditorialWorkspace,
        chapter: ChapterId,
        instructions: Option<SnapshotId>,
        knowledge: Option<SnapshotId>,
        source_language: &str,
        target_language: &str,
        review_language: &str,
    ) -> Result<AssessmentInputs> {
        let found = workspace
            .state
            .chapters
            .iter()
            .find(|candidate| candidate.id == chapter)
            .context("Chapter does not belong to this edition")?;
        Ok(AssessmentInputs {
            source_manuscript: workspace.state.manuscript.clone(),
            chapter_source: found.source.clone(),
            translation: found.working.clone(),
            instructions,
            knowledge,
            source_language: source_language.to_owned(),
            target_language: target_language.to_owned(),
            review_language: review_language.to_owned(),
        })
    }

    /// Recompute the evidence a resume must still match. Instructions, knowledge and the review
    /// language are pinned by the plan; editorial state and the manifest can drift.
    fn current_inputs(
        &self,
        edition: &Path,
        operation: &ChapterOperation,
    ) -> Result<Option<AssessmentInputs>> {
        let manifest =
            TranslationStore::load_edition(edition)?.context("Edition manifest is missing")?;
        let planned = &operation.assessment()?.inputs;
        let workspace = self.editorial.open(edition)?;
        let Some(found) = workspace
            .state
            .chapters
            .iter()
            .find(|candidate| candidate.id == operation.chapter)
        else {
            return Ok(None);
        };
        Ok(Some(AssessmentInputs {
            source_manuscript: workspace.state.manuscript.clone(),
            chapter_source: found.source.clone(),
            translation: found.working.clone(),
            instructions: planned.instructions.clone(),
            knowledge: planned.knowledge.clone(),
            source_language: manifest.source_language.as_str().to_owned(),
            target_language: manifest.target_language.as_str().to_owned(),
            review_language: planned.review_language.clone(),
        }))
    }
}
