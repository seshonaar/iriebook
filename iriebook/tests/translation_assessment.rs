//! Assessment orchestration: paired planning, durable run/resume, immutable report, staleness,
//! and discovery through the gate.

use iriebook::{
    engines::translation::{
        application::{ApplicationPreview, FindingLocation, locate, preview_application},
        assessment::Coverage,
        assessment_verification::Uninterpretable,
        context_budget::{ContextBudget, ContextBudgetEngine},
        guidance::compose,
    },
    managers::{
        editorial_drafts::EditorialDraftManager,
        editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks,
        translation_assessment::{
            AssessmentOutcome, AssessmentPreview, AssessmentRequest, ReportReading,
            TranslationAssessmentManager,
        },
        translation_guidance::TranslationGuidanceManager,
        translation_knowledge::TranslationKnowledgeManager,
    },
    resource_access::{
        chapter_operations::OperationStore,
        editorial_store::EditorialStore,
        translation_instructions::InstructionLevel,
        translation_provider::{
            FinishReason, ProviderError, ProviderErrorKind, TranslationResponse,
        },
        translation_store::TranslationStore,
    },
    utilities::{
        chapter_operations::{
            ModelProvenance, OperationKind, OperationStatus, ReasoningEffort, TokenUsage,
        },
        translation::EditionManifest,
        translation_chapters::ChapterId,
        translation_knowledge::{Guidance, KnowledgeKind},
    },
};
use iriebook_test_support::ScriptedProvider;
use std::{fs, path::PathBuf, sync::Arc, time::Duration};
use tempfile::TempDir;

const SOURCE: &str = "Prima propoziție stă pe masă.\n\nA doua propoziție arde lin.\n\nA treia propoziție se termină.\n";
const TRANSLATION: &str = "One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n";

struct Fixture {
    _root: TempDir,
    source: PathBuf,
    edition: PathBuf,
    editorial: Arc<EditorialManager>,
    locks: Arc<ChapterGenerationLocks>,
    chapter: ChapterId,
}

