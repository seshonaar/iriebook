//! Source-change values shared across layers.
//!
//! This module owns the vocabulary of a source change, not the diff algorithm. The
//! deterministic paragraph diff lives in the engine layer; storage and managers consume
//! these values without re-deriving them.

use anyhow::{Result, ensure};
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
            value.len() == 64
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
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

/// One paragraph-level change. The old and new spans always exist; one side is an
/// empty point for insertions and deletions. Ranges are into the respective captured
/// source snapshot, never into rendered or re-serialized Markdown.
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceChangeSet {
    pub algorithm: String,
    pub digest: String,
    pub changes: Vec<SourceChange>,
}

impl SourceChangeSet {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.algorithm.trim().is_empty(),
            "A source change set must name its algorithm"
        );
        ensure!(
            self.digest.len() == 64
                && self
                    .digest
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
            "A source change set digest must be a lowercase SHA-256 content hash"
        );
        let mut seen = std::collections::HashSet::new();
        for change in &self.changes {
            change.validate()?;
            ensure!(
                seen.insert(change.id.clone()),
                "A source change set cannot repeat a change identity"
            );
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }
}
