//! Assessment findings: the model's input shape, the engine's resolved form, coverage and verdict.
//!
//! The model may only quote a target and say what it thinks is wrong. The engine resolves that
//! quote against the assessed translation exactly once, computes the surrounding context itself,
//! assigns the finding identity and binds it to its batch. Anything that cannot be structurally
//! verified is rejected, and a batch with a rejected finding does not count as covered. Coverage
//! and verdict are engine values; the model never supplies either.

use crate::utilities::{
    chapter_operations::{ModelProvenance, OperationBudget, OperationId},
    editorial::SnapshotId,
    translation::{EditionId, LanguageTag},
    translation_chapters::ChapterId,
};
use anyhow::{Result, ensure};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Pre-release. A required field or a changed meaning bumps this; an incompatible report is
/// refused by version rather than guessed at.
pub const ASSESSMENT_FORMAT_VERSION: u32 = 1;

/// Identity of the assessment prompt policy. Recorded with a report, so a report made under an
/// older policy is distinguishable from one made under the current rules.
pub const ASSESSMENT_PROMPT: &str = "assessment_prompt/v1";

/// How much current text is recorded or shown on either side of a resolved target. Bytes, not
/// characters: the same window is used by the recorded anchor and the application preview.
const CONTEXT_BYTES: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingCategory {
    Meaning,
    Omission,
    Addition,
    Voice,
    Terminology,
    Phrasing,
}

/// The declaration order **is** the severity order (`Minor < Major < Critical`), because `Ord`
/// is derived from it. Consolidation takes the maximum, so reordering these variants would
/// silently change which reading survives a duplicate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Minor,
    Major,
    Critical,
}

/// The chapter-level verdict. Computed by the engine from coverage and severities; never read
/// from a model response.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Acceptable,
    NeedsAttention,
    SeriousIssues,
}

/// What the model is allowed to return. No snapshot, no span, no id, no verdict, no coverage:
/// those are the engine's, and accepting them from the model would be an unchecked claim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelFinding {
    pub category: FindingCategory,
    pub severity: Severity,
    /// Exact text the finding is about. The engine requires it to occur exactly once.
    pub target: String,
    pub rationale: String,
    #[serde(default)]
    pub suggestion: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelResponse {
    pub findings: Vec<ModelFinding>,
}

/// The engine's resolved anchor. `start` and `end` are byte offsets into the **batch**
/// translation text handed to [`resolve_batch`], not into the chapter. Consolidation must not
/// move a finding to another batch without recomputing them, and a surface must slice the batch
/// text with these offsets rather than the whole chapter translation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedAnchor {
    pub target: String,
    pub start: usize,
    pub end: usize,
    pub context_before: String,
    pub context_after: String,
}

/// A finding the engine can vouch for: it parsed, its target resolved exactly once, and it is
/// bound to the batch it came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    pub id: Uuid,
    pub batch: u32,
    pub category: FindingCategory,
    pub severity: Severity,
    pub anchor: ResolvedAnchor,
    pub rationale: String,
    pub suggestion: Option<String>,
}

/// Why a response or finding was unusable. A batch with a violation is not fully covered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    Malformed(String),
    OutputLimit,
    EmptyTarget { index: usize },
    EmptyRationale { index: usize },
    TargetAbsent { index: usize },
    TargetAmbiguous { index: usize },
}

/// What one batch contributed. A valid batch may legitimately contribute no findings; that is
/// a checked "nothing to report", not an absence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatchOutcome {
    Valid(Vec<Finding>),
    Partial {
        findings: Vec<Finding>,
        rejected: Vec<Violation>,
    },
    Invalid(Violation),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "coverage", rename_all = "snake_case")]
pub enum Coverage {
    Complete,
    Partial { batches: Vec<u32> },
}

/// Resolve one batch's response against the translation it assessed. Unverifiable findings
/// do not contribute edits or complete coverage.
pub fn resolve_batch(batch: u32, translation: &str, response: &str) -> BatchOutcome {
    let parsed: ModelResponse = match serde_json::from_str(response) {
        Ok(parsed) => parsed,
        Err(error) => return BatchOutcome::Invalid(Violation::Malformed(error.to_string())),
    };
    resolve_findings(batch, translation, parsed.findings.into_iter().map(Ok))
}

