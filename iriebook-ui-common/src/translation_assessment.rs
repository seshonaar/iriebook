//! Presentation seam for assessment runs, reports, findings and application.
//!
//! The assessment manager owns report publication and the verification gate; this module owns
//! only the owned shapes a surface can keep after the verified report has been dropped. It also
//! holds opaque application-preview tokens, because a preview must remain bound to the checked
//! edit that produced it rather than being re-resolved from a finding id.

use crate::{
    edition_lineage::{edition_folder, resolve_edition_source},
    editorial_commands::{
        self, EditorChapterInput, EditorWorkspace, EditorWriteIntent, EditorWriteRequest,
    },
    editorial_sessions::EditorialSessions,
};
use anyhow::{Context, Result, bail, ensure};
use iriebook::{
    engines::translation::{
        application::{self, ApplicableEdit, ApplicationPreview, FindingLocation},
        assessment::{AssessmentReport, Coverage, Finding, Verdict},
        assessment_verification::Uninterpretable,
        context_budget::ContextBudget,
    },
    managers::translation_assessment::{
        AssessmentOutcome, AssessmentPreview, AssessmentRequest, ReportReading,
        TranslationAssessmentManager,
    },
    resource_access::{
        translation_connections::TranslationConnections,
        translation_providers::{ProviderConfig, build},
        translation_store::TranslationStore,
    },
    utilities::{
        assessment::{AssessmentStaleness, ChangedAssessmentFact},
        chapter_operations::{BatchOutcome, ChapterOperation, OperationId},
        editorial::SnapshotId,
        editorial_drafts::EditorialToken,
        translation::EditionId,
        translation_chapters::ChapterId,
    },
};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri_specta::Event;
use uuid::Uuid;

const PREVIEW_CACHE_LIMIT: usize = 64;

/// One durable assessment operation, with the status facts the surface renders.
#[derive(Debug, Clone, Serialize, Type)]
pub struct AssessmentOperationView {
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
    pub failed_batches: Vec<u32>,
    pub rejected_batches: Vec<u32>,
    /// Dispatched but unresolved: may already have run and been billed.
    pub unknown_batches: Vec<u32>,
    pub acknowledged_batches: Vec<u32>,
}

