//! Application service identity, preview policy, lifecycle and lookup.

use crate::{
    edition_lineage::edition_folder,
    editorial_sessions::EditorialSessions,
    translation_generation::{GenerationOperationView, TranslationGenerationService, kind_label},
};
use anyhow::{Context, Result, ensure};
use iriebook::{
    engines::translation::auto_targeting::{
        AutoChapterAction, AutoChapterFact, AutoOperationState, chapter_action,
    },
    utilities::{editorial::AcceptanceState, translation_chapters::ChapterId},
};
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use uuid::Uuid;

use super::types::*;

/// One preview candidate, with the manuscript/metadata differences already resolved.
struct PreviewTarget<'a> {
    id: ChapterId,
    heading: Option<String>,
    position: u32,
    retired: bool,
    source: &'a str,
    working: &'a str,
    acceptance: AcceptanceState,
    /// True when `working` is still the metadata source projection, not a human draft.
    source_projection: bool,
}

/// Core-owned policy for one auto-translation intent. Preview, start and the chapter loop
/// all read these resolved decisions; presentation never supplies them.
#[derive(Debug, Clone)]
pub(super) struct AutoTranslationPolicy {
    pub(super) chapter: Option<String>,
    pub(super) include_existing: bool,
    pub(super) accept: bool,
    /// A book-wide run reuses completed/resumable attempts for crash-safe progress. A
    /// single-chapter draft is a fresh request against the current translator role.
    pub(super) reuse_attempts: bool,
}

pub(super) fn resolve_intent(intent: &AutoTranslationIntent) -> AutoTranslationPolicy {
    match intent {
        AutoTranslationIntent::TranslateRemaining { include_existing } => AutoTranslationPolicy {
            chapter: None,
            include_existing: *include_existing,
            accept: true,
            reuse_attempts: true,
        },
        AutoTranslationIntent::DraftChapter { chapter } => AutoTranslationPolicy {
            chapter: Some(chapter.clone()),
            include_existing: true,
            accept: false,
            reuse_attempts: false,
        },
    }
}

pub(super) struct AutoRun {
    pub(super) run_id: String,
    pub(super) book_path: String,
    started_at: Instant,
    pub(super) cancel: AtomicBool,
    current_operation: Mutex<Option<String>>,
    latest: Mutex<AutoTranslationProgressView>,
}

impl AutoRun {
    pub(super) fn store(&self, view: AutoTranslationProgressView) {
        if let Ok(mut latest) = self.latest.lock() {
            *latest = view;
        }
    }

    pub(super) fn latest(&self) -> Option<AutoTranslationProgressView> {
        self.latest.lock().ok().map(|latest| latest.clone())
    }

    pub(super) fn is_active(&self) -> bool {
        self.latest().is_some_and(|view| view.state == "running")
    }

    pub(super) fn set_operation(&self, operation: Option<String>) {
        if let Ok(mut current) = self.current_operation.lock() {
            *current = operation;
        }
    }

    pub(super) fn operation(&self) -> Option<String> {
        self.current_operation
            .lock()
            .ok()
            .and_then(|current| current.clone())
    }
}

/// One application-level runner per edition. The registry is a live handle only; it never
/// substitutes for the durable operation or editorial records.
pub struct TranslationAutoService {
    pub(super) generation: Arc<TranslationGenerationService>,
    pub(super) sessions: Arc<EditorialSessions>,
    runs: Mutex<Vec<Arc<AutoRun>>>,
}

pub(super) enum ApplyOutcome {
    /// The bridge saved the generated text. `accepted` is false when acceptance was not
    /// requested, or when the target was metadata (whose acceptance is always a person).
    Applied {
        accepted: bool,
        message: Option<String>,
    },
    AlreadyCurrent,
}

impl TranslationAutoService {
    pub fn new(
        generation: Arc<TranslationGenerationService>,
        sessions: Arc<EditorialSessions>,
    ) -> Self {
        Self {
            generation,
            sessions,
            runs: Mutex::new(Vec::new()),
        }
    }