pub(crate) fn resolve_findings(
    batch: u32,
    translation: &str,
    model_findings: impl IntoIterator<Item = std::result::Result<ModelFinding, Violation>>,
) -> BatchOutcome {
    let mut findings = Vec::new();
    let mut rejected = Vec::new();
    for (index, finding) in model_findings.into_iter().enumerate() {
        match finding.and_then(|finding| resolve_finding(batch, translation, index, finding)) {
            Ok(finding) => findings.push(finding),
            Err(violation) => rejected.push(violation),
        }
    }
    if rejected.is_empty() {
        BatchOutcome::Valid(findings)
    } else {
        BatchOutcome::Partial { findings, rejected }
    }
}

fn resolve_finding(
    batch: u32,
    translation: &str,
    index: usize,
    finding: ModelFinding,
) -> std::result::Result<Finding, Violation> {
    if finding.target.trim().is_empty() {
        return Err(Violation::EmptyTarget { index });
    }
    if finding.rationale.trim().is_empty() {
        return Err(Violation::EmptyRationale { index });
    }
    let start = translation
        .find(&finding.target)
        .ok_or(Violation::TargetAbsent { index })?;
    // `find == rfind` also catches overlapping occurrences such as "aa" in "aaa".
    if translation.rfind(&finding.target) != Some(start) {
        return Err(Violation::TargetAmbiguous { index });
    }
    let end = start + finding.target.len();
    let (context_before, context_after) = context_around(translation, start, end);
    Ok(Finding {
        id: Uuid::new_v4(),
        batch,
        category: finding.category,
        severity: finding.severity,
        anchor: ResolvedAnchor {
            target: finding.target,
            start,
            end,
            context_before,
            context_after,
        },
        rationale: finding.rationale,
        suggestion: finding.suggestion,
    })
}

/// Coverage from the plan's count and the outcomes that exist. Every index in `0..planned` must
/// have a valid outcome; a missing outcome is **not covered**, so a truncated slice from a
/// cancelled or failed run names its missing batches instead of declaring complete. Extra
/// outcomes beyond the plan are ignored. `Complete` therefore means every planned batch
/// contributed, which is now a fact the function can check rather than a caller's promise.
pub fn coverage(planned: u32, outcomes: &[BatchOutcome]) -> Coverage {
    let invalid: Vec<u32> = (0..planned)
        .filter(|index| !matches!(outcomes.get(*index as usize), Some(BatchOutcome::Valid(_))))
        .collect();
    if invalid.is_empty() {
        Coverage::Complete
    } else {
        Coverage::Partial { batches: invalid }
    }
}

/// The verdict is a function of coverage and severities, never a model claim. Partial coverage
/// has no reassuring verdict at all; complete coverage with no findings is acceptable; any
/// critical finding is serious; anything else needs attention.
pub fn verdict(coverage: &Coverage, findings: &[Finding]) -> Option<Verdict> {
    if !matches!(coverage, Coverage::Complete) {
        return None;
    }
    if findings.is_empty() {
        return Some(Verdict::Acceptable);
    }
    if findings
        .iter()
        .any(|finding| finding.severity == Severity::Critical)
    {
        return Some(Verdict::SeriousIssues);
    }
    Some(Verdict::NeedsAttention)
}

/// The evidence a live assessment should still match. It is derived from current state, never
/// stored on the report; the report names the same inputs in its provenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssessmentEvidence {
    pub chapter_source: SnapshotId,
    pub translation: SnapshotId,
    pub instructions: Option<SnapshotId>,
    pub knowledge: Option<SnapshotId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangedAssessmentFact {
    ChapterSource,
    Translation,
    Instructions,
    Knowledge,
}

/// Which assessed facts moved. Outdated is not invalid: findings stay readable and each one's
/// applicability is checked separately.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssessmentStaleness {
    changed: Vec<ChangedAssessmentFact>,
}

impl AssessmentStaleness {
    pub fn current() -> Self {
        Self {
            changed: Vec::new(),
        }
    }

    pub fn is_stale(&self) -> bool {
        !self.changed.is_empty()
    }

    pub fn changed(&self) -> &[ChangedAssessmentFact] {
        &self.changed
    }
}

pub fn staleness(report: &AssessmentReport, current: &AssessmentEvidence) -> AssessmentStaleness {
    let mut changed = Vec::new();
    if report.provenance.chapter_source != current.chapter_source {
        changed.push(ChangedAssessmentFact::ChapterSource);
    }
    if report.provenance.translation != current.translation {
        changed.push(ChangedAssessmentFact::Translation);
    }
    if report.provenance.instructions != current.instructions {
        changed.push(ChangedAssessmentFact::Instructions);
    }
    if report.provenance.knowledge != current.knowledge {
        changed.push(ChangedAssessmentFact::Knowledge);
    }
    AssessmentStaleness { changed }
}

