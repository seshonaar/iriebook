//! Assessment findings: the model's input shape, the engine's resolved form, coverage and verdict.
//!
//! The model may only quote a target and say what it thinks is wrong. The engine resolves that
//! quote against the assessed translation exactly once, computes the surrounding context itself,
//! assigns the finding identity and binds it to its batch. Anything that cannot be structurally
//! verified is rejected, and a batch with a rejected finding does not count as covered. Coverage
//! and verdict are engine values; the model never supplies either.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Pre-release. A required field or a changed meaning bumps this; an incompatible report is
/// refused by version rather than guessed at.
pub const ASSESSMENT_FORMAT_VERSION: u32 = 1;

/// How much context the engine records on either side of a resolved target.
const CONTEXT_CHARS: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingCategory {
    Meaning,
    Omission,
    Addition,
    Voice,
    Terminology,
    Phrasing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

/// The engine's resolved anchor. The target is the model's quote; the span and context are the
/// engine's facts about the assessed translation.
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

/// Why a batch response was not usable. A batch with any of these does not count as covered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    Malformed(String),
    EmptyTarget { index: usize },
    EmptyRationale { index: usize },
    TargetAbsent { index: usize },
    TargetAmbiguous { index: usize, occurrences: usize },
}

/// What one batch contributed. A valid batch may legitimately contribute no findings; that is
/// a checked "nothing to report", not an absence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatchOutcome {
    Valid(Vec<Finding>),
    Invalid(Violation),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "coverage", rename_all = "snake_case")]
pub enum Coverage {
    Complete,
    Partial { batches: Vec<u32> },
}

/// Resolve one batch's response against the translation it assessed. Anything unverifiable
/// rejects the whole batch: a batch that silently dropped a finding would be a coverage lie.
pub fn resolve_batch(batch: u32, translation: &str, response: &str) -> BatchOutcome {
    let parsed: ModelResponse = match serde_json::from_str(response) {
        Ok(parsed) => parsed,
        Err(error) => return BatchOutcome::Invalid(Violation::Malformed(error.to_string())),
    };
    let mut findings = Vec::with_capacity(parsed.findings.len());
    for (index, finding) in parsed.findings.into_iter().enumerate() {
        if finding.target.trim().is_empty() {
            return BatchOutcome::Invalid(Violation::EmptyTarget { index });
        }
        if finding.rationale.trim().is_empty() {
            return BatchOutcome::Invalid(Violation::EmptyRationale { index });
        }
        let occurrences = translation.match_indices(&finding.target).count();
        if occurrences == 0 {
            return BatchOutcome::Invalid(Violation::TargetAbsent { index });
        }
        if occurrences > 1 {
            return BatchOutcome::Invalid(Violation::TargetAmbiguous { index, occurrences });
        }
        let start = translation
            .find(&finding.target)
            .expect("a unique occurrence has a find position");
        let end = start + finding.target.len();
        findings.push(Finding {
            id: Uuid::new_v4(),
            batch,
            category: finding.category,
            severity: finding.severity,
            anchor: ResolvedAnchor {
                target: finding.target,
                start,
                end,
                context_before: context_before(translation, start),
                context_after: context_after(translation, end),
            },
            rationale: finding.rationale,
            suggestion: finding.suggestion,
        });
    }
    BatchOutcome::Valid(findings)
}

/// Coverage from the batches that did not contribute. Complete means every planned batch
/// produced a usable response; a partial report names the batches that did not.
pub fn coverage(planned: u32, invalid: &[u32]) -> Coverage {
    if invalid.is_empty() {
        Coverage::Complete
    } else {
        let mut batches = invalid.to_vec();
        batches.sort_unstable();
        batches.dedup();
        debug_assert!(batches.iter().all(|batch| *batch < planned));
        Coverage::Partial { batches }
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

fn context_before(translation: &str, start: usize) -> String {
    let mut from = start.saturating_sub(CONTEXT_CHARS);
    while from < start && !translation.is_char_boundary(from) {
        from += 1;
    }
    translation[from..start].to_owned()
}

fn context_after(translation: &str, end: usize) -> String {
    let mut to = (end + CONTEXT_CHARS).min(translation.len());
    while to > end && !translation.is_char_boundary(to) {
        to -= 1;
    }
    translation[end..to].to_owned()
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
        assert!(matches!(outcome, BatchOutcome::Invalid(Violation::Malformed(_))));
    }

    #[test]
    fn an_absent_or_ambiguous_target_rejects_the_batch() {
        assert_eq!(
            resolve_batch(0, "Ana walked.", &response("ran", Severity::Minor)),
            BatchOutcome::Invalid(Violation::TargetAbsent { index: 0 })
        );
        assert_eq!(
            resolve_batch(0, "Ana and Ana walked.", &response("Ana", Severity::Minor)),
            BatchOutcome::Invalid(Violation::TargetAmbiguous {
                index: 0,
                occurrences: 2
            })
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
    fn coverage_names_invalid_batches_and_partial_has_no_verdict() {
        let coverage = coverage(3, &[2, 2]);
        assert_eq!(coverage, Coverage::Partial { batches: vec![2] });
        assert_eq!(verdict(&coverage, &[]), None);
        assert_eq!(
            verdict(&Coverage::Complete, &[]),
            Some(Verdict::Acceptable)
        );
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
}