    /// Read the edition and its attempts without changing anything. This opens the shared
    /// editor session if needed, so the counts and the run see the same checkpoint.
    pub fn preview(&self, request: &AutoTranslationRequest) -> Result<AutoTranslationPreviewView> {
        let book_path = request.book_path.as_str();
        let library_path = request.library_path.as_str();
        let policy = resolve_intent(&request.intent);
        self.ensure_active_library(library_path)?;
        let edition = edition_folder(book_path)?;
        let session = self.sessions.open(&edition)?;
        let edition_id = session.saved.state.edition_id;
        let operations = self.generation.operations(book_path)?;
        let (provider, model, connection_error) = self.translator_facts();

        // One neutral target list; manuscript and metadata differ only in the facts below.
        let mut targets = Vec::new();
        for (index, text) in session.saved.chapters.iter().enumerate() {
            if policy
                .chapter
                .as_deref()
                .is_some_and(|scope| scope != text.id.to_string())
            {
                continue;
            }
            let record = session
                .saved
                .state
                .chapters
                .iter()
                .find(|record| record.id == text.id)
                .context("Chapter is present in the workspace but missing from its state")?;
            targets.push(PreviewTarget {
                id: text.id,
                heading: record.heading.clone(),
                position: index as u32 + 1,
                retired: record.retired,
                source: text.source.as_str(),
                working: text.working.as_str(),
                acceptance: record.acceptance_state(),
                source_projection: false,
            });
        }
        // The metadata chapter carries reader-facing values outside the manuscript and is
        // appended after manuscript work so a metadata failure cannot block chapters.
        if let (Some(record), Some(text)) = (
            session.saved.state.metadata.as_ref(),
            session.saved.metadata.as_ref(),
        ) {
            let id = record.id.to_string();
            if policy
                .chapter
                .as_deref()
                .is_none_or(|scope| scope == id.as_str())
            {
                targets.push(PreviewTarget {
                    id: record.id,
                    heading: Some("Metadata".to_owned()),
                    position: targets.len() as u32 + 1,
                    retired: false,
                    source: text.source.as_str(),
                    working: text.working.as_str(),
                    acceptance: record.acceptance_state(),
                    source_projection: metadata_is_untranslated(&text.source, &text.working),
                });
            }
        }

        let mut chapters = Vec::with_capacity(targets.len());
        let mut accepted_current = 0u32;
        let mut retired = 0u32;
        let mut empty = 0u32;
        let mut skipped_existing = 0u32;
        let mut blocked = 0u32;
        let mut reusable_completed = 0u32;
        let mut resumable = 0u32;
        let mut needs_plan = 0u32;
        let mut candidates = 0u32;

        for target in targets {
            let id = target.id.to_string();
            let operation = latest_operation(&operations, &id);
            let current = !target.retired
                && target.acceptance != AcceptanceState::Current
                && !matches!(
                    operation.map(|operation| operation.status.as_str()),
                    Some("superseded")
                );
            let lock_active = self
                .sessions
                .generation_locks()
                .is_generating(edition_id, target.id);
            let (operation_state, completed_matches_text, detail) = if policy.reuse_attempts {
                if current && lock_active {
                    (
                        AutoOperationState::Blocked,
                        false,
                        Some("A generation run is already active for this chapter.".to_owned()),
                    )
                } else if current {
                    self.classify_operation(book_path, operation, target.working)?
                } else {
                    (AutoOperationState::None, false, None)
                }
            } else if lock_active {
                (
                    AutoOperationState::Blocked,
                    false,
                    Some("A generation run is already active for this chapter.".to_owned()),
                )
            } else if operation.is_some_and(|operation| !operation.unknown_batches.is_empty()) {
                // A fresh draft ignores cached completed/resumable state, but an unknown
                // provider outcome still needs acknowledgement before anything may supersede it.
                let unknown = operation
                    .map(|operation| operation.unknown_batches.as_slice())
                    .unwrap_or_default();
                (
                    AutoOperationState::Blocked,
                    false,
                    Some(format!(
                        "Batches {} have an unknown provider outcome and need acknowledgement.",
                        join_indices(unknown)
                    )),
                )
            } else {
                (AutoOperationState::None, false, None)
            };
            let fact = AutoChapterFact {
                retired: target.retired,
                acceptance: target.acceptance,
                source_empty: target.source.trim().is_empty(),
                has_text: !target.working.trim().is_empty() && !target.source_projection,
                completed_matches_text,
                operation: operation_state,
            };
            let action = chapter_action(
                &fact,
                policy.include_existing,
                policy.chapter.as_deref() == Some(id.as_str()),
                policy.reuse_attempts,
            );
            let action_label = action.label();
            match action {
                AutoChapterAction::SkipCurrent => accepted_current += 1,
                AutoChapterAction::SkipRetired => retired += 1,
                AutoChapterAction::SkipEmpty => empty += 1,
                AutoChapterAction::SkipExisting => skipped_existing += 1,
                AutoChapterAction::AcceptCompleted | AutoChapterAction::ApplyCompleted => {
                    reusable_completed += 1;
                    candidates += 1;
                }
                AutoChapterAction::Resume => {
                    resumable += 1;
                    candidates += 1;
                }
                AutoChapterAction::Plan => {
                    needs_plan += 1;
                    candidates += 1;
                }
                AutoChapterAction::Blocked => {
                    blocked += 1;
                    candidates += 1;
                }
            }
            chapters.push(AutoTranslationChapterView {
                id,
                heading: target.heading,
                position: target.position,
                action: action_label.into(),
                acceptance: acceptance_label(target.acceptance).into(),
                has_text: fact.has_text,
                source_empty: fact.source_empty,
                operation: operation.map(|operation| operation.id.clone()),
                operation_status: operation.map(|operation| operation.status.clone()),
                detail: detail.or_else(|| action_detail(action).map(str::to_owned)),
            });
        }

        let dirty = session.checkpoint.is_dirty();
        let active_review = session.review.is_some();
        let requires_reconnect = session.requires_reconnect;
        let other_run_active = self.runs.lock().ok().is_some_and(|runs| {
            runs.iter()
                .any(|run| run.is_active() && run.book_path != book_path)
        });
        let (block_code, block_reason) = if requires_reconnect {
            (
                Some("reconnect".to_owned()),
                Some("Reconnect the editor before auto-translating.".to_owned()),
            )
        } else if dirty {
            (
                Some("dirty".to_owned()),
                Some("Save or discard unsaved editor input before auto-translating.".to_owned()),
            )
        } else if active_review {
            (
                Some("review".to_owned()),
                Some("Resolve the active Refresh review before auto-translating.".to_owned()),
            )
        } else if candidates == 0 {
            (
                Some("nothing".to_owned()),
                Some("There are no chapters left for this run.".to_owned()),
            )
        } else if session.source_matches_at_last_refresh == Some(false)
            || session
                .saved
                .chapters
                .iter()
                .any(|chapter| !chapter.retired && chapter.observed_source_differs)
        {
            (
                Some("source".to_owned()),
                Some("Refresh and reconcile the source before auto-translating.".to_owned()),
            )
        } else if other_run_active {
            (
                Some("active".to_owned()),
                Some("Another auto translation run is already in progress.".to_owned()),
            )
        } else if connection_error.is_some() {
            (
                Some("connection".to_owned()),
                Some("Choose a working translator connection before auto-translating.".to_owned()),
            )
        } else if reusable_completed + resumable + needs_plan == 0 {
            (
                Some("blocked".to_owned()),
                Some("Every remaining chapter is blocked by an unresolved attempt.".to_owned()),
            )
        } else {
            (None, None)
        };

        Ok(AutoTranslationPreviewView {
            total_chapters: chapters.len() as u32,
            candidates,
            accepted_current,
            retired,
            empty,
            skipped_existing,
            blocked,
            reusable_completed,
            resumable,
            needs_plan,
            dirty,
            active_review,
            requires_reconnect,
            provider,
            model,
            connection_error,
            can_start: block_code.is_none(),
            block_code,
            block_reason,
            chapters,
        })
    }

