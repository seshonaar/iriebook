//! The book-wide chapter loop and its progress projection.

use crate::{
    edition_lineage::edition_folder,
    translation_generation::{
        GenerationOperationView, GenerationOutcomeView, GenerationStartRequest,
    },
};
use anyhow::{Context, Result, bail, ensure};
use iriebook::{utilities::editorial::AcceptanceState, utilities::translation_chapters::ChapterId};
use std::sync::{Arc, atomic::Ordering};

use super::{
    service::{ApplyOutcome, AutoRun, TranslationAutoService},
    types::*,
};

enum ChapterStep {
    Accepted(AutoTranslationChapterResultView),
    /// Draft saved without acceptance, with its "before" version recorded for knowledge review.
    Applied(AutoTranslationChapterResultView),
    Skipped(AutoTranslationChapterResultView),
}

enum PlanDecision {
    Operation(String),
    Skipped(String),
}

impl TranslationAutoService {
    pub(super) async fn drive(
        self: Arc<Self>,
        request: AutoTranslationStartRequest,
        run: Arc<AutoRun>,
        preview: AutoTranslationPreviewView,
        connection: String,
        progress: AutoProgressSink,
    ) -> Result<AutoTranslationOutcomeView> {
        let order: Vec<AutoTranslationChapterView> = preview
            .chapters
            .iter()
            .filter(|chapter| chapter.action == "blocked" || is_candidate_label(&chapter.action))
            .cloned()
            .collect();
        let total = order.len() as u32;
        let mut accepted = Vec::new();
        let mut skipped = Vec::new();
        let mut accepted_count = 0u32;
        let mut skipped_count = 0u32;

        for (offset, chapter) in order.into_iter().enumerate() {
            if run.cancel.load(Ordering::Acquire) {
                let outcome = terminal_outcome(
                    &run,
                    "cancelled",
                    total,
                    std::mem::take(&mut accepted),
                    std::mem::take(&mut skipped),
                    None,
                    None,
                );
                publish_terminal(
                    &run,
                    &progress,
                    &outcome,
                    "done",
                    Some(&chapter),
                    offset as u32 + 1,
                    total,
                    accepted_count,
                    skipped_count,
                    0,
                    Some("Stopped by operator.".into()),
                );
                return Ok(outcome);
            }
            let index = offset as u32 + 1;
            publish(
                &run,
                &progress,
                make_progress(
                    &run,
                    "running",
                    if chapter.action == "plan" {
                        "planning"
                    } else {
                        "preparing"
                    },
                    Some(&chapter),
                    index,
                    total,
                    accepted_count,
                    skipped_count,
                    0,
                    0,
                    0,
                    chapter.operation.clone(),
                    None,
                ),
            );

            if chapter.action == "blocked" {
                let message = chapter.detail.clone().unwrap_or_else(|| {
                    "This chapter has an unresolved generation outcome.".to_owned()
                });
                let failed = AutoTranslationChapterResultView {
                    chapter: chapter.id.clone(),
                    heading: chapter.heading.clone(),
                    state: "failed".into(),
                    message: Some(message.clone()),
                };
                let outcome = terminal_outcome(
                    &run,
                    "failed",
                    total,
                    std::mem::take(&mut accepted),
                    std::mem::take(&mut skipped),
                    Some(failed),
                    Some(message.clone()),
                );
                publish_terminal(
                    &run,
                    &progress,
                    &outcome,
                    "failed",
                    Some(&chapter),
                    index,
                    total,
                    accepted_count,
                    skipped_count,
                    1,
                    Some(message),
                );
                return Ok(outcome);
            }

            match self
                .run_chapter(
                    &request,
                    &run,
                    &progress,
                    &chapter,
                    &connection,
                    index,
                    total,
                    accepted_count,
                    skipped_count,
                )
                .await
            {
                Ok(ChapterStep::Accepted(result)) => {
                    accepted_count += 1;
                    accepted.push(result);
                    publish(
                        &run,
                        &progress,
                        make_progress(
                            &run,
                            "running",
                            "accepted",
                            Some(&chapter),
                            index,
                            total,
                            accepted_count,
                            skipped_count,
                            0,
                            0,
                            0,
                            chapter.operation.clone(),
                            None,
                        ),
                    );
                }
                Ok(ChapterStep::Applied(result)) => {
                    accepted_count += 1;
                    accepted.push(result);
                    publish(
                        &run,
                        &progress,
                        make_progress(
                            &run,
                            "running",
                            "applied",
                            Some(&chapter),
                            index,
                            total,
                            accepted_count,
                            skipped_count,
                            0,
                            0,
                            0,
                            chapter.operation.clone(),
                            None,
                        ),
                    );
                }
                Ok(ChapterStep::Skipped(result)) => {
                    skipped_count += 1;
                    skipped.push(result);
                    publish(
                        &run,
                        &progress,
                        make_progress(
                            &run,
                            "running",
                            "skipped",
                            Some(&chapter),
                            index,
                            total,
                            accepted_count,
                            skipped_count,
                            0,
                            0,
                            0,
                            chapter.operation.clone(),
                            None,
                        ),
                    );
                }
                Err(error) => {
                    if run.cancel.load(Ordering::Acquire) {
                        let outcome = terminal_outcome(
                            &run,
                            "cancelled",
                            total,
                            std::mem::take(&mut accepted),
                            std::mem::take(&mut skipped),
                            None,
                            None,
                        );
                        publish_terminal(
                            &run,
                            &progress,
                            &outcome,
                            "done",
                            Some(&chapter),
                            index,
                            total,
                            accepted_count,
                            skipped_count,
                            0,
                            Some("Stopped by operator.".into()),
                        );
                        return Ok(outcome);
                    }
                    let message = format!("{error:#}");
                    let failed = AutoTranslationChapterResultView {
                        chapter: chapter.id.clone(),
                        heading: chapter.heading.clone(),
                        state: "failed".into(),
                        message: Some(message.clone()),
                    };
                    let outcome = terminal_outcome(
                        &run,
                        "failed",
                        total,
                        std::mem::take(&mut accepted),
                        std::mem::take(&mut skipped),
                        Some(failed),
                        Some(message.clone()),
                    );
                    publish_terminal(
                        &run,
                        &progress,
                        &outcome,
                        "failed",
                        Some(&chapter),
                        index,
                        total,
                        accepted_count,
                        skipped_count,
                        1,
                        Some(message),
                    );
                    return Ok(outcome);
                }
            }
        }

        let outcome = terminal_outcome(
            &run,
            "completed",
            total,
            std::mem::take(&mut accepted),
            std::mem::take(&mut skipped),
            None,
            None,
        );
        publish_terminal(
            &run,
            &progress,
            &outcome,
            "done",
            None,
            total,
            total,
            accepted_count,
            skipped_count,
            0,
            None,
        );
        Ok(outcome)
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_chapter(
        &self,
        request: &AutoTranslationStartRequest,
        run: &Arc<AutoRun>,
        progress: &AutoProgressSink,
        chapter: &AutoTranslationChapterView,
        connection: &str,
        index: u32,
        total: u32,
        accepted_count: u32,
        skipped_count: u32,
    ) -> Result<ChapterStep> {
        let edition = edition_folder(&request.book_path)?;
        let session = self.sessions.open(&edition)?;
        ensure!(
            !session.requires_reconnect,
            "Reconnect the editor before auto-translating"
        );
        ensure!(
            session.review.is_none(),
            "Resolve the active Refresh review before auto-translating"
        );
        ensure!(
            !session.checkpoint.is_dirty(),
            "The editor has unsaved input; auto translation refused to overwrite it"
        );
        ensure!(
            session.source_matches_at_last_refresh != Some(false),
            "The source changed since the last refresh; refresh before auto-translating"
        );
        let id = ChapterId::try_from(chapter.id.as_str())?;
        ensure!(
            !self
                .sessions
                .generation_locks()
                .is_generating(session.saved.state.edition_id, id),
            "A generation run is already active for this chapter"
        );
        let metadata = session
            .saved
            .state
            .metadata
            .as_ref()
            .filter(|record| record.id == id);
        let (acceptance, retired, observed_source_differs, working) = if let Some(record) = metadata
        {
            let text = session
                .saved
                .metadata
                .as_ref()
                .context("Metadata text is unavailable")?;
            (
                record.acceptance_state(),
                false,
                false,
                text.working.clone(),
            )
        } else {
            let record = session
                .saved
                .state
                .chapters
                .iter()
                .find(|record| record.id == id)
                .context("Chapter does not belong to this edition")?;
            let text = session
                .saved
                .chapters
                .iter()
                .find(|text| text.id == id)
                .context("Chapter text is unavailable")?;
            (
                record.acceptance_state(),
                record.retired,
                text.observed_source_differs,
                text.working.clone(),
            )
        };
        ensure!(!retired, "That chapter is retired");
        ensure!(
            !observed_source_differs,
            "The chapter source has an unresolved observation; reconcile it before auto-translating"
        );
        // A fresh metadata chapter starts with working == source: the projection is not a
        // human draft, so a book-wide run may replace it without the include-existing opt-in.
        let untranslated_metadata = metadata.is_some_and(|record| {
            session
                .saved
                .metadata
                .as_ref()
                .is_some_and(|text| text.id == record.id && text.working == text.source)
        });
        let has_existing_text = !working.trim().is_empty() && !untranslated_metadata;
        let is_metadata = metadata.is_some();
        // A named chapter the operator asked to redraft is a replacement, not a no-op. Its old
        // acceptance is not carried over: the new draft is applied and stays unaccepted.
        let redo_current =
            request.chapter.as_deref() == Some(chapter.id.as_str()) && request.include_existing;
        if acceptance == AcceptanceState::Current && !redo_current {
            return Ok(ChapterStep::Skipped(chapter_result(
                chapter,
                "skipped",
                Some("The chapter is already accepted.".into()),
            )));
        }
        // Metadata acceptance publishes reader-facing files outside the edition. A book-wide
        // run may draft it, but a person still reviews and accepts that draft.
        let accept = request.accept && !is_metadata;

        match chapter.action.as_str() {
            "accept_completed" | "apply_completed" => {
                let operation = chapter
                    .operation
                    .as_deref()
                    .context("The completed attempt identity is missing")?;
                let assembled = self.generation.assembled(&request.book_path, operation)?;
                ensure!(
                    assembled.complete,
                    "The completed attempt cannot be assembled into a chapter"
                );
                ensure!(
                    !assembled.text.trim().is_empty(),
                    "The generated text is empty"
                );
                if run.cancel.load(Ordering::Acquire) {
                    bail!("Auto translation was stopped");
                }
                publish(
                    run,
                    progress,
                    make_progress(
                        run,
                        "running",
                        "applying",
                        Some(chapter),
                        index,
                        total,
                        accepted_count,
                        skipped_count,
                        0,
                        0,
                        0,
                        Some(operation.to_owned()),
                        None,
                    ),
                );
                match self.apply_and_accept(
                    &request.book_path,
                    id,
                    &assembled.text,
                    request.include_existing,
                    accept,
                    redo_current,
                )? {
                    ApplyOutcome::Applied if accept => Ok(ChapterStep::Accepted(chapter_result(
                        chapter, "accepted", None,
                    ))),
                    ApplyOutcome::Applied if is_metadata => {
                        Ok(ChapterStep::Applied(chapter_result(
                            chapter,
                            "applied",
                            Some("Metadata draft saved; review and accept it.".into()),
                        )))
                    }
                    ApplyOutcome::Applied => {
                        Ok(settle_draft(&self.generation, &request.book_path, chapter))
                    }
                    ApplyOutcome::AlreadyCurrent => Ok(ChapterStep::Skipped(chapter_result(
                        chapter,
                        "skipped",
                        Some("The chapter became current before it was applied.".into()),
                    ))),
                }
            }
            "resume" | "plan" => {
                if !request.include_existing && has_existing_text {
                    bail!(
                        "Chapter '{}' now contains saved text; refusing to overwrite it",
                        chapter.heading.as_deref().unwrap_or(&chapter.id)
                    );
                }
                let operation = if chapter.action == "plan" {
                    match self.plan_chapter(request, chapter, connection)? {
                        PlanDecision::Operation(operation) => operation,
                        PlanDecision::Skipped(message) => {
                            return Ok(ChapterStep::Skipped(chapter_result(
                                chapter,
                                "skipped",
                                Some(message),
                            )));
                        }
                    }
                } else {
                    chapter
                        .operation
                        .clone()
                        .context("The resumable attempt identity is missing")?
                };
                if run.cancel.load(Ordering::Acquire) {
                    bail!("Auto translation was stopped");
                }
                publish(
                    run,
                    progress,
                    make_progress(
                        run,
                        "running",
                        "translating",
                        Some(chapter),
                        index,
                        total,
                        accepted_count,
                        skipped_count,
                        0,
                        0,
                        0,
                        Some(operation.clone()),
                        None,
                    ),
                );
                let outcome = self
                    .run_operation(
                        request,
                        run,
                        progress,
                        chapter,
                        connection,
                        &operation,
                        index,
                        total,
                        accepted_count,
                        skipped_count,
                    )
                    .await?;
                if run.cancel.load(Ordering::Acquire) {
                    bail!("Auto translation was stopped");
                }
                match outcome.state.as_str() {
                    "completed" | "already_finished" => {
                        let assembled =
                            self.generation.assembled(&request.book_path, &operation)?;
                        ensure!(
                            assembled.complete,
                            "The completed attempt cannot be assembled into a chapter"
                        );
                        ensure!(
                            !assembled.text.trim().is_empty(),
                            "The generated text is empty"
                        );
                        publish(
                            run,
                            progress,
                            make_progress(
                                run,
                                "running",
                                "applying",
                                Some(chapter),
                                index,
                                total,
                                accepted_count,
                                skipped_count,
                                0,
                                0,
                                0,
                                Some(operation.clone()),
                                None,
                            ),
                        );
                        match self.apply_and_accept(
                            &request.book_path,
                            id,
                            &assembled.text,
                            request.include_existing,
                            accept,
                            redo_current,
                        )? {
                            ApplyOutcome::Applied if accept => Ok(ChapterStep::Accepted(
                                chapter_result(chapter, "accepted", None),
                            )),
                            ApplyOutcome::Applied if is_metadata => {
                                Ok(ChapterStep::Applied(chapter_result(
                                    chapter,
                                    "applied",
                                    Some("Metadata draft saved; review and accept it.".into()),
                                )))
                            }
                            ApplyOutcome::Applied => {
                                Ok(settle_draft(&self.generation, &request.book_path, chapter))
                            }
                            ApplyOutcome::AlreadyCurrent => {
                                Ok(ChapterStep::Skipped(chapter_result(
                                    chapter,
                                    "skipped",
                                    Some(
                                        "The chapter became current before it was applied.".into(),
                                    ),
                                )))
                            }
                        }
                    }
                    "needs_acknowledgement" => bail!(
                        "The provider outcome is unknown for at least one batch. \
                         Auto translation will not acknowledge or resend it; resume this chapter manually."
                    ),
                    "inputs_changed" => bail!(
                        "The chapter inputs changed since the attempt was planned. \
                         Auto translation will not silently supersede it."
                    ),
                    "segmentation_changed" => bail!(
                        "The chapter segmentation changed since the attempt was planned. \
                         Auto translation will not silently supersede it."
                    ),
                    "knowledge_selection_changed" => bail!(
                        "Knowledge selection changed since the attempt was planned. \
                         Auto translation will not silently supersede it."
                    ),
                    "incomplete" => bail!(
                        "The chapter did not complete. Resolve the remaining batches manually."
                    ),
                    "cancelled" => bail!("The provider run was cancelled"),
                    other => bail!("The chapter finished in state '{other}'"),
                }
            }
            other => bail!("Unsupported auto translation action '{other}'"),
        }
    }

    fn plan_chapter(
        &self,
        request: &AutoTranslationStartRequest,
        chapter: &AutoTranslationChapterView,
        connection: &str,
    ) -> Result<PlanDecision> {
        let preview = self.generation.preview(
            &request.book_path,
            GenerationStartRequest {
                chapter: chapter.id.clone(),
                connection: Some(connection.to_owned()),
                library_path: request.library_path.clone(),
            },
        )?;
        if let Some(refusal) = preview.refusal {
            if matches!(
                refusal.reason.as_str(),
                "empty_chapter" | "passage_exceeds_budget"
            ) {
                return Ok(PlanDecision::Skipped(format!(
                    "Chapter planning refused: {}",
                    refusal.message
                )));
            }
            bail!("Chapter planning refused: {}", refusal.message);
        }
        preview
            .operation
            .map(|operation| PlanDecision::Operation(operation.id))
            .context("Planning returned neither an operation nor a refusal")
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_operation(
        &self,
        request: &AutoTranslationStartRequest,
        run: &Arc<AutoRun>,
        progress: &AutoProgressSink,
        chapter: &AutoTranslationChapterView,
        connection: &str,
        operation: &str,
        index: u32,
        total: u32,
        accepted_count: u32,
        skipped_count: u32,
    ) -> Result<GenerationOutcomeView> {
        run.set_operation(Some(operation.to_owned()));
        let run_for_progress = Arc::clone(run);
        let sink = Arc::clone(progress);
        let run_id = run.run_id.clone();
        let book_path = run.book_path.clone();
        let chapter_id = chapter.id.clone();
        let heading = chapter.heading.clone();
        let operation_id = operation.to_owned();
        let callback = move |view: GenerationOperationView| {
            let stage = if view.status == "completed" {
                "assembling"
            } else {
                "translating"
            };
            let auto = AutoTranslationProgressView {
                run_id: run_id.clone(),
                book_path: book_path.clone(),
                state: "running".into(),
                stage: stage.into(),
                chapter: Some(chapter_id.clone()),
                heading: heading.clone(),
                chapter_index: index,
                total_candidates: total,
                processed: accepted_count + skipped_count,
                accepted: accepted_count,
                skipped: skipped_count,
                failed: 0,
                total_batches: view.total_batches,
                completed_batches: view.completed_batches,
                operation: Some(operation_id.clone()),
                message: None,
            };
            run_for_progress.store(auto.clone());
            sink(auto);
        };
        let result = self
            .generation
            .run(
                &request.book_path,
                operation,
                Some(connection),
                Some(&callback),
            )
            .await;
        run.set_operation(None);
        result
    }
}

fn is_candidate_label(label: &str) -> bool {
    matches!(
        label,
        "accept_completed" | "apply_completed" | "resume" | "plan"
    )
}

fn chapter_result(
    chapter: &AutoTranslationChapterView,
    state: &str,
    message: Option<String>,
) -> AutoTranslationChapterResultView {
    AutoTranslationChapterResultView {
        chapter: chapter.id.clone(),
        heading: chapter.heading.clone(),
        state: state.into(),
        message,
    }
}

#[allow(clippy::too_many_arguments)]
fn make_progress(
    run: &AutoRun,
    state: &str,
    stage: &str,
    chapter: Option<&AutoTranslationChapterView>,
    chapter_index: u32,
    total_candidates: u32,
    accepted: u32,
    skipped: u32,
    failed: u32,
    total_batches: u32,
    completed_batches: u32,
    operation: Option<String>,
    message: Option<String>,
) -> AutoTranslationProgressView {
    AutoTranslationProgressView {
        run_id: run.run_id.clone(),
        book_path: run.book_path.clone(),
        state: state.into(),
        stage: stage.into(),
        chapter: chapter.map(|chapter| chapter.id.clone()),
        heading: chapter.and_then(|chapter| chapter.heading.clone()),
        chapter_index,
        total_candidates,
        processed: accepted + skipped + failed,
        accepted,
        skipped,
        failed,
        total_batches,
        completed_batches,
        operation,
        message,
    }
}

/// Save the generated draft without accepting it, and record it as the before version that
/// knowledge review compares against. A draft that cannot be recorded still counts as saved:
/// the message says what is missing rather than pretending the text was not written.
fn settle_draft(
    generation: &crate::translation_generation::TranslationGenerationService,
    book_path: &str,
    chapter: &AutoTranslationChapterView,
) -> ChapterStep {
    let message = generation
        .set_knowledge_before(book_path, &chapter.id)
        .err()
        .map(|error| format!("Draft saved, but the before version was not recorded: {error:#}"));
    ChapterStep::Applied(chapter_result(chapter, "applied", message))
}

fn publish(run: &AutoRun, progress: &AutoProgressSink, view: AutoTranslationProgressView) {
    run.store(view.clone());
    progress(view);
}

#[allow(clippy::too_many_arguments)]
fn publish_terminal(
    run: &AutoRun,
    progress: &AutoProgressSink,
    outcome: &AutoTranslationOutcomeView,
    stage: &str,
    chapter: Option<&AutoTranslationChapterView>,
    chapter_index: u32,
    total_candidates: u32,
    accepted: u32,
    skipped: u32,
    failed: u32,
    message: Option<String>,
) {
    publish(
        run,
        progress,
        make_progress(
            run,
            &outcome.state,
            stage,
            chapter,
            chapter_index,
            total_candidates,
            accepted,
            skipped,
            failed,
            0,
            0,
            None,
            message,
        ),
    );
}

fn terminal_outcome(
    run: &AutoRun,
    state: &str,
    total_candidates: u32,
    changed: Vec<AutoTranslationChapterResultView>,
    skipped: Vec<AutoTranslationChapterResultView>,
    failed: Option<AutoTranslationChapterResultView>,
    error: Option<String>,
) -> AutoTranslationOutcomeView {
    // One list carries both outcomes in progress order; the durable outcome keeps the
    // distinction, because a saved draft that was never accepted must not read as accepted.
    let applied: Vec<_> = changed
        .iter()
        .filter(|chapter| chapter.state == "applied")
        .cloned()
        .collect();
    let accepted: Vec<_> = changed
        .into_iter()
        .filter(|chapter| chapter.state != "applied")
        .collect();
    AutoTranslationOutcomeView {
        run_id: run.run_id.clone(),
        book_path: run.book_path.clone(),
        state: state.into(),
        total_candidates,
        accepted_count: accepted.len() as u32,
        applied_count: applied.len() as u32,
        skipped_count: skipped.len() as u32,
        accepted,
        applied,
        skipped,
        failed,
        error,
    }
}
