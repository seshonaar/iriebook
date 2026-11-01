//! Structural validation of generated text.
//!
//! This engine answers one question only: does the response have the shape the plan asked
//! for? It checks passage framing and coverage, and protects structure that translation must
//! not damage (code fences, inline code, links, footnote labels, headings).
//!
//! It deliberately makes **no semantic claim**. A structurally valid response can still be a
//! poor translation, and this type never says otherwise.

use crate::engines::translation::protocol;
use serde::{Deserialize, Serialize};

/// The only scope this engine claims. Named so no caller can read it as fidelity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidationScope {
    StructureOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    EmptyResponse,
    MissingPassage,
    DuplicatePassage,
    UnexpectedPassage,
    OutOfOrderPassage,
    EmptyPassage,
    UnbalancedCodeFence,
    UnbalancedInlineCode,
    ProtectedReferenceChanged,
    HeadingStructureChanged,
}

/// One structural reason the response cannot be accepted as complete.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidationFinding {
    pub kind: FindingKind,
    pub passage: Option<u32>,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum ValidationVerdict {
    Accepted { passage_count: u32 },
    Rejected { findings: Vec<ValidationFinding> },
}

/// A verdict is a value, not an error: the manager must decide, and cannot swallow it as a
/// failed function call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidationReport {
    pub scope: ValidationScope,
    pub verdict: ValidationVerdict,
}

impl ValidationReport {
    pub fn accepted(&self) -> bool {
        matches!(self.verdict, ValidationVerdict::Accepted { .. })
    }

    pub fn findings(&self) -> &[ValidationFinding] {
        match &self.verdict {
            ValidationVerdict::Accepted { .. } => &[],
            ValidationVerdict::Rejected { findings } => findings,
        }
    }