    /// Start a detached book-wide run. The caller supplies only sinks; the service owns the
    /// sequence, cancellation, and durable reads.
    pub fn start(
        self: &Arc<Self>,
        request: AutoTranslationRequest,
        progress: AutoProgressSink,
        finish: AutoFinishSink,
    ) -> Result<String> {
        let preview = self.preview(&request)?;
        ensure!(
            preview.can_start,
            preview
                .block_reason
                .clone()
                .unwrap_or_else(|| "Auto translation cannot start".into())
        );
        let connection = self.translator_connection()?;
        let run_id = Uuid::new_v4().to_string();
        let initial = AutoTranslationProgressView {
            run_id: run_id.clone(),
            book_path: request.book_path.clone(),
            state: "running".into(),
            stage: "preparing".into(),
            chapter: None,
            heading: None,
            chapter_index: 0,
            total_candidates: preview.candidates,
            processed: 0,
            accepted: 0,
            skipped: 0,
            failed: 0,
            total_batches: 0,
            completed_batches: 0,
            operation: None,
            message: None,
        };
        let run = Arc::new(AutoRun {
            run_id: run_id.clone(),
            book_path: request.book_path.clone(),
            started_at: Instant::now(),
            cancel: AtomicBool::new(false),
            current_operation: Mutex::new(None),
            latest: Mutex::new(initial.clone()),
        });
        self.register(run.clone())?;
        run.store(initial.clone());
        progress(initial);

        let service = Arc::clone(self);
        let task_run = Arc::clone(&run);
        let finish_run = Arc::clone(&run);
        let handle = crate::run_progress::spawn_detached(
            "Auto translation must be started from an async host context",
            async move {
                service
                    .drive(request, task_run, preview, connection, progress)
                    .await
            },
            Box::new(move |result: Result<AutoTranslationOutcomeView, String>| {
                let state = match &result {
                    Ok(outcome) => outcome.state.clone(),
                    Err(_) => "failed".to_owned(),
                };
                if let Ok(mut latest) = finish_run.latest.lock() {
                    latest.state = state;
                }
                finish(result);
            }),
        );
        if let Err(error) = handle {
            self.remove(&run_id);
            return Err(error);
        }
        Ok(run_id)
    }

