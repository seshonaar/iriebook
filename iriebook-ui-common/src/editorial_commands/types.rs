use iriebook::utilities::{
    editorial_drafts::EditorialToken, translation::EditionId, translation_chapters::ChapterId,
};
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Serialize, Type)]
pub struct EditorSessionStatus {
    pub workspace: EditorWorkspace,
    pub requires_resume: bool,
    pub recovery_required: bool,
}

#[derive(Debug, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct EditorStatusQuery {
    #[specta(type = String)]
    pub edition_id: EditionId,
}

#[derive(Debug, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct EditorStatusConfirmation {
    #[specta(type = String)]
    pub edition_id: EditionId,
    #[specta(type = String)]
    pub checkpoint_id: EditorialToken,
    #[specta(type = String)]
    pub expected_revision: EditorialToken,
}

#[derive(Debug, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct EditorLiveRequest {
    #[specta(type = String)]
    pub edition_id: EditionId,
    #[specta(type = String)]
    pub expected_revision: EditorialToken,
    pub action: EditorLiveAction,
}

#[derive(Debug, Deserialize, Type)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum EditorLiveAction {
    Inspect,
    Recover,
    Resume {
        #[specta(type = String)]
        checkpoint_id: EditorialToken,
    },
}

#[derive(Debug, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct EditorReconnectRequest {
    #[specta(type = String)]
    pub edition_id: EditionId,
    #[specta(type = String)]
    pub expected_revision: EditorialToken,
}

#[derive(Debug, Serialize, Type)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EditorOpening {
    Opened {
        workspace: EditorWorkspace,
    },
    ResumeRequired {
        checkpoints: Vec<EditorCheckpoint>,
        after_recovery: bool,
    },
    RecoveryRequired,
}

#[derive(Debug, Serialize, Type)]
pub struct EditorWorkspace {
    pub requires_reconnect: bool,
    #[specta(type = String)]
    pub edition_id: EditionId,
    #[specta(type = String)]
    pub checkpoint_id: EditorialToken,
    #[specta(type = String)]
    pub revision: EditorialToken,
    #[specta(type = String)]
    pub saved_revision: EditorialToken,
    pub dirty: bool,
    pub source_matches_at_last_refresh: Option<bool>,
    /// Exact publication order: active first, retained afterward after adoption.
    pub chapters: Vec<EditorChapter>,
    pub review: Option<EditorReview>,
}

#[derive(Debug, Serialize, Type)]
pub struct EditorChapter {
    #[specta(type = String)]
    pub id: ChapterId,
    pub kind: EditorSectionKind,
    pub heading: Option<String>,
    pub source: String,
    pub text: String,
    pub saved_text: String,
    pub saved: bool,
    pub accepted: bool,
    pub edited_since_acceptance: bool,
    pub retained: bool,
    pub retired: bool,
    pub observed_source_differs: bool,
    pub acceptances: Vec<EditorAcceptance>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Type)]
pub struct EditorAcceptance {
    #[specta(type = String)]
    pub id: EditorialToken,
    pub accepted_at: String,
    pub source_manuscript: String,
    pub source: String,
    pub translation: String,
}

#[derive(Debug, Serialize, Type)]
pub struct EditorReview {
    #[specta(type = String)]
    pub id: EditorialToken,
    pub source_changed: bool,
    pub translation_changed: bool,
    pub saved_state_changed: bool,
    #[specta(type = String)]
    pub observed_revision: EditorialToken,
    pub observed_chapters: Vec<EditorReviewChapter>,
    pub external_source: String,
    pub external_translation: String,
}

#[derive(Debug, Serialize, Type)]
pub struct EditorReviewChapter {
    #[specta(type = String)]
    pub id: ChapterId,
    pub heading: Option<String>,
    pub kind: EditorSectionKind,
    pub source: String,
    pub saved_text: String,
}

#[derive(Debug, Serialize, Type)]
pub struct EditorCheckpoint {
    #[specta(type = String)]
    pub id: EditorialToken,
    #[specta(type = String)]
    pub revision: EditorialToken,
    #[specta(type = String)]
    pub edition_id: EditionId,
    pub dirty: bool,
}

#[derive(Debug, Deserialize, Serialize, Type)]
#[serde(deny_unknown_fields)]
pub struct EditorRequest {
    #[specta(type = String)]
    pub edition_id: EditionId,
    #[specta(type = String)]
    pub expected_revision: EditorialToken,
    pub action: EditorAction,
}