/// The newest report for one chapter by creation time, with the operation id as a deterministic
/// tie-break. File times are never consulted; creation is a fact in the report.
pub fn latest_report(
    reports: &[AssessmentReport],
    chapter: ChapterId,
) -> Option<&AssessmentReport> {
    reports
        .iter()
        .filter(|report| report.provenance.chapter == chapter)
        .max_by_key(|report| (report.provenance.created_at, report.provenance.operation))
}

/// The recorded and previewed context share one slicing rule, not only one size.
pub(crate) fn context_around(text: &str, start: usize, end: usize) -> (String, String) {
    (context_before(text, start), context_after(text, end))
}

fn context_before(translation: &str, start: usize) -> String {
    let mut from = start.saturating_sub(CONTEXT_BYTES);
    while from < start && !translation.is_char_boundary(from) {
        from += 1;
    }
    translation[from..start].to_owned()
}

fn context_after(translation: &str, end: usize) -> String {
    let mut to = (end + CONTEXT_BYTES).min(translation.len());
    while to > end && !translation.is_char_boundary(to) {
        to -= 1;
    }
    translation[end..to].to_owned()
}

/// What an assessment was made from. The report binds itself to its operation and its assessed
/// evidence, so it can be interpreted without ambient state: the operation supplies the batch
/// scopes, the snapshots supply the text those scopes address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssessmentProvenance {
    pub operation: OperationId,
    pub edition_id: EditionId,
    pub chapter: ChapterId,
    pub model: ModelProvenance,
    pub budget: OperationBudget,
    pub source_manuscript: SnapshotId,
    pub chapter_source: SnapshotId,
    pub translation: SnapshotId,
    pub instructions: Option<SnapshotId>,
    pub knowledge: Option<SnapshotId>,
    /// The language pair the assessment read and the language its rationales were written in.
    /// Findings such as voice and terminology are meaningful only under these.
    pub source_language: String,
    pub target_language: String,
    pub review_language: String,
    /// Identity of the prompt policy the findings were produced under.
    pub prompt: String,
    pub created_at: DateTime<Utc>,
}

impl AssessmentProvenance {
    fn validate(&self) -> Result<()> {
        ensure!(
            !self.operation.is_nil(),
            "Assessment needs a real operation"
        );
        ensure!(!self.edition_id.is_nil(), "Assessment needs a real edition");
        ensure!(!self.chapter.is_nil(), "Assessment needs a real chapter");
        self.model.validate()?;
        self.budget.validate()?;
        for (label, language) in [
            ("source", &self.source_language),
            ("target", &self.target_language),
            ("review", &self.review_language),
        ] {
            LanguageTag::parse(language).map_err(|error| {
                anyhow::anyhow!("Assessment provenance {label} language: {error}")
            })?;
        }
        ensure!(
            !self.prompt.trim().is_empty(),
            "Assessment provenance needs a prompt identity"
        );
        Ok(())
    }
}

/// The chapter-level report: the engine's consolidated result. It owns its format version and
/// validates that its verdict follows from its own coverage and findings, so a durable report
/// cannot carry a reassuring value its facts do not support.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssessmentReport {
    pub format_version: u32,
    pub provenance: AssessmentProvenance,
    pub planned_batches: u32,
    pub coverage: Coverage,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    output_limited_batches: Vec<u32>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    rejected_findings: std::collections::BTreeMap<u32, u32>,
    pub verdict: Option<Verdict>,
    /// Crate-visible on purpose. A surface outside this crate can read the report's provenance,
    /// coverage and verdict, but the only findings it can render are the ones `verify` re-anchored
    /// against durable text. Serde is unaffected: the durable shape still carries them.
    pub(crate) findings: Vec<Finding>,
}