impl Fixture {
    fn new(source_text: &str, translation: &str) -> Self {
        let root = TempDir::new().unwrap();
        let source = root.path().join("source.md");
        fs::write(&source, source_text).unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = root.path().join("english");
        fs::create_dir(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        let editorial = Arc::new(EditorialManager::default());
        editorial.initialize(&source, &edition).unwrap();
        let chapter = editorial.open(&edition).unwrap().state.chapters[0].id;
        if !translation.is_empty() {
            let drafts = EditorialDraftManager::new(editorial.clone());
            let checkpoint = drafts.start(&edition).unwrap();
            let checkpoint = drafts
                .edit(&edition, &checkpoint, chapter, translation)
                .unwrap();
            drafts.flush(&edition, &checkpoint).unwrap();
        }
        Self {
            _root: root,
            source: source.parent().unwrap().to_path_buf(),
            edition,
            editorial,
            locks: Arc::new(ChapterGenerationLocks::new()),
            chapter,
        }
    }

    fn manager(&self) -> TranslationAssessmentManager {
        TranslationAssessmentManager::new(
            self.editorial.clone(),
            Arc::new(ContextBudgetEngine),
            self.locks.clone(),
        )
    }

    fn request(&self) -> AssessmentRequest {
        self.request_with(ContextBudget {
            context_window: 8192,
            reserved_output: 400,
            safety_headroom: 200,
            protocol_overhead: 50,
        })
    }

    fn request_with(&self, budget: ContextBudget) -> AssessmentRequest {
        AssessmentRequest {
            chapter: self.chapter,
            model: ModelProvenance::new("fake", "deterministic/echo").unwrap(),
            budget,
            effort: ReasoningEffort::None,
            review_language: "en".into(),
            source: self.source.clone(),
        }
    }

    fn preview(&self) -> iriebook::utilities::chapter_operations::ChapterOperation {
        match self
            .manager()
            .preview(&self.edition, self.request())
            .unwrap()
        {
            AssessmentPreview::Planned { operation, .. } => operation,
            other => panic!("unexpected preview: {other:?}"),
        }
    }

    fn set_translation(&self, text: &str) {
        let drafts = EditorialDraftManager::new(self.editorial.clone());
        let checkpoint = drafts.start(&self.edition).unwrap();
        let checkpoint = drafts
            .edit(&self.edition, &checkpoint, self.chapter, text)
            .unwrap();
        drafts.flush(&self.edition, &checkpoint).unwrap();
    }
}

fn empty_response() -> String {
    r#"{"findings":[]}"#.into()
}

fn truncated_response() -> TranslationResponse {
    TranslationResponse {
        // Even valid-looking JSON is not a complete review when the provider reports truncation.
        text: empty_response(),
        usage: None,
        finish: FinishReason::Truncated,
    }
}

#[tokio::test]
async fn truncated_review_retries_smaller_groups_at_the_same_effort() {
    let f = Fixture::new(SOURCE, TRANSLATION);
    let mut request = f.request();
    request.effort = ReasoningEffort::Medium;
    let AssessmentPreview::Planned { operation, .. } =
        f.manager().preview(&f.edition, request).unwrap()
    else {
        panic!("expected a plan");
    };
    assert_eq!(operation.batches.len(), 1);
    let provider = ScriptedProvider::new()
        .then(Ok(TranslationResponse {
            text: String::new(),
            usage: Some(TokenUsage {
                input_tokens: 100,
                output_tokens: operation.batches[0].reserved_output_tokens,
            }),
            finish: FinishReason::Complete,
        }))
        .succeed(empty_response())
        .then(Ok(truncated_response()))
        .succeed(r#"{"findings":[{"category":"voice","severity":"minor","target":"The lantern burned low.","rationale":"Tone shifted."}]}"#)
        .succeed(empty_response());
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    let AssessmentOutcome::Completed { report, .. } = outcome else {
        panic!("expected a report");
    };
    assert_eq!(report.coverage, Coverage::Complete);
    let Some(ReportReading::Applicable(verified)) =
        f.manager().verified(&f.edition, operation.id).unwrap()
    else {
        panic!("expected verified findings");
    };
    assert_eq!(verified.findings().len(), 1);
    let calls = provider.calls();
    assert_eq!(calls.len(), 5);
    assert!(
        calls
            .iter()
            .all(|call| call.reasoning_effort == Some(ReasoningEffort::Medium))
    );
    assert!(
        !calls[1]
            .messages
            .last()
            .unwrap()
            .content
            .contains("The lantern burned low.")
    );
    assert!(
        calls[3]
            .messages
            .last()
            .unwrap()
            .content
            .contains("The lantern burned low.")
    );
    assert!(
        !calls[4]
            .messages
            .last()
            .unwrap()
            .content
            .contains("The lantern burned low.")
    );
}

#[tokio::test]
async fn truncated_single_passage_reports_no_coverage_and_does_not_retry() {
    let f = Fixture::new("Une seule scène.\n", "A single scene.\n");
    let operation = f.preview();
    let provider = ScriptedProvider::new().then(Ok(truncated_response()));
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    let AssessmentOutcome::Completed { report, .. } = outcome else {
        panic!("expected a report");
    };
    assert_eq!(report.coverage, Coverage::Partial { batches: vec![0] });
    assert_eq!(report.output_limited_batches(), &[0]);
    assert_eq!(provider.calls().len(), 1);
}

fn one_finding() -> String {
    r#"{"findings":[{"category":"voice","severity":"major","target":"The lantern burned low.","rationale":"The dry tone turned lyrical.","suggestion":"The lantern guttered."}]}"#.into()
}

#[test]
fn preview_persists_paired_batches_and_freezes_the_framing() {
    let f = Fixture::new(SOURCE, TRANSLATION);
    let operation = f.preview();
    assert_eq!(operation.kind(), OperationKind::AssessChapter);
    assert_eq!(operation.status, OperationStatus::Planned);
    let work = operation.assessment().unwrap();
    assert_eq!(
        work.inputs.translation,
        iriebook::utilities::editorial::SnapshotId::for_text(TRANSLATION)
    );
    assert_eq!(work.inputs.source_language, "ro");
    assert_eq!(work.inputs.target_language, "en");
    assert_eq!(work.inputs.review_language, "en");
    assert!(work.inputs.instructions.is_none());
    assert!(work.inputs.knowledge.is_none());
    assert!(operation.translation().is_err());
    for (index, batch) in operation.batches.iter().enumerate() {
        assert_eq!(batch.index as usize, index);
        assert!(batch.scope.as_paired_passages().is_some());
        assert!(batch.scope.as_source_passages().is_none());
    }
    let stored = OperationStore::new(&f.edition)
        .lease()
        .unwrap()
        .load(operation.id)
        .unwrap();
    assert_eq!(stored, operation);
    assert!(f.locks.generating(operation.edition_id).is_empty());
}

#[test]
fn preview_snapshots_the_same_canonical_forms_as_generation() {
    let f = Fixture::new(SOURCE, TRANSLATION);
    TranslationGuidanceManager
        .save(
            &f.source,
            &f.edition,
            InstructionLevel::Book,
            None,
            "Keep the narrator dry.",
        )
        .unwrap();
    TranslationGuidanceManager
        .save(
            &f.source,
            &f.edition,
            InstructionLevel::Edition,
            None,
            "British spelling.",
        )
        .unwrap();
    let expected = TranslationKnowledgeManager
        .read(&f.edition)
        .unwrap()
        .map(|file| file.revision);
    TranslationKnowledgeManager
        .add(
            &f.edition,
            expected,
            KnowledgeKind::AuthorialVoice(Guidance {
                text: "The narrator is dry.".into(),
            }),
            "reviewed",
        )
        .unwrap();
    let file = TranslationKnowledgeManager
        .read(&f.edition)
        .unwrap()
        .unwrap();

    let operation = f.preview();
    let work = operation.assessment().unwrap();
    let instructions =
        EditorialStore::read_snapshot(&f.edition, work.inputs.instructions.as_ref().unwrap())
            .unwrap();
    assert_eq!(
        instructions,
        compose(Some("Keep the narrator dry."), Some("British spelling.")).text
    );
    let knowledge =
        EditorialStore::read_snapshot(&f.edition, work.inputs.knowledge.as_ref().unwrap()).unwrap();
    assert_eq!(knowledge, serde_json::to_string(&file).unwrap());
    assert!(!knowledge.contains('\n'));
    assert!(work.knowledge_selector.is_some());
}

#[test]
fn an_unaligned_working_translation_refuses_before_persisting() {
    let f = Fixture::new(SOURCE, "Only one paragraph.\n");
    let outcome = f.manager().preview(&f.edition, f.request()).unwrap();
    let AssessmentPreview::Unaligned(refusal) = outcome else {
        panic!("expected an alignment refusal");
    };
    assert_eq!(refusal.source_passages, 3);
    assert_eq!(refusal.translation_passages, 1);
    assert_eq!(refusal.source_line, 3);
    assert_eq!(refusal.translation_line, 1);
    assert!(OperationStore::new(&f.edition).list().unwrap().is_empty());
}

#[test]
fn unaligned_review_points_to_the_first_visible_layout_difference() {
    let f = Fixture::new(SOURCE, "One.\nTwo.\nA split line.\nThree.\n");
    let AssessmentPreview::Unaligned(refusal) =
        f.manager().preview(&f.edition, f.request()).unwrap()
    else {
        panic!("expected an alignment refusal");
    };
    assert_eq!((refusal.source_line, refusal.translation_line), (3, 2));
}

#[tokio::test]
async fn review_survives_manual_blank_line_cleanup_and_verifies_exact_wording() {
    let cleaned = "One quiet sentence.\nThe lantern burned low.\n\nThree.\n";
    let f = Fixture::new(SOURCE, cleaned);
    let operation = f.preview();
    let outcome = f
        .manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(one_finding()),
        )
        .await
        .unwrap();
    assert!(matches!(outcome, AssessmentOutcome::Completed { .. }));
    let Some(ReportReading::Applicable(verified)) =
        f.manager().verified(&f.edition, operation.id).unwrap()
    else {
        panic!("the saved report should verify against the unchanged manuscript");
    };
    assert_eq!(verified.findings().len(), 1);
    assert_eq!(
        verified.findings()[0].finding().anchor.target,
        "The lantern burned low."
    );
    assert_eq!(
        f.editorial.open(&f.edition).unwrap().chapters[0].working,
        cleaned
    );
}

#[tokio::test]
async fn a_run_publishes_one_report_and_verifies_through_the_gate() {
    let f = Fixture::new(SOURCE, TRANSLATION);
    let operation = f.preview();
    let provider = ScriptedProvider::new().succeed(one_finding());
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    let AssessmentOutcome::Completed { operation, report } = outcome else {
        panic!("expected completion");
    };
    assert_eq!(provider.calls().len(), operation.batches.len());
    assert_eq!(report.planned_batches, operation.batches.len() as u32);
    assert_eq!(report.coverage, Coverage::Complete);
    assert_eq!(report.provenance.operation, operation.id);
    assert_eq!(report.provenance.review_language, "en");

    let stored = f
        .manager()
        .report(&f.edition, operation.id)
        .unwrap()
        .unwrap();
    assert_eq!(stored, report);
    let reading = f
        .manager()
        .verified(&f.edition, operation.id)
        .unwrap()
        .unwrap();
    let ReportReading::Applicable(verified) = reading else {
        panic!("expected the gate to accept its own report");
    };
    assert_eq!(verified.findings().len(), 1);
    assert_eq!(verified.findings()[0].finding().batch, 0);
    assert_eq!(
        verified.findings()[0].finding().anchor.target,
        "The lantern burned low."
    );
    assert_eq!(verified.report(), &report);

    // A second run does not call the model again and returns the immutable copy.
    let second = ScriptedProvider::new();
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &second)
        .await
        .unwrap();
    let AssessmentOutcome::AlreadyFinished { report: again, .. } = outcome else {
        panic!("expected an already finished assessment");
    };
    assert_eq!(again, report);
    assert!(second.calls().is_empty());
    assert!(f.locks.generating(operation.edition_id).is_empty());
}