/// A finding projected out of the verified report. `range` and `navigation` are present only
/// when the target resolved exactly once in the current text.
#[derive(Debug, Clone, Serialize, Type)]
pub struct AssessmentFindingView {
    pub id: String,
    pub batch: u32,
    pub category: String,
    pub severity: String,
    pub rationale: String,
    pub suggestion: Option<String>,
    /// `ready | no-suggestion | ambiguous | absent`
    pub applicability: String,
    pub target: Option<String>,
    pub range_start: Option<u32>,
    pub range_end: Option<u32>,
    /// UTF-16 offsets for the CodeMirror widget; the durable/contract range stays in bytes.
    pub navigation_start: Option<u32>,
    pub navigation_end: Option<u32>,
    pub context_matches: Option<bool>,
    /// Content identity of the current working text used for this projection.
    pub snapshot_id: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AssessmentReportView {
    pub operation: String,
    pub provider: String,
    pub model: String,
    pub created_at: String,
    /// `complete | partial`
    pub coverage: String,
    pub missing_batches: Vec<u32>,
    pub output_limited_batches: Vec<u32>,
    pub rejected_finding_count: u32,
    /// `acceptable | needs_attention | serious_issues`; absent for partial coverage.
    pub verdict: Option<String>,
    pub planned_batches: u32,
    pub stale: bool,
    /// `chapter_source | translation | instructions | knowledge`
    pub changed_facts: Vec<String>,
    pub findings: Vec<AssessmentFindingView>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AssessmentView {
    pub chapter: String,
    pub operations: Vec<AssessmentOperationView>,
    pub report: Option<AssessmentReportView>,
    /// Present only when the report failed the verification gate. Findings are never shown in
    /// that case; the report's durable facts remain readable.
    pub uninterpretable: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct AssessmentStartRequest {
    pub chapter: String,
    /// `None` uses the assessor role. An explicit identity is never silently replaced.
    pub connection: Option<String>,
    pub library_path: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AssessmentStartView {
    /// `planned | refused | unaligned`
    pub state: String,
    pub operation: Option<AssessmentOperationView>,
    pub message: Option<String>,
    /// Machine-readable reason for a context refusal.
    pub reason: Option<String>,
    pub source_passages: Option<u32>,
    pub translation_passages: Option<u32>,
    pub alignment_location: Option<AssessmentAlignmentLocation>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AssessmentAlignmentLocation {
    pub source_line: u32,
    pub translation_line: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AssessmentOutcomeView {
    pub state: String,
    pub operation: AssessmentOperationView,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AssessmentPreviewView {
    pub finding_id: String,
    /// `ready | no-suggestion | ambiguous | absent | report_changed`
    pub state: String,
    /// The report operation the preview was checked against. A newer report invalidates the
    /// displayed one rather than re-resolving the same finding id against different content.
    pub report_operation: String,
    pub token: Option<String>,
    pub target: Option<String>,
    pub replacement: Option<String>,
    pub range_start: Option<u32>,
    pub range_end: Option<u32>,
    pub navigation_start: Option<u32>,
    pub navigation_end: Option<u32>,
    pub context_matches: Option<bool>,
    pub before: Option<String>,
    pub after: Option<String>,
    pub snapshot_id: String,
}

#[derive(Debug, Serialize, Type)]
pub struct AssessmentApplyView {
    pub finding_id: String,
    /// `applied | stale | refused | report_changed`
    pub state: String,
    /// Empty for `applied`; the surface translates the state itself.
    pub message: Option<String>,
    pub workspace: Option<EditorWorkspace>,
}

#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct TranslationAssessmentProgressEvent(pub AssessmentOperationView);

#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct TranslationAssessmentFinishedEvent(pub AssessmentOutcomeView);

#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct TranslationAssessmentFailedEvent(pub String);

pub type ProgressSink = Arc<dyn Fn(AssessmentOperationView) + Send + Sync>;
pub type FinishSink = Box<dyn FnOnce(Result<AssessmentOutcomeView, String>) + Send>;

#[derive(Clone)]
struct CachedPreview {
    finding_id: String,
    report_operation: String,
    edition: PathBuf,
    edition_id: EditionId,
    chapter: ChapterId,
    edit: ApplicableEdit,
}

pub struct TranslationAssessmentService {
    manager: Arc<TranslationAssessmentManager>,
    sessions: Arc<EditorialSessions>,
    connections: Arc<TranslationConnections>,
    previews: Mutex<HashMap<String, CachedPreview>>,
}

impl TranslationAssessmentService {
    pub fn new(
        manager: Arc<TranslationAssessmentManager>,
        sessions: Arc<EditorialSessions>,
        connections: Arc<TranslationConnections>,
    ) -> Self {
        Self {
            manager,
            sessions,
            connections,
            previews: Mutex::new(HashMap::new()),
        }
    }

    /// Read the newest report through the manager's gate and project owned values. The current
    /// text is supplied by the editor surface: applicability must describe what the reviewer is
    /// looking at, not a borrow that outlived the report.
    pub fn view(
        &self,
        book_path: &str,
        library_path: &str,
        chapter: &str,
        current_text: &str,
    ) -> Result<AssessmentView> {
        let edition = edition_folder(book_path)?;
        let chapter = ChapterId::try_from(chapter)?;
        let (_, source_manuscript) = resolve_edition_source(Path::new(library_path), &edition)?;
        let source = source_manuscript
            .parent()
            .context("Source manuscript has no book folder")?;

        let operations = self
            .manager
            .operations(&edition)?
            .into_iter()
            .filter(|operation| operation.chapter == chapter)
            .map(|operation| operation_view(&operation))
            .collect();

        let mut uninterpretable = None;
        let mut report = None;
        let mut findings = Vec::new();
        if let Some(reading) = self.manager.latest(&edition, chapter)? {
            match reading {
                ReportReading::Applicable(verified) => {
                    report = Some(verified.report().clone());
                    findings = verified
                        .findings()
                        .iter()
                        .map(|finding| finding.finding().clone())
                        .collect();
                }
                ReportReading::Uninterpretable {
                    report: stored,
                    reason,
                } => {
                    uninterpretable = Some(uninterpretable_label(&reason));
                    report = Some(stored);
                }
            }
        }

        let report = match report {
            Some(report) => {
                let stale = self.manager.staleness(&edition, source, &report)?;
                Some(report_view(&report, &findings, current_text, &stale))
            }
            None => None,
        };

        Ok(AssessmentView {
            chapter: chapter.to_string(),
            operations,
            report,
            uninterpretable,
        })
    }

    /// Resolve the assessor role, plan one attempt, and detach its run. A refusal or an
    /// unaligned pair persists nothing; the returned state says which happened.
    pub fn start(
        self: &Arc<Self>,
        book_path: &str,
        request: AssessmentStartRequest,
        progress: ProgressSink,
        finish: FinishSink,
    ) -> Result<AssessmentStartView> {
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
        let provider = build(config.clone()).map_err(|error| anyhow::anyhow!(error.to_string()))?;
        let assessment = AssessmentRequest {
            chapter,
            model: iriebook::utilities::chapter_operations::ModelProvenance::new(
                crate::translation_generation::kind_label(config.kind),
                config.model.clone(),
            )?,
            budget: ContextBudget::for_assessment_window(config.context_window, effort),
            effort,
            // Current product default: rationales are written in the target language. A
            // user-chosen review language would enter here and be frozen by the manager.
            review_language: manifest.target_language.as_str().to_owned(),
            source,
        };

        match self.manager.preview(&edition, assessment)? {
            AssessmentPreview::Planned { operation, .. } => {
                let view = operation_view(&operation);
                let id = operation.id;
                let service = Arc::clone(self);
                crate::run_progress::spawn_detached(
                    "Assessment must be started from an async host context; no run has begun",
                    async move {
                        service
                            .drive(&edition, id, &*provider, Some(progress.as_ref()))
                            .await
                    },
                    finish,
                )?;
                Ok(AssessmentStartView {
                    state: "planned".into(),
                    operation: Some(view),
                    message: None,
                    reason: None,
                    source_passages: None,
                    translation_passages: None,
                    alignment_location: None,
                })
            }
            AssessmentPreview::Refused(refusal) => Ok(AssessmentStartView {
                state: "refused".into(),
                operation: None,
                message: Some(refusal.message),
                reason: Some(crate::translation_generation::refusal_reason(
                    &refusal.reason,
                )),
                source_passages: None,
                translation_passages: None,
                alignment_location: None,
            }),
            AssessmentPreview::Unaligned(refusal) => Ok(AssessmentStartView {
                state: "unaligned".into(),
                operation: None,
                message: None,
                reason: None,
                source_passages: Some(refusal.source_passages),
                translation_passages: Some(refusal.translation_passages),
                alignment_location: Some(AssessmentAlignmentLocation {
                    source_line: refusal.source_line,
                    translation_line: refusal.translation_line,
                }),
            }),
        }
    }

    async fn drive(
        &self,
        edition: &Path,
        id: OperationId,
        provider: &dyn iriebook::resource_access::translation_provider::TranslationProvider,
        progress: Option<&(dyn Fn(AssessmentOperationView) + Send + Sync)>,
    ) -> Result<AssessmentOutcomeView> {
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

    pub fn cancel(&self, book_path: &str, operation: &str) -> Result<AssessmentOperationView> {
        let edition = edition_folder(book_path)?;
        let id = OperationId::try_from(operation)?;
        Ok(operation_view(&self.manager.cancel(&edition, id)?))
    }

    pub fn acknowledge(
        &self,
        book_path: &str,
        operation: &str,
        batches: &[u32],
    ) -> Result<AssessmentOperationView> {
        ensure!(
            !batches.is_empty(),
            "Acknowledge at least one batch, or leave the operation alone"
        );
        let edition = edition_folder(book_path)?;
        let id = OperationId::try_from(operation)?;
        Ok(operation_view(
            &self.manager.acknowledge(&edition, id, batches)?,
        ))
    }

    /// Re-locate one verified finding against the current text and cache the checked edit. The
    /// token is opaque to the surface; the finding id is repeated only so an apply refusal can
    /// update the row that asked.
    pub fn preview_finding(
        &self,
        book_path: &str,
        chapter: &str,
        report_operation: &str,
        finding_id: &str,
        current_text: &str,
    ) -> Result<AssessmentPreviewView> {
        let edition = edition_folder(book_path)?;
        let chapter = ChapterId::try_from(chapter)?;
        let Some(reading) = self.manager.latest(&edition, chapter)? else {
            bail!("No assessment report is available for this chapter");
        };
        let ReportReading::Applicable(verified) = reading else {
            bail!("The assessment report cannot be interpreted for findings");
        };
        let current_report = verified.report().provenance.operation.to_string();
        if current_report != report_operation {
            return Ok(report_changed_preview(
                finding_id,
                &current_report,
                current_text,
            ));
        }
        let finding = verified
            .findings()
            .iter()
            .map(|finding| finding.finding())
            .find(|finding| finding.id.to_string() == finding_id)
            .context("The assessment finding is not in the current report")?;
        let location = match application::locate(finding, current_text) {
            FindingLocation::ExactlyOnce(located) => application::preview_application(located),
            FindingLocation::Ambiguous => ApplicationPreview::Ambiguous,
            FindingLocation::Absent => ApplicationPreview::Absent,
        };
        Ok(match location {
            ApplicationPreview::Ready(edit) => {
                let preview = edit.preview(current_text)?;
                let token =
                    self.cache_preview(finding_id, &current_report, edition, chapter, edit)?;
                preview_view(
                    finding,
                    "ready",
                    &current_report,
                    Some(token),
                    Some(&preview),
                    current_text,
                )
            }
            ApplicationPreview::NoSuggestion(located) => preview_view(
                finding,
                "no-suggestion",
                &current_report,
                None,
                None,
                current_text,
            )
            .located(located.range(), located.context_matches(), current_text),
            ApplicationPreview::Ambiguous => preview_view(
                finding,
                "ambiguous",
                &current_report,
                None,
                None,
                current_text,
            ),
            ApplicationPreview::Absent => {
                preview_view(finding, "absent", &current_report, None, None, current_text)
            }
        })
    }

    /// Apply the exact edit cached by the preview. The current text may have changed after the
    /// anchor; only the previewed range has to still hold the target. A stale attempt is a no-op;
    /// a save failure is `refused` and leaves the checkpoint returned by the ordinary editor path.
    pub fn apply_finding(
        &self,
        book_path: &str,
        finding_id: &str,
        token: &str,
        expected_revision: &str,
        current_text: &str,
    ) -> Result<AssessmentApplyView> {
        let edition = edition_folder(book_path)?;
        let cached = self.take_preview(token);
        let Some(cached) = cached else {
            return Ok(AssessmentApplyView {
                finding_id: finding_id.to_owned(),
                state: "refused".into(),
                message: Some(
                    "The preview is no longer available; preview the finding again".into(),
                ),
                workspace: None,
            });
        };
        if cached.finding_id != finding_id || cached.edition != edition {
            return Ok(AssessmentApplyView {
                finding_id: finding_id.to_owned(),
                state: "refused".into(),
                message: Some("The preview token belongs to a different finding or edition".into()),
                workspace: None,
            });
        }
        let current_report = self
            .manager
            .latest(&cached.edition, cached.chapter)?
            .and_then(|reading| match reading {
                ReportReading::Applicable(verified) => {
                    Some(verified.report().provenance.operation.to_string())
                }
                ReportReading::Uninterpretable { .. } => None,
            });
        if current_report.as_deref() != Some(cached.report_operation.as_str()) {
            return Ok(AssessmentApplyView {
                finding_id: finding_id.to_owned(),
                state: "report_changed".into(),
                message: None,
                workspace: None,
            });
        }

        let applied = match cached.edit.apply(current_text) {
            Ok(applied) => applied,
            Err(_) => {
                return Ok(AssessmentApplyView {
                    finding_id: finding_id.to_owned(),
                    state: "stale".into(),
                    message: None,
                    workspace: None,
                });
            }
        };

        let request = EditorWriteRequest {
            edition_id: cached.edition_id,
            expected_revision: EditorialToken::parse_str(expected_revision)?,
            edit: Some(EditorChapterInput {
                id: cached.chapter,
                text: applied.into_text(),
            }),
            intent: EditorWriteIntent::Save,
        };
        match editorial_commands::settle(&self.sessions, request) {
            Ok(result) => Ok(AssessmentApplyView {
                finding_id: finding_id.to_owned(),
                state: if result.operation_error.is_some() {
                    "refused".into()
                } else {
                    "applied".into()
                },
                message: result.operation_error,
                workspace: Some(result.workspace),
            }),
            Err(error) => Ok(AssessmentApplyView {
                finding_id: finding_id.to_owned(),
                state: "refused".into(),
                message: Some(format!("{error:#}")),
                workspace: None,
            }),
        }
    }

    fn compose(&self, connection: Option<&str>) -> Result<ProviderConfig> {
        self.connections.compose_for(
            connection,
            |settings| settings.roles.assessor,
            "Choose an assessor connection before assessing",
        )
    }

    fn cache_preview(
        &self,
        finding_id: &str,
        report_operation: &str,
        edition: PathBuf,
        chapter: ChapterId,
        edit: ApplicableEdit,
    ) -> Result<String> {
        let manifest =
            TranslationStore::load_edition(&edition)?.context("Edition manifest is missing")?;
        let id = Uuid::new_v4().to_string();
        let mut previews = self
            .previews
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if previews.len() >= PREVIEW_CACHE_LIMIT {
            previews.clear();
        }
        previews.insert(
            id.clone(),
            CachedPreview {
                finding_id: finding_id.to_owned(),
                report_operation: report_operation.to_owned(),
                edition,
                edition_id: manifest.edition_id,
                chapter,
                edit,
            },
        );
        Ok(id)
    }

    fn take_preview(&self, token: &str) -> Option<CachedPreview> {
        self.previews
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(token)
    }
}

fn operation_view(operation: &ChapterOperation) -> AssessmentOperationView {
    AssessmentOperationView {
        id: operation.id.to_string(),
        chapter: operation.chapter.to_string(),
        attempt: operation.attempt,
        status: crate::translation_generation::status_label(operation.status).into(),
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

fn report_view(
    report: &AssessmentReport,
    findings: &[Finding],
    current_text: &str,
    stale: &AssessmentStaleness,
) -> AssessmentReportView {
    let snapshot = SnapshotId::for_text(current_text);
    let (coverage, missing_batches) = match &report.coverage {
        Coverage::Complete => ("complete".to_owned(), Vec::new()),
        Coverage::Partial { batches } => ("partial".to_owned(), batches.clone()),
    };
    AssessmentReportView {
        operation: report.provenance.operation.to_string(),
        provider: report.provenance.model.provider.clone(),
        model: report.provenance.model.model.clone(),
        created_at: report.provenance.created_at.to_rfc3339(),
        coverage,
        missing_batches,
        output_limited_batches: report.output_limited_batches().to_vec(),
        rejected_finding_count: report.rejected_finding_count(),
        verdict: report.verdict.map(verdict_label).map(str::to_owned),
        planned_batches: report.planned_batches,
        stale: stale.is_stale(),
        changed_facts: stale
            .changed()
            .iter()
            .map(|fact| changed_fact_label(*fact).to_owned())
            .collect(),
        findings: findings
            .iter()
            .map(|finding| finding_view(finding, current_text, &snapshot))
            .collect(),
    }
}

fn finding_view(
    finding: &Finding,
    current_text: &str,
    snapshot: &SnapshotId,
) -> AssessmentFindingView {
    let mut view = AssessmentFindingView {
        id: finding.id.to_string(),
        batch: finding.batch,
        category: category_label(finding.category).into(),
        severity: severity_label(finding.severity).into(),
        rationale: finding.rationale.clone(),
        suggestion: finding.suggestion.clone(),
        applicability: "absent".into(),
        target: Some(finding.anchor.target.clone()),
        range_start: None,
        range_end: None,
        navigation_start: None,
        navigation_end: None,
        context_matches: None,
        snapshot_id: snapshot.as_str().to_owned(),
    };
    match application::locate(finding, current_text) {
        FindingLocation::ExactlyOnce(located) => {
            view.applicability = if finding.suggestion.is_some() {
                "ready".into()
            } else {
                "no-suggestion".into()
            };
            let range = located.range();
            let (start, end) = navigation_range(current_text, &range);
            view.range_start = u32::try_from(range.start).ok();
            view.range_end = u32::try_from(range.end).ok();
            view.navigation_start = start;
            view.navigation_end = end;
            view.context_matches = Some(located.context_matches());
        }
        FindingLocation::Ambiguous => view.applicability = "ambiguous".into(),
        FindingLocation::Absent => view.applicability = "absent".into(),
    }
    view
}

fn report_changed_preview(
    finding_id: &str,
    report_operation: &str,
    current_text: &str,
) -> AssessmentPreviewView {
    AssessmentPreviewView {
        finding_id: finding_id.to_owned(),
        state: "report_changed".into(),
        report_operation: report_operation.to_owned(),
        token: None,
        target: None,
        replacement: None,
        range_start: None,
        range_end: None,
        navigation_start: None,
        navigation_end: None,
        context_matches: None,
        before: None,
        after: None,
        snapshot_id: SnapshotId::for_text(current_text).as_str().to_owned(),
    }
}

fn preview_view(
    finding: &Finding,
    state: &str,
    report_operation: &str,
    token: Option<String>,
    preview: Option<&application::EditPreview>,
    current_text: &str,
) -> AssessmentPreviewView {
    let range = preview.map(|preview| preview.range.clone());
    let (navigation_start, navigation_end) = match &range {
        Some(range) => navigation_range(current_text, range),
        None => (None, None),
    };
    AssessmentPreviewView {
        finding_id: finding.id.to_string(),
        state: state.to_owned(),
        report_operation: report_operation.to_owned(),
        token,
        target: Some(finding.anchor.target.clone()),
        replacement: finding.suggestion.clone(),
        range_start: range
            .as_ref()
            .and_then(|range| u32::try_from(range.start).ok()),
        range_end: range
            .as_ref()
            .and_then(|range| u32::try_from(range.end).ok()),
        navigation_start,
        navigation_end,
        context_matches: preview.map(|preview| preview.context_matches),
        before: preview.map(|preview| preview.before.clone()),
        after: preview.map(|preview| preview.after.clone()),
        snapshot_id: SnapshotId::for_text(current_text).as_str().to_owned(),
    }
}

impl AssessmentPreviewView {
    fn located(
        mut self,
        range: std::ops::Range<usize>,
        context_matches: bool,
        current_text: &str,
    ) -> Self {
        let (start, end) = navigation_range(current_text, &range);
        self.range_start = u32::try_from(range.start).ok();
        self.range_end = u32::try_from(range.end).ok();
        self.navigation_start = start;
        self.navigation_end = end;
        self.context_matches = Some(context_matches);
        self
    }
}

pub(crate) fn navigation_range(
    text: &str,
    range: &std::ops::Range<usize>,
) -> (Option<u32>, Option<u32>) {
    if !text.is_char_boundary(range.start) || !text.is_char_boundary(range.end) {
        return (None, None);
    }
    let start = text[..range.start].encode_utf16().count();
    let end = text[..range.end].encode_utf16().count();
    (u32::try_from(start).ok(), u32::try_from(end).ok())
}

fn uninterpretable_label(reason: &Uninterpretable) -> String {
    match reason {
        Uninterpretable::MissingOperation => "missing_operation",
        Uninterpretable::MissingSnapshot => "missing_snapshot",
        Uninterpretable::WrongText => "wrong_text",
        Uninterpretable::InvalidReport => "invalid_report",
        Uninterpretable::PartitionDiverged => "partition_diverged",
        Uninterpretable::PairDiverged => "pair_diverged",
        Uninterpretable::AnchorUnverifiable { .. } => "anchor_unverifiable",
    }
    .into()
}

fn verdict_label(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Acceptable => "acceptable",
        Verdict::NeedsAttention => "needs_attention",
        Verdict::SeriousIssues => "serious_issues",
    }
}

fn category_label(
    category: iriebook::engines::translation::assessment::FindingCategory,
) -> &'static str {
    use iriebook::engines::translation::assessment::FindingCategory::*;
    match category {
        Meaning => "meaning",
        Omission => "omission",
        Addition => "addition",
        Voice => "voice",
        Terminology => "terminology",
        Phrasing => "phrasing",
    }
}

fn severity_label(severity: iriebook::engines::translation::assessment::Severity) -> &'static str {
    use iriebook::engines::translation::assessment::Severity::*;
    match severity {
        Minor => "minor",
        Major => "major",
        Critical => "critical",
    }
}

fn changed_fact_label(fact: ChangedAssessmentFact) -> &'static str {
    match fact {
        ChangedAssessmentFact::ChapterSource => "chapter_source",
        ChangedAssessmentFact::Translation => "translation",
        ChangedAssessmentFact::Instructions => "instructions",
        ChangedAssessmentFact::Knowledge => "knowledge",
    }
}

fn outcome_view(outcome: AssessmentOutcome) -> Result<AssessmentOutcomeView> {
    let (state, operation) = match outcome {
        AssessmentOutcome::Completed { operation, .. } => ("completed", operation),
        AssessmentOutcome::AlreadyFinished { operation, .. } => ("already_finished", operation),
        AssessmentOutcome::Incomplete(operation) => ("incomplete", operation),
        AssessmentOutcome::Cancelled(operation) => ("cancelled", operation),
        AssessmentOutcome::NeedsAcknowledgement { operation, .. } => {
            ("needs_acknowledgement", operation)
        }
        AssessmentOutcome::InputsChanged(operation) => ("inputs_changed", operation),
        AssessmentOutcome::SegmentationChanged(operation) => ("segmentation_changed", operation),
        AssessmentOutcome::KnowledgeSelectionChanged(operation) => {
            ("knowledge_selection_changed", operation)
        }
    };
    Ok(AssessmentOutcomeView {
        state: state.into(),
        operation: operation_view(&operation),
    })
}