impl AssessmentReport {
    /// Consolidate the batches that contributed. Findings stay in batch order and keep their
    /// batch-relative anchors; duplicates within one batch (same span, category and rationale)
    /// collapse to one. No model call is involved, and no finding is moved between batches.
    pub fn consolidate(
        mut provenance: AssessmentProvenance,
        planned: u32,
        outcomes: &[BatchOutcome],
    ) -> Self {
        // The prompt identity is a build fact, not a caller input: this build produced these
        // findings, so this build stamps the policy they were made under.
        provenance.prompt = self::ASSESSMENT_PROMPT.to_string();
        let coverage = coverage(planned, outcomes);
        let output_limited_batches = outcomes
            .iter()
            .take(planned as usize)
            .enumerate()
            .filter(|(_, outcome)| matches!(outcome, BatchOutcome::Invalid(Violation::OutputLimit)))
            .map(|(index, _)| index as u32)
            .collect();
        let rejected_findings = outcomes
            .iter()
            .take(planned as usize)
            .enumerate()
            .filter_map(|(index, outcome)| match outcome {
                BatchOutcome::Partial { rejected, .. } => Some((
                    index as u32,
                    u32::try_from(rejected.len()).unwrap_or(u32::MAX),
                )),
                _ => None,
            })
            .collect();
        let findings: Vec<Finding> = outcomes
            .iter()
            .take(planned as usize)
            .flat_map(|outcome| match outcome {
                BatchOutcome::Valid(findings) | BatchOutcome::Partial { findings, .. } => {
                    findings.as_slice()
                }
                BatchOutcome::Invalid(_) => &[],
            })
            .cloned()
            .collect();
        let findings = Self::merge_findings(findings);
        let verdict = verdict(&coverage, &findings);
        Self {
            format_version: ASSESSMENT_FORMAT_VERSION,
            provenance,
            planned_batches: planned,
            coverage,
            output_limited_batches,
            rejected_findings,
            verdict,
            findings,
        }
    }

    fn merge_findings(mut findings: Vec<Finding>) -> Vec<Finding> {
        // Identity includes category and rationale so identical findings are adjacent, and the
        // merge takes the highest severity. Severity is the only input to SeriousIssues; letting
        // list order decide it would under-report the one direction that matters.
        findings.sort_by(|a, b| {
            (
                a.batch,
                a.anchor.start,
                a.anchor.end,
                a.category,
                a.rationale.as_str(),
            )
                .cmp(&(
                    b.batch,
                    b.anchor.start,
                    b.anchor.end,
                    b.category,
                    b.rationale.as_str(),
                ))
        });
        let mut merged: Vec<Finding> = Vec::with_capacity(findings.len());
        for finding in findings {
            if let Some(last) = merged.last_mut()
                && last.batch == finding.batch
                && last.category == finding.category
                && last.anchor.start == finding.anchor.start
                && last.anchor.end == finding.anchor.end
                && last.rationale == finding.rationale
            {
                // Keep a finding the resolver actually produced rather than mixing one
                // resolution's severity with another's id or suggestion.
                if finding.severity > last.severity {
                    *last = finding;
                }
                continue;
            }
            merged.push(finding);
        }
        merged
    }

    pub fn output_limited_batches(&self) -> &[u32] {
        &self.output_limited_batches
    }

    pub fn rejected_finding_count(&self) -> u32 {
        self.rejected_findings
            .values()
            .copied()
            .fold(0, u32::saturating_add)
    }

    pub(crate) fn recoverable_batches(&self) -> Vec<u32> {
        match &self.coverage {
            Coverage::Complete => Vec::new(),
            Coverage::Partial { batches } => batches
                .iter()
                .copied()
                .filter(|batch| {
                    !self.rejected_findings.contains_key(batch)
                        && !self.output_limited_batches.contains(batch)
                })
                .collect(),
        }
    }