#[tokio::test]
async fn a_verified_finding_previews_and_applies_to_current_text() {
    let f = Fixture::new(SOURCE, TRANSLATION);
    let operation = f.preview();
    f.manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(one_finding()),
        )
        .await
        .unwrap();
    let ReportReading::Applicable(verified) = f
        .manager()
        .verified(&f.edition, operation.id)
        .unwrap()
        .unwrap()
    else {
        panic!("expected verified findings");
    };
    let finding = verified.findings()[0].finding();
    let FindingLocation::ExactlyOnce(located) = locate(finding, TRANSLATION) else {
        panic!("expected the verified finding to resolve in the assessed text");
    };
    let ApplicationPreview::Ready(edit) = preview_application(located) else {
        panic!("expected the verified finding to be applicable to the assessed text");
    };
    assert!(edit.context_matches());
    assert_eq!(edit.target(), "The lantern burned low.");
    let applied = edit.apply(TRANSLATION).unwrap();
    assert_eq!(
        applied.text(),
        "One quiet sentence.\n\nThe lantern guttered.\n\nThree.\n"
    );
}

#[tokio::test]
async fn a_bad_quote_does_not_hide_verified_findings_from_its_batch() {
    let f = Fixture::new(SOURCE, TRANSLATION);
    let operation = f.preview();
    let provider = ScriptedProvider::new().succeed(
        r#"{"findings":[
            {"category":"phrasing","severity":"minor","target":"invented text","rationale":"An unusable quote."},
            {"category":"meaning","severity":"major","target":"The lantern burned low.","rationale":"A verified quote."}
        ]}"#,
    );
    f.manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    let Some(ReportReading::Applicable(verified)) =
        f.manager().verified(&f.edition, operation.id).unwrap()
    else {
        panic!("expected the partial report to verify");
    };
    assert_eq!(
        verified.report().coverage,
        Coverage::Partial { batches: vec![0] }
    );
    assert_eq!(verified.report().rejected_finding_count(), 1);
    assert_eq!(verified.verdict(), None);
    assert_eq!(verified.findings().len(), 1);
    assert_eq!(
        verified.findings()[0].finding().anchor.target,
        "The lantern burned low."
    );

    // Simulate the immutable report written by older builds for the same saved response.
    let path = f.edition.join(format!(
        ".iriebook/local/translation/assessments/{}.json",
        operation.id
    ));
    let mut old: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    old["findings"] = serde_json::json!([]);
    old.as_object_mut().unwrap().remove("rejected_findings");
    let old = serde_json::to_vec(&old).unwrap();
    std::fs::write(&path, &old).unwrap();
    let read = || {
        let Some(ReportReading::Applicable(verified)) =
            f.manager().verified(&f.edition, operation.id).unwrap()
        else {
            panic!("expected the older partial report to verify");
        };
        assert_eq!(verified.report().rejected_finding_count(), 1);
        assert_eq!(verified.findings().len(), 1);
        verified.findings()[0].finding().id
    };
    assert_eq!(
        read(),
        read(),
        "recovered findings must keep their identity"
    );
    assert_eq!(std::fs::read(path).unwrap(), old);
}

