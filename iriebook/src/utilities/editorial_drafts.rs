//! Portable editor checkpoints and immutable Refresh evidence.

use super::{
    editorial::{EditorialState, SnapshotId},
    translation_chapters::ChapterId,
};
use serde::{Deserialize, Serialize};
pub use uuid::Uuid as EditorialToken;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftChapter {
    pub id: ChapterId,
    pub text: SnapshotId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftMetadataChapter {
    pub id: ChapterId,
    pub text: SnapshotId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftCheckpoint {
    pub format_version: u32,
    pub id: EditorialToken,
    pub revision: EditorialToken,
    pub baseline: EditorialState,
    pub chapters: Vec<DraftChapter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<DraftMetadataChapter>,
}

impl DraftCheckpoint {
    pub fn is_dirty(&self) -> bool {
        let chapters_changed = self
            .chapters
            .iter()
            .zip(&self.baseline.chapters)
            .any(|(draft, saved)| draft.text != saved.working);
        let metadata_changed = match (&self.metadata, &self.baseline.metadata) {
            (Some(draft), Some(saved)) => draft.text != saved.working,
            (None, None) => false,
            _ => true,
        };
        chapters_changed || metadata_changed
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefreshReview {
    pub format_version: u32,
    pub id: EditorialToken,
    pub checkpoint: DraftCheckpoint,
    pub observed: EditorialState,
    pub external_manuscript: SnapshotId,
    pub external_source: SnapshotId,
}

impl RefreshReview {
    pub fn source_changed(&self) -> bool {
        self.external_source != self.checkpoint.baseline.source
    }
}

#[derive(Debug, Clone)]
pub struct ChapterEdit {
    pub id: ChapterId,
    pub text: String,
}

pub struct RefreshResult {
    pub checkpoint: DraftCheckpoint,
    pub review: Option<RefreshReview>,
}
