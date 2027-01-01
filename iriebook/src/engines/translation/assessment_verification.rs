//! The assessment gate: the only path from a stored report to findings a surface may show.
//!
//! A stored [`Finding`] is evidence about a batch at plan time. Showing it as applicable requires
//! re-establishing the batch slice with the current build and checking the anchor against that
//! slice. [`VerifiedReport`] and [`ApplicableFinding`] have private fields and [`verify`] is their
//! only producer, so a surface cannot invent an applicable finding or wrap checked findings in an
//! unchecked container. `AssessmentReport::findings` is crate-visible for exactly this reason:
//! outside the crate a report exposes its durable facts, and the gate is the only way to obtain a
//! stored finding.

use crate::{
    engines::{
        traits::TranslationContextEngine,
        translation::{
            assessment::{AssessmentReport, Finding, Verdict},
            context_budget::segmentation_digest,
            packing::assessment_passages,
        },
    },
    utilities::{
        chapter_operations::{ChapterOperation, OperationKind},
        editorial::SnapshotId,
    },
};

/// Why a report cannot be interpreted. All causes come from the same [`verify`] call, so a caller
/// cannot compose a partial verification by running two of them. The build-divergence causes are
/// distinct from anchor failure: they mean "take a new assessment", not "investigate corrupt
/// text".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Uninterpretable {
    /// The operation is absent, is not the one the report names, or is not an assessment.
    MissingOperation,
    /// The assessed source or translation snapshot text is unavailable.
    MissingSnapshot,
    /// The supplied text is not the one the report assessed (snapshot identity mismatch).
    WrongText,
    /// The report does not validate, or does not belong to this operation.
    InvalidReport,
    /// The current build would segment the source differently than the recorded partition.
    PartitionDiverged,
    /// The source and translation no longer segment to the same passage count.
    PairDiverged,
    /// A finding's anchor does not resolve inside its batch slice.
    AnchorUnverifiable { batch: u32 },
}

/// A finding whose anchor has been re-established against the batch slice. Private field: only
/// [`verify`] can make one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplicableFinding {
    finding: Finding,
}

impl ApplicableFinding {
    pub fn finding(&self) -> &Finding {
        &self.finding
    }
}

/// A report whose every finding passed the gate. Private fields: a caller cannot assemble one
/// around findings that were never checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedReport {
    report: AssessmentReport,
    findings: Vec<ApplicableFinding>,
}

impl VerifiedReport {
    pub fn report(&self) -> &AssessmentReport {
        &self.report
    }

    pub fn findings(&self) -> &[ApplicableFinding] {
        &self.findings
    }

    pub fn verdict(&self) -> Option<Verdict> {
        self.report.verdict
    }
}