#[tokio::test]
async fn a_malformed_response_is_partial_coverage_not_a_failed_run() {
    let f = Fixture::new(SOURCE, TRANSLATION);
    let operation = f.preview();
    let provider = ScriptedProvider::new().succeed("not json");
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    let AssessmentOutcome::Completed { report, .. } = outcome else {
        panic!("expected a completed assessment with partial coverage");
    };
    assert_eq!(report.coverage, Coverage::Partial { batches: vec![0] });
    assert_eq!(report.verdict, None);
    report.validate().unwrap();
    let reading = f
        .manager()
        .verified(&f.edition, operation.id)
        .unwrap()
        .unwrap();
    let ReportReading::Applicable(verified) = reading else {
        panic!("a structural report with partial coverage must still verify");
    };
    assert!(verified.findings().is_empty());
}

#[tokio::test]
async fn a_long_scene_batches_at_existing_paragraph_lines_without_changing_spacing() {
    let source = format!("{}\n", "Prima propoziție lungă pentru buget. \n".repeat(14));
    let translation = format!("{}\n", "A long sentence for the budget. \n".repeat(14));
    let f = Fixture::new(&source, &translation);
    let preview = f
        .manager()
        .preview(
            &f.edition,
            f.request_with(ContextBudget {
                context_window: 450,
                reserved_output: 100,
                safety_headroom: 50,
                protocol_overhead: 10,
            }),
        )
        .unwrap();
    let AssessmentPreview::Planned { operation, summary } = preview else {
        panic!("expected a review split across existing lines, got {preview:?}");
    };
    assert_eq!(summary.passage_count, 14);
    assert!(operation.batches.len() > 1);
    let mut provider = ScriptedProvider::new();
    for _ in &operation.batches {
        provider = provider.succeed(empty_response());
    }
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    assert!(matches!(outcome, AssessmentOutcome::Completed { .. }));
    assert!(matches!(
        f.manager().verified(&f.edition, operation.id).unwrap(),
        Some(ReportReading::Applicable(_))
    ));
    assert_eq!(
        f.editorial.open(&f.edition).unwrap().chapters[0].working,
        translation
    );
}

