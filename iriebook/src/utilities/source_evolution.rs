//! Source-change values shared across layers.
//!
//! This module owns the vocabulary of a source change, not the diff algorithm. The
//! deterministic paragraph diff lives in the engine layer; storage and managers consume
//! these values without re-deriving them.

use super::{
    chapter_operations::OperationId,
    editorial::SnapshotId,
    hash::{Sha256Digest, is_lowercase_sha256},
};
use anyhow::{Result, ensure};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Identity of the paragraph-diff algorithm. Recorded with plans so a build that
/// would derive different changes cannot silently resume an older attempt.
pub const SOURCE_CHANGE_ALGORITHM: &str = "paragraph_diff/v1";

/// Stable identity of one source change. Content-derived, never a list position.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SourceChangeId(String);

impl SourceChangeId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SourceChangeId {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self> {
        ensure!(
            is_lowercase_sha256(&value),
            "Source change identity must be a lowercase SHA-256 content hash"
        );
        Ok(Self(value))
    }
}

impl std::fmt::Display for SourceChangeId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<SourceChangeId> for String {
    fn from(value: SourceChangeId) -> Self {
        value.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceChangeKind {
    Insert,
    Replace,
    Delete,
}

/// The kind of explicit evidence that resolved one source change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceResolutionKind {
    Applied,
    Manual,
    NoChangeNeeded,
}

/// One explicit resolution in a chapter's source-resolution ledger. A resolution is
/// evidence for a particular working text; coverage advancement revalidates it rather
/// than treating presence in the ledger as a permanent claim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SourceResolution {
    Applied {
        change: SourceChangeId,
        working: SnapshotId,
        resolved_at: DateTime<Utc>,
        operation: OperationId,
    },
    Manual {
        change: SourceChangeId,
        working: SnapshotId,
        resolved_at: DateTime<Utc>,
        rationale: String,
    },
    NoChangeNeeded {
        change: SourceChangeId,
        working: SnapshotId,
        resolved_at: DateTime<Utc>,
        rationale: String,
    },
}

impl SourceResolution {
    pub fn change(&self) -> &SourceChangeId {
        match self {
            Self::Applied { change, .. }
            | Self::Manual { change, .. }
            | Self::NoChangeNeeded { change, .. } => change,
        }
    }

    pub fn working(&self) -> &SnapshotId {
        match self {
            Self::Applied { working, .. }
            | Self::Manual { working, .. }
            | Self::NoChangeNeeded { working, .. } => working,
        }
    }

    pub fn kind(&self) -> SourceResolutionKind {
        match self {
            Self::Applied { .. } => SourceResolutionKind::Applied,
            Self::Manual { .. } => SourceResolutionKind::Manual,
            Self::NoChangeNeeded { .. } => SourceResolutionKind::NoChangeNeeded,
        }
    }

    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Applied { operation, .. } => ensure!(
                !operation.is_nil(),
                "An applied source resolution must name its operation"
            ),
            Self::Manual { rationale, .. } | Self::NoChangeNeeded { rationale, .. } => {
                ensure!(
                    !rationale.trim().is_empty(),
                    "A manual source resolution must carry a rationale"
                );
            }
        }
        Ok(())
    }
}

impl SourceChangeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Insert => "insert",
            Self::Replace => "replace",
            Self::Delete => "delete",
        }
    }
}

/// A byte range in one captured source snapshot. An insertion point or a deletion
/// target is represented by an empty span whose `start == end`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceSpan {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

impl SourceSpan {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.start <= self.end,
            "A source span cannot end before it starts"
        );
        ensure!(
            self.text.len() == self.end - self.start,
            "A source span's text must match its byte range"
        );
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

/// One contiguous source-region change. Adjacent changed paragraphs are one region, so
/// the region is not necessarily one paragraph. The old and new spans always exist; one
/// side is an empty point for insertions and deletions. Ranges are into the respective
/// captured source snapshot, never into rendered or re-serialized Markdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceChange {
    pub id: SourceChangeId,
    pub kind: SourceChangeKind,
    pub old: SourceSpan,
    pub new: SourceSpan,
}

impl SourceChange {
    pub fn validate(&self) -> Result<()> {
        self.old.validate()?;
        self.new.validate()?;
        match self.kind {
            SourceChangeKind::Insert => ensure!(
                self.old.is_empty() && !self.new.is_empty(),
                "An insertion must add text at an empty old span"
            ),
            SourceChangeKind::Replace => ensure!(
                !self.old.is_empty() && !self.new.is_empty(),
                "A replacement must name non-empty old and new spans"
            ),
            SourceChangeKind::Delete => ensure!(
                !self.old.is_empty() && self.new.is_empty(),
                "A deletion must remove text and leave an empty new span"
            ),
        }
        Ok(())
    }
}

/// Ordered changes between two captured source snapshots, plus the algorithm and a
/// digest over the whole result. The digest is a resume guard, not a content hash of
/// either snapshot.
///
/// Changes are ordered by both the old and new source ranges and are disjoint in each
/// snapshot. One change is the smallest contiguous changed region, not necessarily one
/// paragraph: adjacent changed paragraphs are deliberately one `replace`, so a single
/// editorial resolution covers the whole region. The nearest equal paragraphs are folded
/// into the change identity rather than stored as a separate context field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceChangeSet {
    pub algorithm: String,
    pub digest: Sha256Digest,
    pub changes: Vec<SourceChange>,
}

/// The identity of one exact source-change set. It is the single home for the algorithm,
/// digest and count triple used by update operations and proposals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeSetIdentity {
    pub algorithm: String,
    pub digest: Sha256Digest,
    pub count: u32,
}

impl ChangeSetIdentity {
    pub fn of(changes: &SourceChangeSet) -> Result<Self> {
        changes.validate()?;
        Ok(Self {
            algorithm: changes.algorithm.clone(),
            digest: changes.digest.clone(),
            count: u32::try_from(changes.changes.len())
                .map_err(|_| anyhow::anyhow!("Too many source changes for one identity"))?,
        })
    }

    /// Compare against a freshly recomputed change set. A parsed digest is shape-valid,
    /// not self-verifying; callers must derive the current set before calling.
    pub fn matches(&self, changes: &SourceChangeSet) -> bool {
        self.algorithm == changes.algorithm
            && self.digest == changes.digest
            && usize::try_from(self.count).is_ok_and(|count| count == changes.changes.len())
    }

    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            !self.algorithm.trim().is_empty(),
            "A source-change identity must name its algorithm"
        );
        Ok(())
    }
}

impl SourceChangeSet {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.algorithm.trim().is_empty(),
            "A source change set must name its algorithm"
        );
        let mut seen = std::collections::HashSet::new();
        for change in &self.changes {
            change.validate()?;
            ensure!(
                seen.insert(change.id.clone()),
                "A source change set cannot repeat a change identity"
            );
        }
        for pair in self.changes.windows(2) {
            ensure!(
                pair[0].old.start <= pair[1].old.start && pair[0].new.start <= pair[1].new.start,
                "Source changes must be ordered by both source snapshots"
            );
            ensure!(
                pair[0].old.end <= pair[1].old.start && pair[0].new.end <= pair[1].new.start,
                "Source changes must be disjoint in both source snapshots"
            );
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }
}