    /// Stop after the current durable write or provider call. The current attempt is signalled
    /// through the generation service; no partial assembled text is applied.
    pub fn cancel(&self, book_path: &str, run_id: &str) -> Result<()> {
        let run = self.find(book_path, run_id)?;
        ensure!(
            run.is_active(),
            "This auto translation run has already finished"
        );
        run.cancel.store(true, Ordering::Release);
        if let Some(operation) = run.operation() {
            // Cancellation is best-effort at the provider boundary. The durable record is the
            // authority; a failed signal must not hide the user's stop request.
            let _ = self.generation.cancel(book_path, &operation);
        }
        Ok(())
    }

    pub fn status(&self, book_path: &str) -> Option<AutoTranslationProgressView> {
        let runs = self.runs.lock().ok()?;
        runs.iter()
            .filter(|run| run.book_path == book_path)
            .max_by_key(|run| run.started_at)
            .and_then(|run| run.latest())
    }

    fn classify_operation(
        &self,
        book_path: &str,
        operation: Option<&GenerationOperationView>,
        current_text: &str,
    ) -> Result<(AutoOperationState, bool, Option<String>)> {
        let Some(operation) = operation else {
            return Ok((AutoOperationState::None, false, None));
        };
        if !operation.unknown_batches.is_empty() {
            return Ok((
                AutoOperationState::Blocked,
                false,
                Some(format!(
                    "Batches {} have an unknown provider outcome and need acknowledgement.",
                    join_indices(&operation.unknown_batches)
                )),
            ));
        }
        if !operation.rejected_batches.is_empty() {
            return Ok((
                AutoOperationState::Blocked,
                false,
                Some(format!(
                    "Batches {} were rejected structurally; start a new attempt manually.",
                    join_indices(&operation.rejected_batches)
                )),
            ));
        }
        if operation.status == "completed" {
            if operation.completed_batches != operation.total_batches {
                return Ok((
                    AutoOperationState::Blocked,
                    false,
                    Some("The attempt is marked complete but some outputs are missing.".into()),
                ));
            }
            let assembled = match self.generation.assembled(book_path, &operation.id) {
                Ok(assembled) => assembled,
                Err(error) => {
                    return Ok((
                        AutoOperationState::Blocked,
                        false,
                        Some(format!("The attempt cannot be assembled: {error:#}")),
                    ));
                }
            };
            if !assembled.complete {
                return Ok((
                    AutoOperationState::Blocked,
                    false,
                    Some("The attempt cannot be assembled into a chapter.".into()),
                ));
            }
            return Ok((
                AutoOperationState::Completed,
                normalize(&assembled.text) == normalize(current_text),
                None,
            ));
        }
        if operation.status == "superseded" {
            return Ok((AutoOperationState::None, false, None));
        }
        Ok((AutoOperationState::Resumable, false, None))
    }