/// Re-establish every finding against its batch slice. The recorded partition digest is checked
/// first, then the pair's passage counts, then each anchor; a build divergence is reported as such
/// rather than as corrupt text.
pub fn verify(
    report: &AssessmentReport,
    operation: Option<&ChapterOperation>,
    source: Option<&str>,
    translation: Option<&str>,
    segmenter: &dyn TranslationContextEngine,
) -> Result<VerifiedReport, Uninterpretable> {
    report
        .validate()
        .map_err(|_| Uninterpretable::InvalidReport)?;
    let operation = operation.ok_or(Uninterpretable::MissingOperation)?;
    if operation.id != report.provenance.operation
        || operation.kind() != OperationKind::AssessChapter
    {
        return Err(Uninterpretable::MissingOperation);
    }
    // The report must belong to this operation, not merely name its id.
    if operation.edition_id != report.provenance.edition_id
        || operation.chapter != report.provenance.chapter
        || operation.batches.len() as u32 != report.planned_batches
    {
        return Err(Uninterpretable::InvalidReport);
    }
    let work = operation
        .assessment()
        .map_err(|_| Uninterpretable::MissingOperation)?;
    let source = source.ok_or(Uninterpretable::MissingSnapshot)?;
    let translation = translation.ok_or(Uninterpretable::MissingSnapshot)?;
    // Boundary identity is not text identity: hash the supplied text against the snapshots the
    // report names before trusting any slice derived from it.
    if SnapshotId::for_text(source) != report.provenance.chapter_source
        || SnapshotId::for_text(translation) != report.provenance.translation
    {
        return Err(Uninterpretable::WrongText);
    }

    let algorithm = &work.partition.algorithm;
    let source_passages = assessment_passages(source, segmenter, algorithm)
        .ok_or(Uninterpretable::PartitionDiverged)?;
    if segmentation_digest(&source_passages) != work.partition.digest {
        return Err(Uninterpretable::PartitionDiverged);
    }
    let translation_passages = assessment_passages(translation, segmenter, algorithm)
        .ok_or(Uninterpretable::PartitionDiverged)?;
    if translation_passages.len() != source_passages.len() {
        return Err(Uninterpretable::PairDiverged);
    }

    let mut findings = Vec::with_capacity(report.findings.len());
    for finding in &report.findings {
        let batch =
            operation
                .batch(finding.batch)
                .map_err(|_| Uninterpretable::AnchorUnverifiable {
                    batch: finding.batch,
                })?;
        let (start, end) =
            batch
                .scope
                .as_paired_passages()
                .ok_or(Uninterpretable::AnchorUnverifiable {
                    batch: finding.batch,
                })?;
        let slice: String = translation_passages
            .get(start as usize..end as usize)
            .ok_or(Uninterpretable::AnchorUnverifiable {
                batch: finding.batch,
            })?
            .iter()
            .map(|passage| passage.text)
            .collect();
        let anchor = &finding.anchor;
        let span = slice.get(anchor.start..anchor.end);
        if span != Some(anchor.target.as_str())
            || slice.find(&anchor.target) != slice.rfind(&anchor.target)
        {
            return Err(Uninterpretable::AnchorUnverifiable {
                batch: finding.batch,
            });
        }
        findings.push(ApplicableFinding {
            finding: finding.clone(),
        });
    }
    Ok(VerifiedReport {
        report: report.clone(),
        findings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        engines::translation::{
            assessment::{AssessmentProvenance, resolve_batch},
            assessment_prompt::ASSESSMENT_PROMPT,
            context_budget::{ContextBudgetEngine, passages},
        },
        utilities::{
            chapter_operations::{
                AssessmentInputs, AssessmentPlan, ModelProvenance, OperationBudget, Partition,
                PlannedBatch, ReasoningEffort,
            },
            editorial::SnapshotId,
            translation::EditionId,
            translation_chapters::ChapterId,
        },
    };

    const SOURCE: &str = "One.\n\nTwo.\n";
    const TRANSLATION: &str = "Unu.\n\nDoi.\n";

    fn response() -> String {
        r#"{"findings":[{"category":"meaning","severity":"major","target":"Unu.","rationale":"sense"}]}"#
            .into()
    }

    fn fixture() -> (AssessmentReport, ChapterOperation) {
        let engine = ContextBudgetEngine;
        let digest = segmentation_digest(&engine.segment(SOURCE));
        let chapter = ChapterId::new();
        let operation = ChapterOperation::assess(
            AssessmentPlan {
                edition_id: EditionId::new(),
                chapter,
                attempt: 1,
                supersedes: None,
                model: ModelProvenance::new("openrouter", "example/model").unwrap(),
                budget: OperationBudget {
                    context_window: 8192,
                    reserved_output: 400,
                    reserved_reasoning: 0,
                    safety_headroom: 200,
                    protocol_overhead: 50,
                    reasoning_effort: ReasoningEffort::None,
                },
                inputs: AssessmentInputs {
                    source_manuscript: SnapshotId::for_text("manuscript"),
                    chapter_source: SnapshotId::for_text(SOURCE),
                    translation: SnapshotId::for_text(TRANSLATION),
                    instructions: None,
                    legacy_knowledge: None,
                    source_language: "ro".into(),
                    target_language: "en".into(),
                    review_language: "en".into(),
                },
                batches: vec![PlannedBatch::planned(0, 0, 2, 100, 400).with_scope(
                    crate::utilities::chapter_operations::BatchScope::paired_passages(0, 2),
                )],
                estimator: "utf8_bytes/3_round_up".into(),
                partition: Partition::new("blank_line_paragraphs/v1", digest).unwrap(),
            },
            chrono::Utc::now(),
        )
        .unwrap();
        let outcome = resolve_batch(0, TRANSLATION, &response());
        let report = AssessmentReport::consolidate(
            AssessmentProvenance {
                operation: operation.id,
                edition_id: operation.edition_id,
                chapter,
                model: ModelProvenance::new("openrouter", "example/model").unwrap(),
                budget: operation.budget,
                source_manuscript: SnapshotId::for_text("manuscript"),
                chapter_source: SnapshotId::for_text(SOURCE),
                translation: SnapshotId::for_text(TRANSLATION),
                instructions: None,
                legacy_knowledge: None,
                source_language: "ro".into(),
                target_language: "en".into(),
                review_language: "en".into(),
                prompt: ASSESSMENT_PROMPT.into(),
                created_at: chrono::Utc::now(),
            },
            1,
            &[outcome],
        );
        (report, operation)
    }

    #[test]
    fn a_report_verifies_against_its_operation_and_batch_slice() {
        let (report, operation) = fixture();
        let verified = verify(
            &report,
            Some(&operation),
            Some(SOURCE),
            Some(TRANSLATION),
            &ContextBudgetEngine,
        )
        .unwrap();
        assert_eq!(verified.findings().len(), 1);
        assert_eq!(verified.findings()[0].finding().anchor.target, "Unu.");
    }

    #[test]
    fn missing_operation_or_snapshot_is_the_gates_refusal() {
        let (report, operation) = fixture();
        assert_eq!(
            verify(
                &report,
                None,
                Some(SOURCE),
                Some(TRANSLATION),
                &ContextBudgetEngine
            ),
            Err(Uninterpretable::MissingOperation)
        );
        assert_eq!(
            verify(
                &report,
                Some(&operation),
                None,
                Some(TRANSLATION),
                &ContextBudgetEngine
            ),
            Err(Uninterpretable::MissingSnapshot)
        );
    }

    #[test]
    fn a_changed_partition_is_reported_before_any_anchor() {
        let (mut report, operation) = fixture();
        let changed = "One.\n\nTwo.\n\nThree.\n";
        // Name the text being verified so identity passes and the build cause is isolated.
        report.provenance.chapter_source = SnapshotId::for_text(changed);
        assert_eq!(
            verify(
                &report,
                Some(&operation),
                Some(changed),
                Some(TRANSLATION),
                &ContextBudgetEngine
            ),
            Err(Uninterpretable::PartitionDiverged)
        );
    }

    #[test]
    fn a_pair_that_no_longer_aligns_is_reported_before_any_anchor() {
        let (mut report, operation) = fixture();
        let one = "Unu.\n";
        report.provenance.translation = SnapshotId::for_text(one);
        assert_eq!(
            verify(
                &report,
                Some(&operation),
                Some(SOURCE),
                Some(one),
                &ContextBudgetEngine
            ),
            Err(Uninterpretable::PairDiverged)
        );
    }

    #[test]
    fn a_stored_anchor_that_does_not_match_the_slice_is_refused() {
        let (mut report, operation) = fixture();
        // Same length, so the report still validates; the slice no longer contains this target.
        report.findings[0].anchor.target = "Xnu.".into();
        assert_eq!(
            verify(
                &report,
                Some(&operation),
                Some(SOURCE),
                Some(TRANSLATION),
                &ContextBudgetEngine
            ),
            Err(Uninterpretable::AnchorUnverifiable { batch: 0 })
        );
    }

    #[test]
    fn text_that_is_not_the_assessed_snapshot_is_refused() {
        let (report, operation) = fixture();
        // Same paragraph structure, different text: boundaries alone cannot catch this.
        assert_eq!(
            verify(
                &report,
                Some(&operation),
                Some(SOURCE),
                Some("Altu.\n\nDoi.\n"),
                &ContextBudgetEngine
            ),
            Err(Uninterpretable::WrongText)
        );
    }

    #[test]
    fn an_invalid_report_or_one_for_another_operation_is_refused() {
        let (mut invalid, operation) = fixture();
        invalid.format_version += 1;
        assert_eq!(
            verify(
                &invalid,
                Some(&operation),
                Some(SOURCE),
                Some(TRANSLATION),
                &ContextBudgetEngine
            ),
            Err(Uninterpretable::InvalidReport)
        );

        let (mut wrong_chapter, operation) = fixture();
        wrong_chapter.provenance.chapter = ChapterId::new();
        assert_eq!(
            verify(
                &wrong_chapter,
                Some(&operation),
                Some(SOURCE),
                Some(TRANSLATION),
                &ContextBudgetEngine
            ),
            Err(Uninterpretable::InvalidReport)
        );

        let (mut wrong_plan, operation) = fixture();
        wrong_plan.planned_batches = 2;
        assert_eq!(
            verify(
                &wrong_plan,
                Some(&operation),
                Some(SOURCE),
                Some(TRANSLATION),
                &ContextBudgetEngine
            ),
            Err(Uninterpretable::InvalidReport)
        );
    }

    #[test]
    fn the_fixture_translation_segments_identically() {
        assert_eq!(passages(SOURCE).len(), passages(TRANSLATION).len());
    }
}
