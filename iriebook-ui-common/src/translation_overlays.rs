//! One owned projection for editor overlays.
//!
//! Ranges are resolved here, once, from the same verified assessment view the panel reads and
//! from the same knowledge file the knowledge panel reads. The widget receives UTF-16 offsets and
//! accessible labels; it never searches the text, resolves a finding, or decides priority.

use crate::translation_assessment::{TranslationAssessmentService, navigation_range};
use anyhow::{Context, Result};
use iriebook::{
    managers::translation_knowledge::TranslationKnowledgeManager,
    utilities::{
        editorial::SnapshotId,
        translation_knowledge::{KnowledgeKind, KnowledgeStatus},
    },
};
use serde::Serialize;
use specta::Type;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Type)]
pub struct OverlaySpan {
    /// Stable within the snapshot: finding id or knowledge entry id plus occurrence.
    pub id: String,
    /// `finding | terminology`
    pub kind: String,
    /// `source | translation`
    pub side: String,
    /// UTF-16 offsets into the text identified by `snapshot_id`.
    pub start: u32,
    pub end: u32,
    /// Content identity of the side this span belongs to.
    pub snapshot_id: String,
    /// Accessible name; includes kind, text and the underlying applicability/disclosure.
    pub label: String,
    /// Rationale / source-to-preferred detail, never a second status source.
    pub detail: Option<String>,
    pub finding_id: Option<String>,
    pub knowledge_id: Option<String>,
    /// Findings only: `ready | no-suggestion | ambiguous | absent`.
    pub applicability: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct OverlayView {
    pub source_snapshot_id: String,
    pub translation_snapshot_id: String,
    pub spans: Vec<OverlaySpan>,
}

pub fn overlays(
    assessment: &TranslationAssessmentService,
    book_path: &str,
    library_path: &str,
    chapter: &str,
    source_text: &str,
    translation_text: &str,
) -> Result<OverlayView> {
    let edition = edition_path(book_path)?;
    let view = assessment.view(book_path, library_path, chapter, translation_text)?;
    let knowledge = TranslationKnowledgeManager.read(&edition)?;
    let mut spans = Vec::new();

    // Findings first. Their ranges are the same command-owned UTF-16 values the panel uses.
    if let Some(report) = &view.report {
        for finding in &report.findings {
            let (Some(start), Some(end)) = (finding.navigation_start, finding.navigation_end)
            else {
                continue;
            };
            spans.push(OverlaySpan {
                id: format!("finding:{}", finding.id),
                kind: "finding".into(),
                side: "translation".into(),
                start,
                end,
                snapshot_id: finding.snapshot_id.clone(),
                label: finding_label(finding),
                detail: Some(finding_detail(finding)),
                finding_id: Some(finding.id.clone()),
                knowledge_id: None,
                applicability: Some(finding.applicability.clone()),
            });
        }
    }

    // Terminology is resolved in the same projection. Findings outrank terminology on overlap;
    // that decision happens once here, not in either widget.
    if let Some(file) = knowledge {
        let findings: Vec<(String, u32, u32)> = spans
            .iter()
            .map(|span| (span.side.clone(), span.start, span.end))
            .collect();
        for entry in file
            .entries
            .iter()
            .filter(|entry| entry.status == KnowledgeStatus::Active)
        {
            let KnowledgeKind::Terminology(terminology) = &entry.kind else {
                continue;
            };
            for (side, text, term) in [
                ("source", source_text, terminology.source.as_str()),
                (
                    "translation",
                    translation_text,
                    terminology.preferred.as_str(),
                ),
            ] {
                for (start, end) in occurrences(text, term) {
                    let (Some(navigation_start), Some(navigation_end)) =
                        navigation_range(text, &(start..end))
                    else {
                        continue;
                    };
                    if findings
                        .iter()
                        .any(|(finding_side, finding_start, finding_end)| {
                            overlaps(
                                finding_side,
                                *finding_start,
                                *finding_end,
                                side,
                                navigation_start,
                                navigation_end,
                            )
                        })
                    {
                        continue;
                    }
                    spans.push(OverlaySpan {
                        id: format!("knowledge:{}:{}:{}", entry.id, side, navigation_start),
                        kind: "terminology".into(),
                        side: side.into(),
                        start: navigation_start,
                        end: navigation_end,
                        snapshot_id: SnapshotId::for_text(text).as_str().to_owned(),
                        label: format!(
                            "Terminology: {} (source: {})",
                            terminology.preferred, terminology.source
                        ),
                        detail: Some(entry.rationale.clone()),
                        finding_id: None,
                        knowledge_id: Some(entry.id.to_string()),
                        applicability: None,
                    });
                }
            }
        }
    }

    spans.sort_by(|left, right| {
        left.side
            .cmp(&right.side)
            .then(left.start.cmp(&right.start))
            .then(left.end.cmp(&right.end))
            .then(left.id.cmp(&right.id))
    });
    Ok(OverlayView {
        source_snapshot_id: SnapshotId::for_text(source_text).as_str().to_owned(),
        translation_snapshot_id: SnapshotId::for_text(translation_text).as_str().to_owned(),
        spans,
    })
}

fn finding_label(finding: &crate::translation_assessment::AssessmentFindingView) -> String {
    format!(
        "Assessment finding, {} {}. {} Applicability: {}.",
        finding.category,
        finding.severity,
        finding.target.as_deref().unwrap_or_default(),
        finding.applicability
    )
}

fn finding_detail(finding: &crate::translation_assessment::AssessmentFindingView) -> String {
    let mut detail = finding.rationale.clone();
    if let Some(suggestion) = &finding.suggestion {
        detail.push_str(" Suggestion: ");
        detail.push_str(suggestion);
    }
    detail
}

fn occurrences(text: &str, needle: &str) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(offset) = text[from..].find(needle) {
        let start = from + offset;
        let end = start + needle.len();
        found.push((start, end));
        from = end;
    }
    found
}

fn overlaps(
    left_side: &str,
    left_start: u32,
    left_end: u32,
    right_side: &str,
    right_start: u32,
    right_end: u32,
) -> bool {
    left_side == right_side && left_start < right_end && right_start < left_end
}

fn edition_path(book_path: &str) -> Result<std::path::PathBuf> {
    Path::new(book_path)
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .context("An edition manuscript path is required")
}
