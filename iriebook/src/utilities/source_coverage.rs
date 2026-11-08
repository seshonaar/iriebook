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
    /// The chapter is explicitly retired from publication. It keeps wording and history.
    pub retired: bool,
    pub changes: Vec<SourceChangeCoverage>,
}

impl ChapterSourceCoverage {
    pub fn is_published(&self) -> bool {
        !self.retired
    }

    /// Stale, active chapters with at least one unresolved source change. A separator-only
    /// snapshot delta, or a chapter whose changes are all resolved but not yet advanced,
    /// is still stale but needs no narrow update. One eligibility rule shared by the
    /// report and every presentation surface.
    pub fn is_affected(&self) -> bool {
        self.status == SourceCoverageStatus::Stale
            && !self.retained
            && self.is_published()
            && self.unresolved_count() > 0
    }

    /// Only a retained, published chapter may be retired.
    pub fn can_retire(&self) -> bool {
        self.retained && self.is_published()
    }

    /// Any retired chapter may be restored, including one adoption made active again.
    pub fn can_restore(&self) -> bool {
        self.retired
    }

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
    pub fn count(&self, status: SourceCoverageStatus) -> usize {
        self.chapters
            .iter()
            .filter(|chapter| chapter.status == status)
            .count()
    }

    pub fn current_count(&self) -> usize {
        self.count(SourceCoverageStatus::Current)
    }

    pub fn stale_count(&self) -> usize {
        self.count(SourceCoverageStatus::Stale)
    }

    pub fn unknown_count(&self) -> usize {
        self.count(SourceCoverageStatus::Unknown)
    }

    /// Stale, active chapters that need a narrow source update.
    pub fn affected(&self) -> impl Iterator<Item = &ChapterSourceCoverage> {
        self.chapters.iter().filter(|chapter| chapter.is_affected())
    }

    /// Retained chapters awaiting an explicit keep/retire decision.
    pub fn retained(&self) -> impl Iterator<Item = &ChapterSourceCoverage> {
        self.chapters
            .iter()
            .filter(|chapter| chapter.retained && chapter.is_published())
    }

    /// Retired chapters, active or retained, so restoring one is always discoverable.
    pub fn retired(&self) -> impl Iterator<Item = &ChapterSourceCoverage> {
        self.chapters.iter().filter(|chapter| chapter.retired)
    }
}
