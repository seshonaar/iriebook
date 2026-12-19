//! Public auto-translation contracts shared by the application service and the UI.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::sync::Arc;
use tauri_specta::Event;

#[derive(Debug, Clone, Serialize, Type)]
pub struct AutoTranslationChapterView {
    pub id: String,
    pub heading: Option<String>,
    /// 1-based publication order.
    pub position: u32,
    /// `skip_retired | skip_current | skip_empty | skip_existing | accept_completed |
    /// apply_completed | resume | plan | blocked`
    pub action: String,
    /// `not_accepted | current | edited`
    pub acceptance: String,
    pub has_text: bool,
    pub source_empty: bool,
    pub operation: Option<String>,
    pub operation_status: Option<String>,
    /// Human-readable reason for a skip or block. Presentation may translate the action and
    /// use this only for the detail it cannot infer.
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AutoTranslationPreviewView {
    pub total_chapters: u32,
    pub candidates: u32,
    pub accepted_current: u32,
    pub retired: u32,
    pub empty: u32,
    pub skipped_existing: u32,
    pub blocked: u32,
    pub reusable_completed: u32,
    pub resumable: u32,
    pub needs_plan: u32,
    pub dirty: bool,
    pub active_review: bool,
    pub requires_reconnect: bool,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub connection_error: Option<String>,
    /// `dirty | review | reconnect | connection | nothing`
    pub block_code: Option<String>,
    pub block_reason: Option<String>,
    pub can_start: bool,
    pub chapters: Vec<AutoTranslationChapterView>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AutoTranslationProgressView {
    pub run_id: String,
    pub book_path: String,
    /// `running | completed | cancelled | failed`
    pub state: String,
    /// `preparing | planning | translating | assembling | applying | accepted | skipped |
    /// failed | done`
    pub stage: String,
    pub chapter: Option<String>,
    pub heading: Option<String>,
    /// 1-based position in the candidate sequence.
    pub chapter_index: u32,
    pub total_candidates: u32,
    pub processed: u32,
    /// Chapters applied so far, whether or not this run also accepted them.
    pub accepted: u32,
    pub skipped: u32,
    pub failed: u32,
    pub total_batches: u32,
    pub completed_batches: u32,
    pub operation: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AutoTranslationChapterResultView {
    pub chapter: String,
    pub heading: Option<String>,
    /// `accepted | applied | skipped | failed`
    pub state: String,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AutoTranslationOutcomeView {
    pub run_id: String,
    pub book_path: String,
    /// `completed | cancelled | failed`
    pub state: String,
    pub total_candidates: u32,
    pub accepted_count: u32,
    /// Drafts saved without acceptance, when the run did not ask for it.
    pub applied_count: u32,
    pub skipped_count: u32,
    pub accepted: Vec<AutoTranslationChapterResultView>,
    pub applied: Vec<AutoTranslationChapterResultView>,
    pub skipped: Vec<AutoTranslationChapterResultView>,
    pub failed: Option<AutoTranslationChapterResultView>,
    pub error: Option<String>,
}

/// What the person asked auto-translation to do. Presentation chooses one of these
/// intents; the manager owns scope, acceptance and every other policy derived from it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AutoTranslationIntent {
    /// Walk every remaining chapter in publication order and accept manuscript chapters.
    /// Metadata is still drafted but never auto-accepted.
    TranslateRemaining {
        /// Explicit user opt-in to replace saved text that is not a completed, matching
        /// generation result. The default keeps every existing or edited chapter untouched.
        include_existing: bool,
    },
    /// Draft only this chapter. The draft is applied for review and never accepted, so
    /// learned knowledge is never taught by machine text alone.
    DraftChapter { chapter: String },
}

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct AutoTranslationRequest {
    pub book_path: String,
    pub library_path: String,
    pub intent: AutoTranslationIntent,
}

#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct TranslationAutoProgressEvent(pub AutoTranslationProgressView);

#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct TranslationAutoFinishedEvent(pub AutoTranslationOutcomeView);

#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct TranslationAutoFailedEvent {
    pub book_path: String,
    pub error: String,
}

pub type AutoProgressSink = Arc<dyn Fn(AutoTranslationProgressView) + Send + Sync>;
pub type AutoFinishSink = Box<dyn FnOnce(Result<AutoTranslationOutcomeView, String>) + Send>;