#[derive(Debug, Deserialize, Serialize, Type)]
#[serde(deny_unknown_fields)]
pub struct EditorWriteRequest {
    #[specta(type = String)]
    pub edition_id: EditionId,
    #[specta(type = String)]
    pub expected_revision: EditorialToken,
    pub edit: Option<EditorChapterInput>,
    pub intent: EditorWriteIntent,
}

#[derive(Debug, Deserialize, Serialize, Type)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum EditorWriteIntent {
    Save,
    Accept {
        #[specta(type = String)]
        chapter_id: ChapterId,
    },
    Refresh,
    RefreshMetadata,
}

#[derive(Debug, Serialize, Type)]
pub struct EditorWriteResult {
    pub workspace: EditorWorkspace,
    pub operation_error: Option<String>,
}

#[derive(Debug, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct MetadataRefreshRequest {
    #[specta(type = String)]
    pub edition_id: EditionId,
    #[specta(type = String)]
    pub expected_revision: EditorialToken,
}

/// Read-only projection of what a metadata refresh would do. Nothing is
/// written until the editor settles `refresh_metadata`.
#[derive(Debug, Serialize, Type)]
pub struct MetadataRefreshPreview {
    #[specta(type = String)]
    pub revision: EditorialToken,
    /// Empty when the original book still matches the captured projection.
    pub fields: Vec<MetadataRefreshFieldView>,
}

#[derive(Debug, Serialize, Type)]
pub struct MetadataRefreshFieldView {
    pub label: String,
    /// `added | changed | removed`
    pub action: String,
    pub old_source: Option<String>,
    pub new_source: Option<String>,
    /// For a changed field: the existing translation will be preserved.
    pub translation_kept: bool,
}

#[derive(Debug, Deserialize, Serialize, Type)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum EditorAction {
    Edit {
        #[specta(type = String)]
        chapter_id: ChapterId,
        text: String,
    },
    Flush,
    Accept {
        #[specta(type = String)]
        chapter_id: ChapterId,
    },
    Refresh,
    Resolve {
        #[specta(type = String)]
        review_id: EditorialToken,
        chapters: Vec<EditorChapterInput>,
    },
    Adopt {
        #[specta(type = String)]
        review_id: EditorialToken,
        assignments: Vec<EditorAssignment>,
    },
}

#[derive(Debug, Deserialize, Serialize, Type)]
#[serde(deny_unknown_fields)]
pub struct EditorChapterInput {
    #[specta(type = String)]
    pub id: ChapterId,
    pub text: String,
}

#[derive(Debug, Deserialize, Serialize, Type)]
#[serde(deny_unknown_fields)]
pub struct EditorReviewRequest {
    #[specta(type = String)]
    pub edition_id: EditionId,
    #[specta(type = String)]
    pub expected_revision: EditorialToken,
    #[specta(type = String)]
    pub review_id: EditorialToken,
}

#[derive(Debug, Deserialize, Serialize, Type)]
#[serde(deny_unknown_fields)]
pub struct EditorAssignment {
    pub section_index: u32,
    #[specta(type = Option<String>)]
    pub previous: Option<ChapterId>,
}

#[derive(Debug, Serialize, Type)]
pub struct EditorSourcePreview {
    #[specta(type = String)]
    pub review_id: EditorialToken,
    #[specta(type = String)]
    pub checkpoint_revision: EditorialToken,
    pub sections: Vec<EditorSourceSection>,
    pub previous: Vec<EditorSourceEvidence>,
    #[specta(type = Vec<String>)]
    pub unresolved_previous: Vec<ChapterId>,
}

#[derive(Debug, Serialize, Type)]
pub struct EditorSourceSection {
    pub index: u32,
    pub kind: EditorSectionKind,
    pub heading: Option<String>,
    pub text: String,
    #[specta(type = Option<String>)]
    pub matched_previous: Option<ChapterId>,
    pub uncertain: bool,
    pub new_section: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum EditorSectionKind {
    Opening,
    Chapter,
    WholeManuscript,
    Metadata,
}

#[derive(Debug, Serialize, Type)]
pub struct EditorSourceEvidence {
    #[specta(type = String)]
    pub id: ChapterId,
    pub source: String,
    pub saved: String,
    pub pending: String,
}

#[derive(Debug, Serialize, Type)]
pub struct EditorSourcePlan {
    #[specta(type = String)]
    pub review_id: EditorialToken,
    #[specta(type = String)]
    pub checkpoint_revision: EditorialToken,
    pub active: Vec<EditorAssignment>,
    #[specta(type = Vec<String>)]
    pub retained: Vec<ChapterId>,
}