#[test]
fn an_oversized_single_line_does_not_prompt_for_a_scene_break() {
    let source = "Prima propoziție lungă pentru buget. ".repeat(40);
    let translation = "A long sentence for the budget. ".repeat(40);
    let f = Fixture::new(&source, &translation);
    let preview = f
        .manager()
        .preview(
            &f.edition,
            f.request_with(ContextBudget {
                context_window: 450,
                reserved_output: 100,
                safety_headroom: 50,
                protocol_overhead: 10,
            }),
        )
        .unwrap();
    let AssessmentPreview::Refused(refusal) = preview else {
        panic!("expected an oversized passage refusal");
    };
    assert!(refusal.message.contains("larger context window"));
    assert!(
        !refusal
            .message
            .contains("split the paragraph in the source")
    );
    assert!(OperationStore::new(&f.edition).list().unwrap().is_empty());
}

#[tokio::test]
async fn medium_review_starts_with_small_batches_and_isolates_a_long_passage() {
    let source_short = "O propoziție lungă pentru buget. ".repeat(145);
    let translation_short = "A long sentence for the budget. ".repeat(145);
    let source_long = "O propoziție lungă pentru buget. ".repeat(530);
    let translation_long = "A long sentence for the budget. ".repeat(530);
    let source = format!("{source_short}\n\n{source_short}\n\n{source_long}\n\n{source_short}\n");
    let translation = format!(
        "{translation_short}\n\n{translation_short}\n\n{translation_long}\n\n{translation_short}\n"
    );
    let f = Fixture::new(&source, &translation);
    let effort = ReasoningEffort::Medium;
    let mut request = f.request_with(ContextBudget::for_assessment_window(
        Some(1_000_000),
        effort,
    ));
    request.effort = effort;
    let AssessmentPreview::Planned { operation, summary } =
        f.manager().preview(&f.edition, request).unwrap()
    else {
        panic!("expected the unusually long passage to fit by itself");
    };
    assert_eq!(
        operation
            .batches
            .iter()
            .map(|batch| batch.scope.as_paired_passages().unwrap())
            .collect::<Vec<_>>(),
        [(0, 2), (2, 3), (3, 4)]
    );
    assert!(summary.batches[0].estimated_input_tokens <= 8_000);
    assert!(summary.batches[1].estimated_input_tokens > 8_000);
}

