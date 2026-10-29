//! Read-only correspondence proposals, not source coverage or publication writes.

use super::{
    editorial::{EditorialChapter, SnapshotId},
    editorial_drafts::EditorialToken,
    translation_chapters::{AlignedChapter, ChapterId, DetectedSection},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceAlignment {
    pub sections: Vec<DetectedSection>,
    /// Unique exact evidence only; never newly allocated identities.
    pub matches: Vec<AlignedChapter>,
    pub new_sections: Vec<usize>,
    pub unresolved_previous: Vec<ChapterId>,
    pub unresolved_sections: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSectionAssignment {
    pub section_index: usize,
    /// None explicitly identifies a new untranslated section. An old identity
    /// can be used at most once; split/merged wording is never copied implicitly.
    pub previous: Option<ChapterId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceCorrespondencePlan {
    pub assignments: Vec<SourceSectionAssignment>,
    /// Unassigned chapters retain wording and acceptances. Not deletion permission.
    pub retained_previous: Vec<ChapterId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceChapterEvidence {
    pub chapter: EditorialChapter,
    pub source: String,
    pub saved: String,
    pub pending: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceStructurePreview {
    pub review_id: EditorialToken,
    pub checkpoint_revision: EditorialToken,
    pub captured_source: SnapshotId,
    pub external_source: SnapshotId,
    /// Exactly the source captured at explicit Refresh, not a live file read.
    pub source: String,
    pub previous: Vec<SourceChapterEvidence>,
    pub alignment: SourceAlignment,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceStructurePlan {
    pub review_id: EditorialToken,
    pub checkpoint_revision: EditorialToken,
    pub external_source: SnapshotId,
    pub correspondence: SourceCorrespondencePlan,
}
