//! Build result vocabulary shared by batch publish and Google Docs sync.
//!
//! A build always describes what actually happened: which formats were produced, which
//! validation findings blocked it, or which failure stopped it. Callers own their own extra
//! steps (for example downloading a manuscript) and must not turn a blocked build into a
//! download failure.

use iriebook::managers::ebook_publication::PublicationResult;
use iriebook::utilities::publication_findings::{
    ValidationFinding, ValidationFindingKind, ValidationFindingRole,
};
use iriebook::utilities::types::PublicationOptions;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::Path;

/// Word analysis statistics for UI display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct WordAnalysisStats {
    /// Total words in document
    #[specta(type = u32)]
    pub total_words: usize,
    /// Unique words after filtering
    #[specta(type = u32)]
    pub unique_words: usize,
    /// Number of stopwords excluded
    #[specta(type = u32)]
    pub excluded_count: usize,
    /// Top words with their counts (up to 100)
    #[specta(type = Vec<(String, u32)>)]
    pub top_words: Vec<(String, usize)>,
}

/// Where the manuscript that was built came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum BuildSourceView {
    Local,
    GoogleDocs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum BuildFormatView {
    Epub,
    Pdf,
    #[serde(rename = "azw3")]
    Azw3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum BuildFindingKindView {
    UnmatchedDoubleQuote,
    UnmatchedSingleQuote,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum BuildFindingRoleView {
    Opening,
    Closing,
}

/// One validation finding, shaped for presentation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct BuildFindingView {
    pub kind: BuildFindingKindView,
    pub role: BuildFindingRoleView,
    /// One-based line in the manuscript that was validated.
    #[specta(type = u32)]
    pub line: usize,
    /// One-based character column in that manuscript.
    #[specta(type = u32)]
    pub column: usize,
    /// Trimmed excerpt around the mark.
    pub context: String,
    /// Character offset of the mark inside `context`.
    #[specta(type = u32)]
    pub context_mark_offset: usize,
    pub mark: String,
}

/// What the build produced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum BuildOutcomeView {
    /// Every requested format that the pipeline could produce exists.
    Built,
    /// Validation refused the manuscript before any output was generated.
    Blocked { findings: Vec<BuildFindingView> },
    /// The pipeline stopped for a reason other than quote validation.
    Failed,
}

impl BuildOutcomeView {
    pub fn is_built(&self) -> bool {
        matches!(self, Self::Built)
    }

    pub fn is_blocked(&self) -> bool {
        matches!(self, Self::Blocked { .. })
    }

    pub fn needs_attention(&self) -> bool {
        !self.is_built()
    }
}

/// Honest description of one build attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct BuildReportView {
    pub book_path: String,
    pub book_name: String,
    pub source: BuildSourceView,
    pub requested: PublicationOptions,
    pub produced: Vec<BuildFormatView>,
    pub outcome: BuildOutcomeView,
    /// Human summary for the log and for surfaces that only show text.
    pub message: String,
    pub word_stats: Option<WordAnalysisStats>,
    pub output_path: Option<String>,
}

impl BuildReportView {
    pub fn failed(
        book_path: &Path,
        requested: PublicationOptions,
        message: impl Into<String>,
    ) -> Self {
        let message = message.into();
        Self {
            book_path: book_path.to_string_lossy().into_owned(),
            book_name: book_name_for(book_path),
            source: BuildSourceView::Local,
            requested: requested.normalized(),
            produced: Vec::new(),
            outcome: BuildOutcomeView::Failed,
            message,
            word_stats: None,
            output_path: None,
        }
    }
}

/// File stem used when the caller has no better display name.
pub fn book_name_for(book_path: &Path) -> String {
    book_path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Formats whose files the pipeline actually wrote.
pub(crate) fn produced_formats(result: &PublicationResult) -> Vec<BuildFormatView> {
    let mut produced = Vec::new();
    if result.epub_output_path.is_some() {
        produced.push(BuildFormatView::Epub);
    }
    if result.pdf_output_path.is_some() {
        produced.push(BuildFormatView::Pdf);
    }
    if result.azw3_output_path.is_some() {
        produced.push(BuildFormatView::Azw3);
    }
    produced
}

pub(crate) fn outcome_from_result(result: &PublicationResult) -> BuildOutcomeView {
    if result.validation_passed {
        return BuildOutcomeView::Built;
    }
    BuildOutcomeView::Blocked {
        findings: result
            .validation_findings
            .iter()
            .map(finding_view)
            .collect(),
    }
}

fn finding_view(finding: &ValidationFinding) -> BuildFindingView {
    BuildFindingView {
        kind: match finding.kind {
            ValidationFindingKind::UnmatchedDoubleQuote => {
                BuildFindingKindView::UnmatchedDoubleQuote
            }
            ValidationFindingKind::UnmatchedSingleQuote => {
                BuildFindingKindView::UnmatchedSingleQuote
            }
        },
        role: match finding.role {
            ValidationFindingRole::Opening => BuildFindingRoleView::Opening,
            ValidationFindingRole::Closing => BuildFindingRoleView::Closing,
        },
        line: finding.line,
        column: finding.column,
        context: finding.context.clone(),
        context_mark_offset: finding.context_mark_offset,
        mark: finding.mark.to_string(),
    }
}

#[cfg(test)]
#[path = "build_report_tests.rs"]
mod tests;