    /// Short, safe summary for a batch failure detail. Never includes response text.
    pub fn summary(&self) -> String {
        match &self.verdict {
            ValidationVerdict::Accepted { passage_count } => {
                format!("Structurally complete: {passage_count} passages")
            }
            ValidationVerdict::Rejected { findings } => {
                let kinds: Vec<String> = findings
                    .iter()
                    .map(|finding| match finding.passage {
                        Some(passage) => format!("{:?} (passage {passage})", finding.kind),
                        None => format!("{:?}", finding.kind),
                    })
                    .collect();
                format!(
                    "Structural validation rejected the response: {}. The output is retained \
                     for inspection or an explicit retry.",
                    kinds.join(", ")
                )
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidationRequest<'a> {
    /// Passage number and source text exactly as they were sent, in order. One slice, so a
    /// mismatched pair cannot be represented and cannot panic the engine.
    pub passages: &'a [(u32, &'a str)],
    pub response: &'a str,
}

/// Stateless engine implementation.
#[derive(Debug, Default, Clone, Copy)]
pub struct StructuralValidator;

impl crate::engines::traits::TranslationValidationEngine for StructuralValidator {
    fn validate(&self, request: &ValidationRequest<'_>) -> ValidationReport {
        validate(request)
    }
}

/// Validate one batch response against the passages it was asked to translate.
pub fn validate(request: &ValidationRequest<'_>) -> ValidationReport {
    let rejected = |findings: Vec<ValidationFinding>| ValidationReport {
        scope: ValidationScope::StructureOnly,
        verdict: ValidationVerdict::Rejected { findings },
    };

    if request.response.trim().is_empty() {
        return rejected(vec![ValidationFinding {
            kind: FindingKind::EmptyResponse,
            passage: None,
            detail: "The response contained no text".into(),
        }]);
    }

    let expected: Vec<u32> = request.passages.iter().map(|(index, _)| *index).collect();
    let parsed = parse_frames(request.response);
    if parsed.is_empty() {
        return rejected(vec![ValidationFinding {
            kind: FindingKind::MissingPassage,
            passage: None,
            detail: "No PASSAGE frames were returned; passages cannot be attributed".into(),
        }]);
    }

    let mut findings = Vec::new();
    let mut seen: Vec<u32> = Vec::new();
    for (index, text) in &parsed {
        if !expected.contains(index) {
            findings.push(ValidationFinding {
                kind: FindingKind::UnexpectedPassage,
                passage: Some(*index),
                detail: "The response contained a passage that was not requested".into(),
            });
        } else if seen.contains(index) {
            findings.push(ValidationFinding {
                kind: FindingKind::DuplicatePassage,
                passage: Some(*index),
                detail: "The response repeated a passage".into(),
            });
        } else {
            seen.push(*index);
        }
        if text.trim().is_empty() {
            findings.push(ValidationFinding {
                kind: FindingKind::EmptyPassage,
                passage: Some(*index),
                detail: "The passage was returned empty".into(),
            });
        }
    }
    for wanted in &expected {
        if !seen.contains(wanted) {
            findings.push(ValidationFinding {
                kind: FindingKind::MissingPassage,
                passage: Some(*wanted),
                detail: "The response did not include this passage".into(),
            });
        }
    }
    // Order matters: the manager assembles chapters from these in sequence.
    let ordered: Vec<u32> = parsed.iter().map(|(index, _)| *index).collect();
    let expected_order: Vec<u32> = expected
        .iter()
        .copied()
        .filter(|index| ordered.contains(index))
        .collect();
    if ordered != expected_order {
        findings.push(ValidationFinding {
            kind: FindingKind::OutOfOrderPassage,
            passage: None,
            detail: "Passages were returned out of order".into(),
        });
    }

    for (index, translation) in &parsed {
        let Some(source) = request
            .passages
            .iter()
            .find(|(number, _)| number == index)
            .map(|(_, source)| *source)
        else {
            continue;
        };
        findings.extend(structure_findings(*index, source, translation));
    }

    if findings.is_empty() {
        ValidationReport {
            scope: ValidationScope::StructureOnly,
            verdict: ValidationVerdict::Accepted {
                passage_count: parsed.len() as u32,
            },
        }
    } else {
        rejected(findings)
    }
}

/// Structural protection only. Nothing here judges meaning.
fn structure_findings(index: u32, source: &str, translation: &str) -> Vec<ValidationFinding> {
    let mut findings = Vec::new();
    let push = |kind: FindingKind, detail: &str| ValidationFinding {
        kind,
        passage: Some(index),
        detail: detail.into(),
    };

    if fence_count(source) != fence_count(translation)
        || !fence_count(translation).is_multiple_of(2)
    {
        findings.push(push(
            FindingKind::UnbalancedCodeFence,
            "Code fences do not match the source",
        ));
    }
    if inline_backticks(source) != inline_backticks(translation) {
        findings.push(push(
            FindingKind::UnbalancedInlineCode,
            "Inline code markers do not match the source",
        ));
    }
    if sorted(targets(source)) != sorted(targets(translation)) {
        findings.push(push(
            FindingKind::ProtectedReferenceChanged,
            "Link, image or footnote targets changed",
        ));
    }
    if heading_count(source) != heading_count(translation) {
        findings.push(push(
            FindingKind::HeadingStructureChanged,
            "Heading structure changed",
        ));
    }
    findings
}

/// `(index, text)` pairs in the order they appeared. Malformed frames are ignored here so
/// coverage findings explain them, rather than a parser error hiding the reason.
fn parse_frames(text: &str) -> Vec<(u32, &str)> {
    let mut frames = Vec::new();
    let mut cursor = 0usize;
    while let Some(open_at) = text[cursor..].find(protocol::PASSAGE_OPEN) {
        let open_at = cursor + open_at;
        let number_start = open_at + protocol::PASSAGE_OPEN.len();
        let Some(number_end) = text[number_start..].find(protocol::FRAME_END) else {
            break;
        };
        let number_end = number_start + number_end;
        let Ok(index) = text[number_start..number_end].trim().parse::<u32>() else {
            cursor = number_end;
            continue;
        };
        let body_start = number_end + protocol::FRAME_END.len();
        let close_marker = protocol::close(index);
        let Some(body_end) = text[body_start..].find(&close_marker) else {
            cursor = body_start;
            continue;
        };
        frames.push((index, &text[body_start..body_start + body_end]));
        cursor = body_start + body_end + close_marker.len();
    }
    frames
}

fn fence_count(text: &str) -> usize {
    text.lines()
        .filter(|line| line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~"))
        .count()
}

fn inline_backticks(text: &str) -> usize {
    text.lines()
        .filter(|line| {
            !line.trim_start().starts_with("```") && !line.trim_start().starts_with("~~~")
        })
        .map(|line| line.matches('`').count())
        .sum()
}

/// Protected destinations: Markdown link/image targets and footnote labels. Order is ignored
/// because translation may legitimately reorder clauses; presence and identity are not.
fn targets(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let bytes = text.as_bytes();
    let mut index = 0usize;
    while index + 1 < bytes.len() {
        // `](target)` for links and images.
        if bytes[index] == b']'
            && bytes[index + 1] == b'('
            && let Some(end) = text[index + 2..].find(')')
        {
            found.push(text[index + 2..index + 2 + end].trim().to_string());
            index = index + 2 + end;
            continue;
        }
        // `[^label]` footnote references and definitions.
        if bytes[index] == b'['
            && bytes[index + 1] == b'^'
            && let Some(end) = text[index + 2..].find(']')
        {
            found.push(format!("^{}", &text[index + 2..index + 2 + end]));
            index = index + 2 + end;
            continue;
        }
        index += 1;
    }
    found
}

fn sorted(mut values: Vec<String>) -> Vec<String> {
    values.sort();
    values
}

fn heading_count(text: &str) -> usize {
    text.lines()
        .filter(|line| {
            let trimmed = line.trim_start();
            trimmed.starts_with('#') && trimmed.chars().take_while(|c| *c == '#').count() <= 6
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn framed(index: u32, body: &str) -> String {
        format!("<<<PASSAGE {index}>>>\n{body}\n<<<END PASSAGE {index}>>>\n")
    }

    fn report(source: &[&str], expected: &[u32], response: &str) -> ValidationReport {
        let passages: Vec<(u32, &str)> = expected
            .iter()
            .copied()
            .zip(source.iter().copied())
            .collect();
        validate(&ValidationRequest {
            passages: &passages,
            response,
        })
    }

    #[test]
    fn a_well_framed_response_is_accepted() {
        let response = framed(0, "Tradus unu.") + &framed(1, "Tradus doi.");
        let report = report(&["One.", "Two."], &[0, 1], &response);
        assert!(report.accepted());
        assert_eq!(report.scope, ValidationScope::StructureOnly);
    }

    #[test]
    fn a_missing_passage_is_rejected() {
        let report = report(&["One.", "Two."], &[0, 1], &framed(0, "Doar unu."));
        assert!(!report.accepted());
        assert!(
            report
                .findings()
                .iter()
                .any(|finding| finding.kind == FindingKind::MissingPassage)
        );
    }

    #[test]
    fn an_empty_response_is_rejected_rather_than_treated_as_finished() {
        let report = report(&["One."], &[0], "   \n");
        assert!(!report.accepted());
        assert_eq!(report.findings()[0].kind, FindingKind::EmptyResponse);
    }

    #[test]
    fn dropped_link_targets_are_rejected_but_reordered_clauses_are_not() {
        let source = "See [the map](https://example.com/map) and [notes](https://example.com/n).";
        let reordered = framed(
            0,
            "Vezi [notele](https://example.com/n), apoi [harta](https://example.com/map).",
        );
        assert!(report(&[source], &[0], &reordered).accepted());
        let dropped = framed(0, "Vezi [harta](https://example.com/map).");
        assert!(!report(&[source], &[0], &dropped).accepted());
    }

    #[test]
    fn broken_code_structure_is_rejected() {
        let source = "Text.\n\n```rust\nfn main() {}\n```\n";
        let broken = framed(0, "Text.\n\n```rust\nfn main() {}\n");
        assert!(!report(&[source], &[0], &broken).accepted());
    }

    #[test]
    fn the_report_never_claims_semantic_fidelity() {
        let report = report(
            &["One."],
            &[0],
            &framed(0, "Completely different meaning.").to_string(),
        );
        assert!(report.accepted());
        assert_eq!(report.scope, ValidationScope::StructureOnly);
    }
}
