//! Source freshness and chapter coverage projections.
//!
//! Coverage is an editorial fact about a chapter, not a property of an operation. The
//! projection is derived from the covered source, the last adopted observation, and the
//! explicit resolution ledger; it never advances coverage by itself.

use super::{
    editorial::SnapshotId,
    source_evolution::{SourceChange, SourceResolutionKind},
    translation_chapters::ChapterId,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceCoverageStatus {
    /// No explicit adopted observation exists yet. Unknown is not current.
    Unknown,
    /// The covered source equals the observed source and every change is resolved.
    Current,
    /// The sources differ, or changes are resolved but the chapter has not been accepted
    /// against the observation. Resolving a change alone never advances coverage.
    Stale,
}

/// One source change in a chapter's projection, with its explicit resolution when one
/// exists. The change itself remains derived evidence; only the resolution is durable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceChangeCoverage {
    pub change: SourceChange,
    pub resolution: Option<SourceResolutionKind>,
}

impl SourceChangeCoverage {
    pub fn is_resolved(&self) -> bool {
        self.resolution.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChapterSourceCoverage {
    pub chapter: ChapterId,
    pub covered_source: SnapshotId,
    pub observed_source: Option<SnapshotId>,
    pub status: SourceCoverageStatus,
    /// The chapter is retained from an earlier observed structure. Its source comparison
    /// describes that last observation; structural resolution is a separate decision.
    pub retained: bool,
    pub changes: Vec<SourceChangeCoverage>,
}

impl ChapterSourceCoverage {
    pub fn unresolved(&self) -> impl Iterator<Item = &SourceChange> {
        self.changes
            .iter()
            .filter(|change| !change.is_resolved())
            .map(|change| &change.change)
    }

    pub fn unresolved_count(&self) -> usize {
        self.unresolved().count()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceCoverageReport {
    pub chapters: Vec<ChapterSourceCoverage>,
}

impl SourceCoverageReport {
    pub fn current_count(&self) -> usize {
        self.chapters
            .iter()
            .filter(|chapter| chapter.status == SourceCoverageStatus::Current)
            .count()
    }

    pub fn stale_count(&self) -> usize {
        self.chapters
            .iter()
            .filter(|chapter| chapter.status == SourceCoverageStatus::Stale)
            .count()
    }

    pub fn unknown_count(&self) -> usize {
        self.chapters
            .iter()
            .filter(|chapter| chapter.status == SourceCoverageStatus::Unknown)
            .count()
    }
}