    fn translator_facts(&self) -> (Option<String>, Option<String>, Option<String>) {
        match self.generation.translator_config() {
            Ok(config) => (
                Some(kind_label(config.kind).to_owned()),
                Some(config.model),
                None,
            ),
            Err(error) => (None, None, Some(format!("{error:#}"))),
        }
    }

    fn translator_connection(&self) -> Result<String> {
        let settings = self.generation.connections().load()?;
        settings
            .roles
            .translator
            .map(|id| id.to_string())
            .context("Choose a translator connection before auto-translating")
    }

    fn ensure_active_library(&self, library_path: &str) -> Result<()> {
        let active = self
            .sessions
            .library()
            .canonicalize()
            .context("The active library path is unavailable")?;
        let requested = Path::new(library_path)
            .canonicalize()
            .context("The requested library path is unavailable")?;
        ensure!(
            active == requested,
            "Auto translation must run in the active library"
        );
        Ok(())
    }

    fn register(&self, run: Arc<AutoRun>) -> Result<()> {
        let mut runs = self
            .runs
            .lock()
            .map_err(|_| anyhow::anyhow!("Auto translation run registry is unavailable"))?;
        ensure!(
            !runs.iter().any(|existing| existing.is_active()),
            "An auto translation run is already active"
        );
        runs.retain(|existing| existing.book_path != run.book_path || existing.is_active());
        runs.push(run);
        Ok(())
    }

    fn remove(&self, run_id: &str) {
        if let Ok(mut runs) = self.runs.lock() {
            runs.retain(|run| run.run_id != run_id);
        }
    }

    fn find(&self, book_path: &str, run_id: &str) -> Result<Arc<AutoRun>> {
        self.runs
            .lock()
            .map_err(|_| anyhow::anyhow!("Auto translation run registry is unavailable"))?
            .iter()
            .find(|run| run.run_id == run_id && run.book_path == book_path)
            .cloned()
            .context("Auto translation run not found")
    }
}

fn latest_operation<'a>(
    operations: &'a [GenerationOperationView],
    chapter: &str,
) -> Option<&'a GenerationOperationView> {
    operations
        .iter()
        .find(|operation| operation.chapter == chapter && operation.status != "superseded")
}

fn acceptance_label(state: AcceptanceState) -> &'static str {
    match state {
        AcceptanceState::NotAccepted => "not_accepted",
        AcceptanceState::Current => "current",
        AcceptanceState::Edited => "edited",
    }
}

fn action_detail(action: AutoChapterAction) -> Option<&'static str> {
    match action {
        AutoChapterAction::SkipExisting => {
            Some("Existing or edited chapter text is preserved by default.")
        }
        AutoChapterAction::SkipEmpty => Some("The source chapter has no text."),
        _ => None,
    }
}

pub(super) fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").trim_end().to_owned()
}

/// The metadata chapter starts life as a projection of the source files. That copy is not a
/// human draft, so auto-translation may replace it without the include-existing opt-in.
pub(super) fn metadata_is_untranslated(source: &str, working: &str) -> bool {
    normalize(source) == normalize(working)
}

fn join_indices(indices: &[u32]) -> String {
    indices
        .iter()
        .map(|index| (index + 1).to_string())
        .collect::<Vec<_>>()
        .join(", ")
}