#[tokio::test]
async fn million_token_assessor_fits_long_passages_without_splitting_them() {
    let source_paragraph = "O propoziție lungă pentru buget. ".repeat(530);
    let translated_paragraph = "A long sentence for the budget. ".repeat(530);
    let source = format!("{source_paragraph}\n\n{source_paragraph}\n");
    let translation = format!("{translated_paragraph}\n\n{translated_paragraph}\n");
    let f = Fixture::new(&source, &translation);
    let effort = ReasoningEffort::High;
    let mut request = f.request_with(ContextBudget::for_assessment_window(
        Some(1_000_000),
        effort,
    ));
    request.effort = effort;
    let preview = f.manager().preview(&f.edition, request).unwrap();
    let AssessmentPreview::Planned { operation, summary } = preview else {
        panic!("expected each paragraph pair to fit its own batch, got {preview:?}");
    };
    assert_eq!(summary.passage_count, 2);
    assert_eq!(operation.batches.len(), 2);
    let mut provider = ScriptedProvider::new();
    for _ in &operation.batches {
        provider = provider.succeed(empty_response());
    }
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    assert!(matches!(outcome, AssessmentOutcome::Completed { .. }));
    assert!(matches!(
        f.manager().verified(&f.edition, operation.id).unwrap(),
        Some(ReportReading::Applicable(_))
    ));
    assert_eq!(
        f.editorial.open(&f.edition).unwrap().chapters[0].working,
        translation
    );
}

