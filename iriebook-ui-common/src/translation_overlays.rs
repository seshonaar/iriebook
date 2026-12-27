//! One owned projection for editor overlays.
//!
//! Ranges are resolved here, once, from the same verified assessment view the panel reads and
//! from the source-update proposal service. The widget receives UTF-16 offsets and accessible
//! labels; it never searches the text, resolves a finding, or decides priority.

use crate::translation_assessment::{TranslationAssessmentService, navigation_range};
use crate::translation_source_update::TranslationSourceUpdateService;
use anyhow::Result;
use iriebook::{
    engines::validation::quote_diagnostics::{QuoteIssueFamily, QuoteIssueRole, diagnose},
    utilities::editorial::SnapshotId,
};
use serde::Serialize;
use specta::Type;

/// Declared overlay priority. A new kind is inserted here once; the widget never ranks.
const OVERLAY_PRIORITY: [&str; 3] = ["finding", "quote", "source_update"];

#[derive(Debug, Clone, Serialize, Type)]
pub struct OverlaySpan {
    /// Stable within the snapshot: finding id, quote span or source-update change id.
    pub id: String,
    /// `finding | quote | source_update`
    pub kind: String,
    /// `source | translation`
    pub side: String,
    /// UTF-16 offsets into the text identified by `snapshot_id`.
    pub start: u32,
    pub end: u32,
    /// Content identity of the side this span belongs to.
    pub snapshot_id: String,
    /// Finding rationale, quote context or source-update rationale, never a status source.
    pub detail: Option<String>,
    /// Finding suggestion as content; the presentation layer supplies the connector.
    pub suggested_text: Option<String>,
    pub finding_id: Option<String>,
    /// Source-update proposal facts. `kind == "source_update"` only.
    pub change_id: Option<String>,
    pub action: Option<String>,
    pub target_state: Option<String>,
    /// Findings only: structured facts the presentation layer composes into its i18n sentence.
    pub category: Option<String>,
    pub severity: Option<String>,
    pub target: Option<String>,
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
    overlays_with_source(
        assessment,
        None,
        book_path,
        library_path,
        chapter,
        source_text,
        translation_text,
    )
}

pub fn overlays_with_source(
    assessment: &TranslationAssessmentService,
    source_updates: Option<&TranslationSourceUpdateService>,
    book_path: &str,
    library_path: &str,
    chapter: &str,
    source_text: &str,
    translation_text: &str,
) -> Result<OverlayView> {
    // This reuses the panel's full projection. If overlay fetches become frequent, narrow this to
    // the latest verified report plus its findings instead of listing/inspecting every operation.
    let view = assessment.view(book_path, library_path, chapter, translation_text)?;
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
                detail: Some(finding.rationale.clone()),
                suggested_text: finding.suggestion.clone(),
                finding_id: Some(finding.id.clone()),
                change_id: None,
                action: None,
                target_state: None,
                category: Some(finding.category.clone()),
                severity: Some(finding.severity.clone()),
                target: finding.target.clone(),
                applicability: Some(finding.applicability.clone()),
            });
        }
    }

    // Quote diagnostics use the same saved/current chapter text as the rest of this projection.
    // Single-quote policy is language-dependent, so the book-level structure check owns those;
    // double-quote marks are never language-dependent and can always be highlighted here.
    for issue in diagnose(translation_text)
        .into_iter()
        .filter(|issue| issue.family == QuoteIssueFamily::Double)
    {
        let (start, end) = navigation_range(translation_text, &(issue.start..issue.end));
        let (Some(start), Some(end)) = (start, end) else {
            continue;
        };
        let kind = quote_kind(issue.role);
        spans.push(OverlaySpan {
            id: format!("quote:{kind}:{start}:{end}"),
            kind: "quote".into(),
            side: "translation".into(),
            start,
            end,
            snapshot_id: SnapshotId::for_text(translation_text).as_str().to_owned(),
            detail: Some(issue.context),
            suggested_text: None,
            finding_id: None,
            change_id: None,
            action: None,
            target_state: None,
            category: None,
            severity: None,
            target: Some(kind.into()),
            applicability: None,
        });
    }

    // Source-update targets are the same engine-resolved locations the proposal panel shows.
    // They are a separate overlay kind, ranked below findings and quotes.
    if let Some(service) = source_updates
        && let Some(proposal) = service.proposal(book_path, chapter)?
        && proposal.working_snapshot == SnapshotId::for_text(translation_text).as_str()
    {
        for change in proposal.changes {
            let Some(edit) = change.edit else { continue };
            if edit.target_state != "ready" {
                continue;
            }
            let (Some(start), Some(end)) = (edit.navigation_start, edit.navigation_end) else {
                continue;
            };
            spans.push(OverlaySpan {
                id: format!("source_update:{}", change.id),
                kind: "source_update".into(),
                side: "translation".into(),
                start,
                end,
                snapshot_id: SnapshotId::for_text(translation_text).as_str().to_owned(),
                detail: edit.rationale.clone(),
                suggested_text: edit.replacement.clone(),
                finding_id: None,
                change_id: Some(change.id),
                action: Some(edit.action),
                target_state: Some(edit.target_state),
                category: None,
                severity: None,
                target: None,
                applicability: None,
            });
        }
    }

    let spans = resolve_priority(spans);
    Ok(OverlayView {
        source_snapshot_id: SnapshotId::for_text(source_text).as_str().to_owned(),
        translation_snapshot_id: SnapshotId::for_text(translation_text).as_str().to_owned(),
        spans,
    })
}

fn quote_kind(role: QuoteIssueRole) -> &'static str {
    match role {
        QuoteIssueRole::Opening => "double_opening",
        QuoteIssueRole::Closing => "double_closing",
    }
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
