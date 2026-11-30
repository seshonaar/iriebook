//! UI-independent chapter identities and source-structure evidence.

use serde::{Deserialize, Serialize};
use std::ops::Range;
use uuid::Uuid;

/// Never derived from a heading, path, or position in the manuscript.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ChapterId(Uuid);

impl ChapterId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn is_nil(self) -> bool {
        self.0.is_nil()
    }
}

impl std::fmt::Display for ChapterId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl TryFrom<&str> for ChapterId {
    type Error = anyhow::Error;

    fn try_from(value: &str) -> anyhow::Result<Self> {
        let id = Uuid::parse_str(value)
            .map_err(|_| anyhow::anyhow!("Invalid chapter identity: {value:?}"))?;
        anyhow::ensure!(!id.is_nil(), "Chapter identity must not be nil");
        Ok(Self(id))
    }
}

impl Default for ChapterId {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SectionKind {
    Opening,
    Chapter,
    WholeManuscript,
}

/// Byte ranges into the unchanged canonical Markdown; never rendered/reserialized.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedSection {
    pub kind: SectionKind,
    pub heading: Option<String>,
    pub range: Range<usize>,
    pub body_range: Range<usize>,
}

/// Previous structure evidence. Storage will reference immutable source snapshots;
/// this is the engine input, not an independently versioned on-disk manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterRecord {
    pub id: ChapterId,
    pub kind: SectionKind,
    pub heading: Option<String>,
    pub source: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlignedChapter {
    pub id: ChapterId,
    pub section_index: usize,
}

/// Unresolved old IDs retain their translations. Unresolved new section indices
/// must be explicitly reconciled, not silently allocated replacement identities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterReconciliation {
    pub sections: Vec<DetectedSection>,
    pub chapters: Vec<AlignedChapter>,
    pub unresolved_previous: Vec<ChapterId>,
    pub unresolved_sections: Vec<usize>,
}