#[tokio::test]
async fn a_failed_batch_resumes_without_rerunning_finished_work() {
    let long_source = "Prima propoziție lungă pentru buget. ".repeat(20)
        + "\n\n"
        + &"A doua propoziție lungă pentru buget. ".repeat(20)
        + "\n\n"
        + &"A treia propoziție lungă pentru buget. ".repeat(20)
        + "\n";
    let long_translation = "A long first sentence for the budget. ".repeat(20)
        + "\n\n"
        + &"A long second sentence for the budget. ".repeat(20)
        + "\n\n"
        + &"A long third sentence for the budget. ".repeat(20)
        + "\n";
    let f = Fixture::new(&long_source, &long_translation);
    let operation = f
        .manager()
        .preview(
            &f.edition,
            f.request_with(ContextBudget {
                context_window: 900,
                reserved_output: 100,
                safety_headroom: 50,
                protocol_overhead: 10,
            }),
        )
        .unwrap();
    let AssessmentPreview::Planned { operation, .. } = operation else {
        panic!("expected a plan");
    };
    assert!(
        operation.batches.len() >= 2,
        "fixture must produce multiple batches"
    );

    let first = ScriptedProvider::new()
        .succeed(empty_response())
        .then(Err(ProviderError::new(
            ProviderErrorKind::Transport,
            "connection lost",
        )));
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &first)
        .await
        .unwrap();
    let AssessmentOutcome::Incomplete(partial) = outcome else {
        panic!("expected an incomplete run");
    };
    assert_eq!(partial.completed_outputs().len(), 1);
    let finished = partial.completed_outputs()[0].1.clone();
    assert!(
        f.manager()
            .report(&f.edition, operation.id)
            .unwrap()
            .is_none()
    );

    let mut second = ScriptedProvider::new();
    for _ in 0..partial.batches.len().saturating_sub(1) {
        second = second.succeed(empty_response());
    }
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &second)
        .await
        .unwrap();
    let AssessmentOutcome::Completed { report, .. } = outcome else {
        panic!("expected completion after resume");
    };
    assert_eq!(report.coverage, Coverage::Complete);
    // The failed batch and the untouched tail ran; the first batch did not.
    assert_eq!(
        second.calls().len(),
        partial.batches.len().saturating_sub(1)
    );
    assert_eq!(partial.completed_outputs()[0].1, finished);
}

#[test]
fn cancelling_a_planned_assessment_settles_it_without_a_report() {
    let f = Fixture::new(SOURCE, TRANSLATION);
    let operation = f.preview();
    let cancelled = f.manager().cancel(&f.edition, operation.id).unwrap();
    assert_eq!(cancelled.status, OperationStatus::Incomplete);
    assert!(
        f.manager()
            .report(&f.edition, operation.id)
            .unwrap()
            .is_none()
    );
    assert!(f.locks.generating(operation.edition_id).is_empty());
}

#[tokio::test]
async fn changed_working_text_refuses_resume() {
    let f = Fixture::new(SOURCE, TRANSLATION);
    let operation = f.preview();
    f.set_translation("One quiet sentence.\n\nThe lantern burned low.\n\nThree changed.\n");
    let provider = ScriptedProvider::new();
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    assert!(matches!(outcome, AssessmentOutcome::InputsChanged(_)));
    assert!(provider.calls().is_empty());
    assert!(f.locks.generating(operation.edition_id).is_empty());
}

#[tokio::test]
async fn latest_discovery_is_chapter_scoped_and_ordered_by_creation() {
    let f = Fixture::new(SOURCE, TRANSLATION);
    let first = f.preview();
    f.manager()
        .run(
            &f.edition,
            first.id,
            &ScriptedProvider::new().succeed(empty_response()),
        )
        .await
        .unwrap();
    std::thread::sleep(Duration::from_millis(5));
    let second = f.preview();
    f.manager()
        .run(
            &f.edition,
            second.id,
            &ScriptedProvider::new().succeed(one_finding()),
        )
        .await
        .unwrap();

    let latest = f
        .manager()
        .latest_report(&f.edition, f.chapter)
        .unwrap()
        .unwrap();
    assert_eq!(latest.provenance.operation, second.id);

    let reading = f.manager().latest(&f.edition, f.chapter).unwrap().unwrap();
    assert!(matches!(reading, ReportReading::Applicable(_)));
}

#[tokio::test]
async fn discovery_refuses_a_report_whose_snapshot_is_gone() {
    let f = Fixture::new(SOURCE, TRANSLATION);
    let operation = f.preview();
    f.manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(empty_response()),
        )
        .await
        .unwrap();
    let report = f
        .manager()
        .report(&f.edition, operation.id)
        .unwrap()
        .unwrap();
    let snapshot = f
        .edition
        .join(".iriebook/translation/snapshots")
        .join(format!("{}.md", report.provenance.translation.as_str()));
    fs::remove_file(snapshot).unwrap();
    let reading = f.manager().latest(&f.edition, f.chapter).unwrap().unwrap();
    let ReportReading::Uninterpretable { reason, .. } = reading else {
        panic!("expected the gate to refuse the missing snapshot");
    };
    assert_eq!(reason, Uninterpretable::MissingSnapshot);
}

