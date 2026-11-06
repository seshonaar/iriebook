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

/// Declared overlay priority. A new kind is inserted here once; the widget never ranks.
const OVERLAY_PRIORITY: [&str; 2] = ["finding", "terminology"];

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
    /// Rationale / source-to-preferred detail, never a second status source.
    pub detail: Option<String>,
    pub finding_id: Option<String>,
    pub knowledge_id: Option<String>,
    /// Findings only: structured facts the presentation layer composes into its i18n sentence.
    pub category: Option<String>,
    pub severity: Option<String>,
    pub target: Option<String>,
    /// Findings only: `ready | no-suggestion | ambiguous | absent`.
    pub applicability: Option<String>,
    /// Terminology only: structured source and preferred forms.
    pub source_term: Option<String>,
    pub preferred: Option<String>,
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
    // This reuses the panel's full projection. If overlay fetches become frequent, narrow this to
    // the latest verified report plus its findings instead of listing/inspecting every operation.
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
                detail: Some(finding_detail(finding)),
                finding_id: Some(finding.id.clone()),
                knowledge_id: None,
                category: Some(finding.category.clone()),
                severity: Some(finding.severity.clone()),
                target: finding.target.clone(),
                applicability: Some(finding.applicability.clone()),
                source_term: None,
                preferred: None,
            });
        }
    }

    // Terminology is resolved in the same projection. Findings outrank terminology on overlap;
    // that decision happens once here, not in either widget.
    if let Some(file) = knowledge {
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
                    spans.push(OverlaySpan {
                        id: format!("knowledge:{}:{}:{}", entry.id, side, navigation_start),
                        kind: "terminology".into(),
                        side: side.into(),
                        start: navigation_start,
                        end: navigation_end,
                        snapshot_id: SnapshotId::for_text(text).as_str().to_owned(),
                        detail: Some(entry.rationale.clone()),
                        finding_id: None,
                        knowledge_id: Some(entry.id.to_string()),
                        category: None,
                        severity: None,
                        target: None,
                        applicability: None,
                        source_term: Some(terminology.source.clone()),
                        preferred: Some(terminology.preferred.clone()),
                    });
                }
            }
        }
    }

    let spans = resolve_priority(spans);
    Ok(OverlayView {
        source_snapshot_id: SnapshotId::for_text(source_text).as_str().to_owned(),
        translation_snapshot_id: SnapshotId::for_text(translation_text).as_str().to_owned(),
        spans,
    })
}

fn finding_detail(finding: &crate::translation_assessment::AssessmentFindingView) -> String {
    let mut detail = finding.rationale.clone();
    if let Some(suggestion) = &finding.suggestion {
        detail.push_str(" Suggestion: ");
        detail.push_str(suggestion);
    }
    detail
}

/// Every non-overlapping occurrence is a separate highlight. A highlight is not an edit
/// target, so there is no "which occurrence" decision to make; the span id carries the
/// entry, side and start so each mark remains uniquely identified.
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

fn priority(kind: &str) -> usize {
    OVERLAY_PRIORITY
        .iter()
        .position(|candidate| *candidate == kind)
        .unwrap_or(usize::MAX)
}

fn resolve_priority(mut spans: Vec<OverlaySpan>) -> Vec<OverlaySpan> {
    spans.sort_by(|left, right| {
        priority(&left.kind)
            .cmp(&priority(&right.kind))
            .then(left.side.cmp(&right.side))
            .then(left.start.cmp(&right.start))
            .then(left.end.cmp(&right.end))
            .then(left.id.cmp(&right.id))
    });
    let mut accepted: Vec<OverlaySpan> = Vec::new();
    for span in spans {
        let suppressed = accepted.iter().any(|existing| {
            existing.side == span.side
                && priority(&existing.kind) < priority(&span.kind)
                && overlaps(existing, &span)
        });
        if !suppressed {
            accepted.push(span);
        }
    }
    accepted.sort_by(|left, right| {
        left.side
            .cmp(&right.side)
            .then(left.start.cmp(&right.start))
            .then(left.end.cmp(&right.end))
            .then(left.id.cmp(&right.id))
    });
    accepted
}

fn overlaps(left: &OverlaySpan, right: &OverlaySpan) -> bool {
    left.start < right.end && right.start < left.end
}

fn edition_path(book_path: &str) -> Result<std::path::PathBuf> {
    Path::new(book_path)
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .context("An edition manuscript path is required")
}