    /// Older reports discarded an entire batch on the first bad anchor. A read can enrich
    /// that report from the original response with stable finding IDs, without rewriting it.
    pub(crate) fn restore_partial_batch(&mut self, batch: u32, outcome: BatchOutcome) -> bool {
        if self.rejected_findings.contains_key(&batch) {
            return false;
        }
        let BatchOutcome::Partial { findings, rejected } = outcome else {
            return false;
        };
        self.rejected_findings
            .insert(batch, u32::try_from(rejected.len()).unwrap_or(u32::MAX));
        let operation = self.provenance.operation;
        let mut findings = Self::merge_findings(findings);
        for finding in &mut findings {
            let name = format!(
                "iriebook:assessment:{operation}:{batch}:{}:{}:{:?}:{}",
                finding.anchor.start, finding.anchor.end, finding.category, finding.rationale,
            );
            finding.id = Uuid::new_v5(&Uuid::NAMESPACE_OID, name.as_bytes());
        }
        self.findings.extend(findings);
        self.findings
            .sort_by_key(|finding| (finding.batch, finding.anchor.start, finding.anchor.end));
        true
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.format_version == ASSESSMENT_FORMAT_VERSION,
            "Unsupported assessment format {}; this build understands {}",
            self.format_version,
            ASSESSMENT_FORMAT_VERSION
        );
        self.provenance.validate()?;
        ensure!(
            self.planned_batches >= 1,
            "An assessment plan needs at least one batch"
        );
        let mut ids = std::collections::HashSet::new();
        for finding in &self.findings {
            ensure!(
                ids.insert(finding.id),
                "A report cannot repeat a finding identity"
            );
            ensure!(
                finding.batch < self.planned_batches,
                "Finding batch {} is outside the plan",
                finding.batch
            );
            ensure!(
                finding.anchor.start < finding.anchor.end,
                "A finding anchor must cover a non-empty span"
            );
            ensure!(
                finding.anchor.end - finding.anchor.start == finding.anchor.target.len(),
                "A finding anchor span must match its target length"
            );
            ensure!(
                !finding.anchor.target.trim().is_empty(),
                "A finding anchor needs a target"
            );
            ensure!(
                !finding.rationale.trim().is_empty(),
                "A finding needs a rationale"
            );
        }
        if let Coverage::Partial { batches } = &self.coverage {
            ensure!(
                !batches.is_empty(),
                "Partial coverage must name the batches that were not fully verified"
            );
            ensure!(
                batches.iter().all(|batch| *batch < self.planned_batches),
                "Partial coverage names a batch outside the plan"
            );
            ensure!(
                self.output_limited_batches
                    .iter()
                    .all(|batch| batches.contains(batch))
                    && self
                        .output_limited_batches
                        .windows(2)
                        .all(|pair| pair[0] < pair[1]),
                "Output-limited batches must be unique, ordered, and uncovered"
            );
            for finding in &self.findings {
                ensure!(
                    !batches.contains(&finding.batch)
                        || self.rejected_findings.contains_key(&finding.batch),
                    "A finding cannot come from an uncovered batch"
                );
            }
            ensure!(
                self.rejected_findings
                    .iter()
                    .all(|(batch, count)| *count > 0
                        && batches.contains(batch)
                        && !self.output_limited_batches.contains(batch)),
                "Rejected findings must name a partially verified batch"
            );
        } else {
            ensure!(
                self.output_limited_batches.is_empty(),
                "Complete coverage cannot have output-limited batches"
            );
            ensure!(
                self.rejected_findings.is_empty(),
                "Complete coverage cannot have rejected findings"
            );
        }
        ensure!(
            self.verdict == verdict(&self.coverage, &self.findings),
            "The report verdict does not follow from its coverage and findings"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(target: &str, severity: Severity) -> String {
        format!(
            r#"{{"findings":[{{"category":"meaning","severity":"{}","target":"{}","rationale":"The sense shifted.","suggestion":"Use the earlier wording."}}]}}"#,
            match severity {
                Severity::Minor => "minor",
                Severity::Major => "major",
                Severity::Critical => "critical",
            },
            target
        )
    }

    #[test]
    fn a_unique_target_is_resolved_and_context_is_the_engines() {
        let translation = "Ana walked home. The village was quiet.";
        let outcome = resolve_batch(0, translation, &response("walked home", Severity::Major));
        let BatchOutcome::Valid(findings) = outcome else {
            panic!("expected a valid batch: {outcome:?}");
        };
        assert_eq!(findings.len(), 1);
        let finding = &findings[0];
        assert_eq!(finding.batch, 0);
        assert_eq!(finding.anchor.target, "walked home");
        assert_eq!(
            &translation[finding.anchor.start..finding.anchor.end],
            "walked home"
        );
        assert_eq!(finding.anchor.context_before, "Ana ");
        assert_eq!(finding.anchor.context_after, ". The village was quiet.");
    }

    #[test]
    fn unknown_fields_are_refused_rather_than_ignored() {
        let outcome = resolve_batch(
            0,
            "Ana walked home.",
            r#"{"findings":[{"category":"meaning","severity":"minor","target":"Ana","rationale":"x","snapshot":"claim"}]}"#,
        );
        assert!(matches!(
            outcome,
            BatchOutcome::Invalid(Violation::Malformed(_))
        ));
    }

    #[test]
    fn an_absent_or_ambiguous_target_leaves_the_batch_partial() {
        assert_eq!(
            resolve_batch(0, "Ana walked.", &response("ran", Severity::Minor)),
            BatchOutcome::Partial {
                findings: vec![],
                rejected: vec![Violation::TargetAbsent { index: 0 }]
            }
        );
        assert_eq!(
            resolve_batch(0, "Ana and Ana walked.", &response("Ana", Severity::Minor)),
            BatchOutcome::Partial {
                findings: vec![],
                rejected: vec![Violation::TargetAmbiguous { index: 0 }]
            }
        );
        // Overlapping occurrences: a non-overlapping match count would call this unique.
        assert_eq!(
            resolve_batch(0, "aaa", &response("aa", Severity::Minor)),
            BatchOutcome::Partial {
                findings: vec![],
                rejected: vec![Violation::TargetAmbiguous { index: 0 }]
            }
        );
    }

    #[test]
    fn a_batch_may_legitimately_report_nothing() {
        assert_eq!(
            resolve_batch(0, "Ana walked.", r#"{"findings":[]}"#),
            BatchOutcome::Valid(Vec::new())
        );
    }

    #[test]
    fn coverage_is_derived_from_the_plan_and_every_outcome() {
        let valid = || BatchOutcome::Valid(Vec::new());
        let invalid = || BatchOutcome::Invalid(Violation::Malformed("no response".into()));

        let partial = coverage(3, &[valid(), valid(), invalid()]);
        assert_eq!(partial, Coverage::Partial { batches: vec![2] });
        assert_eq!(verdict(&partial, &[]), None);

        // A truncated slice from a cancelled or failed run is partial, not complete.
        assert_eq!(
            coverage(3, &[valid(), valid()]),
            Coverage::Partial { batches: vec![2] }
        );
        assert_eq!(coverage(2, &[valid(), valid()]), Coverage::Complete);
        // Outcomes beyond the plan are not part of the chapter's coverage.
        assert_eq!(
            coverage(2, &[valid(), valid(), invalid()]),
            Coverage::Complete
        );
        assert_eq!(verdict(&Coverage::Complete, &[]), Some(Verdict::Acceptable));
    }

    #[test]
    fn a_critical_finding_outranks_every_other_severity() {
        let BatchOutcome::Valid(findings) =
            resolve_batch(0, "Ana walked.", &response("Ana", Severity::Critical))
        else {
            panic!("expected a valid batch");
        };
        assert_eq!(
            verdict(&Coverage::Complete, &findings),
            Some(Verdict::SeriousIssues)
        );
    }

    #[test]
    fn any_non_critical_finding_needs_attention() {
        let BatchOutcome::Valid(findings) =
            resolve_batch(0, "Ana walked.", &response("Ana", Severity::Minor))
        else {
            panic!("expected a valid batch");
        };
        assert_eq!(
            verdict(&Coverage::Complete, &findings),
            Some(Verdict::NeedsAttention)
        );
    }

    fn provenance() -> AssessmentProvenance {
        AssessmentProvenance {
            operation: OperationId::new(),
            edition_id: EditionId::new(),
            chapter: ChapterId::new(),
            model: ModelProvenance::new("openrouter", "example/model").unwrap(),
            budget: OperationBudget {
                context_window: 8192,
                reserved_output: 400,
                safety_headroom: 200,
                protocol_overhead: 50,
                reasoning_effort: crate::utilities::chapter_operations::ReasoningEffort::None,
            },
            source_manuscript: SnapshotId::for_text("manuscript"),
            chapter_source: SnapshotId::for_text("source"),
            translation: SnapshotId::for_text("translation"),
            instructions: None,
            knowledge: None,
            source_language: "ro".into(),
            target_language: "en".into(),
            review_language: "en".into(),
            prompt: self::ASSESSMENT_PROMPT.into(),
            created_at: Utc::now(),
        }
    }

    fn finding(batch: u32, target: &str, category: FindingCategory, severity: Severity) -> Finding {
        Finding {
            id: Uuid::new_v4(),
            batch,
            category,
            severity,
            anchor: ResolvedAnchor {
                target: target.to_string(),
                start: 0,
                end: target.len(),
                context_before: String::new(),
                context_after: String::new(),
            },
            rationale: "because".into(),
            suggestion: None,
        }
    }

    #[test]
    fn consolidation_merges_valid_batches_and_names_the_invalid_one() {
        let outcomes = vec![
            BatchOutcome::Valid(vec![finding(
                0,
                "a",
                FindingCategory::Meaning,
                Severity::Major,
            )]),
            BatchOutcome::Invalid(Violation::Malformed("no response".into())),
            BatchOutcome::Valid(vec![finding(
                2,
                "b",
                FindingCategory::Phrasing,
                Severity::Minor,
            )]),
        ];
        let report = AssessmentReport::consolidate(provenance(), 3, &outcomes);
        assert_eq!(report.coverage, Coverage::Partial { batches: vec![1] });
        assert_eq!(report.verdict, None);
        assert_eq!(report.findings.len(), 2);
        assert_eq!(report.findings[0].batch, 0);
        assert_eq!(report.findings[1].batch, 2);
        report.validate().unwrap();
    }

    #[test]
    fn duplicate_findings_within_a_batch_collapse_to_one() {
        let duplicate = finding(0, "a", FindingCategory::Voice, Severity::Minor);
        let report = AssessmentReport::consolidate(
            provenance(),
            1,
            &[BatchOutcome::Valid(vec![duplicate.clone(), duplicate])],
        );
        assert_eq!(report.findings.len(), 1);
        assert_eq!(report.verdict, Some(Verdict::NeedsAttention));
        report.validate().unwrap();
    }

    #[test]
    fn a_complete_clean_report_is_acceptable_and_validates() {
        let report =
            AssessmentReport::consolidate(provenance(), 1, &[BatchOutcome::Valid(Vec::new())]);
        assert_eq!(report.coverage, Coverage::Complete);
        assert_eq!(report.verdict, Some(Verdict::Acceptable));
        report.validate().unwrap();
    }

    #[test]
    fn a_partial_report_cannot_carry_a_verdict() {
        let mut report = AssessmentReport::consolidate(
            provenance(),
            2,
            &[
                BatchOutcome::Valid(Vec::new()),
                BatchOutcome::Invalid(Violation::Malformed("no response".into())),
            ],
        );
        report.verdict = Some(Verdict::NeedsAttention);
        let error = report.validate().unwrap_err();
        assert!(
            error.to_string().contains("verdict does not follow"),
            "{error}"
        );
    }

    #[test]
    fn a_version_or_a_verdict_that_does_not_follow_is_refused() {
        let mut report =
            AssessmentReport::consolidate(provenance(), 1, &[BatchOutcome::Valid(Vec::new())]);
        report.format_version = ASSESSMENT_FORMAT_VERSION + 1;
        assert!(report.validate().is_err());

        let mut report =
            AssessmentReport::consolidate(provenance(), 1, &[BatchOutcome::Valid(Vec::new())]);
        report.verdict = Some(Verdict::NeedsAttention);
        assert!(report.validate().is_err());
    }

    #[test]
    fn a_finding_cannot_come_from_an_uncovered_batch_or_outside_the_plan() {
        let mut report = AssessmentReport::consolidate(
            provenance(),
            2,
            &[
                BatchOutcome::Valid(Vec::new()),
                BatchOutcome::Invalid(Violation::Malformed("no response".into())),
            ],
        );
        report
            .findings
            .push(finding(1, "a", FindingCategory::Meaning, Severity::Major));
        assert!(report.validate().is_err());

        let mut report =
            AssessmentReport::consolidate(provenance(), 1, &[BatchOutcome::Valid(Vec::new())]);
        report
            .findings
            .push(finding(7, "a", FindingCategory::Meaning, Severity::Major));
        assert!(report.validate().is_err());
    }

    #[test]
    fn duplicate_findings_take_the_highest_severity() {
        let minor = finding(0, "a", FindingCategory::Meaning, Severity::Minor);
        let mut critical = minor.clone();
        critical.id = Uuid::new_v4();
        critical.severity = Severity::Critical;
        let critical_id = critical.id;
        let report = AssessmentReport::consolidate(
            provenance(),
            1,
            &[BatchOutcome::Valid(vec![minor, critical])],
        );
        assert_eq!(report.findings.len(), 1);
        assert_eq!(report.findings[0].severity, Severity::Critical);
        assert_eq!(report.findings[0].id, critical_id);
        assert_eq!(report.verdict, Some(Verdict::SeriousIssues));
        report.validate().unwrap();
    }

    #[test]
    fn validate_refuses_a_span_that_does_not_match_its_target() {
        let mut report = AssessmentReport::consolidate(
            provenance(),
            1,
            &[BatchOutcome::Valid(vec![finding(
                0,
                "abc",
                FindingCategory::Meaning,
                Severity::Minor,
            )])],
        );
        report.findings[0].anchor.end += 1;
        let error = report.validate().unwrap_err();
        assert!(error.to_string().contains("span must match"), "{error}");
    }

    #[test]
    fn validate_refuses_a_repeated_finding_identity() {
        let finding = finding(0, "abc", FindingCategory::Meaning, Severity::Minor);
        let mut report = AssessmentReport::consolidate(
            provenance(),
            1,
            &[BatchOutcome::Valid(vec![finding.clone()])],
        );
        report.findings.push(finding);
        let error = report.validate().unwrap_err();
        assert!(error.to_string().contains("repeat"), "{error}");
    }

    #[test]
    fn provenance_calls_the_shared_model_budget_and_framing_rules() {
        let mut invalid_model = provenance();
        invalid_model.model.provider = "http://example.com".into();
        assert!(invalid_model.validate().is_err());

        let mut invalid_budget = provenance();
        invalid_budget.budget.context_window = 1;
        assert!(invalid_budget.validate().is_err());

        let mut missing_language = provenance();
        missing_language.source_language.clear();
        assert!(missing_language.validate().is_err());

        let mut missing_prompt = provenance();
        missing_prompt.prompt.clear();
        assert!(missing_prompt.validate().is_err());
    }

    #[test]
    fn the_build_stamps_the_prompt_identity_rather_than_the_caller() {
        let mut stale = provenance();
        stale.prompt = "assessment_prompt/stale".into();
        let report = AssessmentReport::consolidate(stale, 1, &[BatchOutcome::Valid(Vec::new())]);
        assert_eq!(report.provenance.prompt, self::ASSESSMENT_PROMPT);
        report.validate().unwrap();
    }

    fn report_with(provenance: AssessmentProvenance) -> AssessmentReport {
        AssessmentReport::consolidate(provenance, 1, &[BatchOutcome::Valid(Vec::new())])
    }

    #[test]
    fn staleness_names_every_changed_fact() {
        let report = report_with(provenance());
        let evidence = AssessmentEvidence {
            chapter_source: report.provenance.chapter_source.clone(),
            translation: report.provenance.translation.clone(),
            instructions: report.provenance.instructions.clone(),
            knowledge: report.provenance.knowledge.clone(),
        };
        assert!(!staleness(&report, &evidence).is_stale());

        let mut changed = evidence.clone();
        changed.translation = SnapshotId::for_text("other translation");
        assert_eq!(
            staleness(&report, &changed).changed(),
            &[ChangedAssessmentFact::Translation]
        );

        let mut changed = evidence.clone();
        changed.chapter_source = SnapshotId::for_text("other source");
        changed.instructions = Some(SnapshotId::for_text("new guidance"));
        changed.knowledge = Some(SnapshotId::for_text("new knowledge"));
        assert_eq!(
            staleness(&report, &changed).changed(),
            &[
                ChangedAssessmentFact::ChapterSource,
                ChangedAssessmentFact::Instructions,
                ChangedAssessmentFact::Knowledge
            ]
        );
    }

    #[test]
    fn latest_report_is_creation_ordered_and_chapter_scoped() {
        let chapter = ChapterId::new();
        let mut older = provenance();
        older.chapter = chapter;
        older.created_at = Utc::now() - chrono::Duration::minutes(5);
        let older = report_with(older);
        let mut newer = provenance();
        newer.chapter = chapter;
        newer.created_at = Utc::now();
        let newer = report_with(newer);
        let mut elsewhere = provenance();
        elsewhere.chapter = ChapterId::new();
        elsewhere.created_at = Utc::now() + chrono::Duration::minutes(5);
        let elsewhere = report_with(elsewhere);

        let reports = vec![older, newer, elsewhere];
        let latest = latest_report(&reports, chapter).unwrap();
        assert_eq!(latest.provenance.operation, reports[1].provenance.operation);
        assert!(latest_report(&reports, ChapterId::new()).is_none());
    }

    #[test]
    fn equal_creation_times_are_tie_broken_by_operation_identity() {
        let chapter = ChapterId::new();
        let created_at = Utc::now();
        let mut first = provenance();
        first.chapter = chapter;
        first.created_at = created_at;
        let first = report_with(first);
        let mut second = provenance();
        second.chapter = chapter;
        second.created_at = created_at;
        let second = report_with(second);

        let expected = first.provenance.operation.max(second.provenance.operation);
        let reports = vec![first, second];
        let latest = latest_report(&reports, chapter).unwrap();
        assert_eq!(latest.provenance.operation, expected);

        // The winner does not depend on the slice order.
        let reversed: Vec<_> = reports.into_iter().rev().collect();
        assert_eq!(
            latest_report(&reversed, chapter)
                .unwrap()
                .provenance
                .operation,
            expected
        );
    }
}