#[tokio::test]
async fn discovery_propagates_an_unreadable_snapshot_instead_of_claiming_absence() {
    let f = Fixture::new(SOURCE, TRANSLATION);
    let operation = f.preview();
    f.manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(empty_response()),
        )
        .await
        .unwrap();
    let report = f
        .manager()
        .report(&f.edition, operation.id)
        .unwrap()
        .unwrap();
    let snapshot = f
        .edition
        .join(".iriebook/translation/snapshots")
        .join(format!("{}.md", report.provenance.translation.as_str()));
    // The file exists but no longer matches its identity: an I/O-class failure, not absence.
    fs::write(&snapshot, "tampered").unwrap();
    let error = f.manager().latest(&f.edition, f.chapter).unwrap_err();
    assert!(
        format!("{error:#}").contains("content hash does not match"),
        "{error:#}"
    );
}

#[tokio::test]
async fn discovery_propagates_an_unreadable_operation_instead_of_claiming_absence() {
    let f = Fixture::new(SOURCE, TRANSLATION);
    let operation = f.preview();
    f.manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(empty_response()),
        )
        .await
        .unwrap();
    let record = f
        .edition
        .join(".iriebook/local/translation/operations")
        .join(operation.id.to_string())
        .join("operation.json");
    fs::write(&record, "not a record").unwrap();
    let error = f.manager().latest(&f.edition, f.chapter).unwrap_err();
    assert!(format!("{error:#}").contains("expected"), "{error:#}");
}

#[tokio::test]
async fn staleness_names_changed_text_facts_and_ignores_framing() {
    let f = Fixture::new(SOURCE, TRANSLATION);
    let operation = f.preview();
    f.manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(empty_response()),
        )
        .await
        .unwrap();
    let report = f
        .manager()
        .report(&f.edition, operation.id)
        .unwrap()
        .unwrap();
    let current = f
        .manager()
        .staleness(&f.edition, &f.source, &report)
        .unwrap();
    assert!(!current.is_stale());

    f.set_translation("One quiet sentence.\n\nThe lantern burned low.\n\nThree changed.\n");
    let changed = f
        .manager()
        .staleness(&f.edition, &f.source, &report)
        .unwrap();
    assert!(changed.is_stale());

    let with_guidance = Fixture::new(SOURCE, TRANSLATION);
    let operation = with_guidance.preview();
    with_guidance
        .manager()
        .run(
            &with_guidance.edition,
            operation.id,
            &ScriptedProvider::new().succeed(empty_response()),
        )
        .await
        .unwrap();
    let report = with_guidance
        .manager()
        .report(&with_guidance.edition, operation.id)
        .unwrap()
        .unwrap();
    TranslationGuidanceManager
        .save(
            &with_guidance.source,
            &with_guidance.edition,
            InstructionLevel::Book,
            None,
            "Keep the narrator dry.",
        )
        .unwrap();
    let changed = with_guidance
        .manager()
        .staleness(&with_guidance.edition, &with_guidance.source, &report)
        .unwrap();
    assert!(changed.is_stale());

    let expected = TranslationKnowledgeManager
        .read(&with_guidance.edition)
        .unwrap()
        .map(|file| file.revision);
    TranslationKnowledgeManager
        .add(
            &with_guidance.edition,
            expected,
            KnowledgeKind::AuthorialVoice(Guidance {
                text: "The narrator is dry.".into(),
            }),
            "reviewed",
        )
        .unwrap();
    let changed = with_guidance
        .manager()
        .staleness(&with_guidance.edition, &with_guidance.source, &report)
        .unwrap();
    assert!(changed.is_stale());
}
