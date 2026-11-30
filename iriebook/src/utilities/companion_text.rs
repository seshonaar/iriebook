//! Pure companion-text review facts.
//!
//! This module owns no I/O and no selection rule. The manager loads proposals, source and target
//! observations and uses `CompanionProposalView::derive` once; the view values below are the
//! typed facts the presentation adapter may render.

use crate::utilities::{
    companion_apply::{CompanionSourceFailureCode, CompanionTargetIneligibleCode},
    companion_proposal::{
        CompanionApplicationRecord, CompanionProposal, CompanionProposalView,
        CompanionSourceIdentity, CompanionTarget, CompanionTargetBaseline,
    },
    translation::EditionId,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompanionSourceViewError {
    Unavailable { code: CompanionSourceFailureCode },
    Io,
    IdentityMismatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionStoreViewError {
    Busy,
    Missing,
    Corrupt,
    Immutable,
    AlreadyApplied,
    OwnerEditionMismatch,
    UnsupportedFormat(u32),
    Io,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompanionTargetViewError {
    Ineligible { code: CompanionTargetIneligibleCode },
    EditionMismatch,
    Stale,
    Io,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum CompanionTargetReadingState {
    Present {
        baseline: CompanionTargetBaseline,
        /// UTF-8 display text. `None` means the bytes are present but not renderable as text.
        text: Option<String>,
        byte_len: usize,
        is_utf8: bool,
    },
    MissingBlurb,
    Unavailable {
        error: CompanionTargetViewError,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionTargetReading {
    pub target: CompanionTarget,
    pub state: CompanionTargetReadingState,
}

impl CompanionTargetReading {
    pub fn baseline(&self) -> Option<&CompanionTargetBaseline> {
        match &self.state {
            CompanionTargetReadingState::Present { baseline, .. } => Some(baseline),
            CompanionTargetReadingState::MissingBlurb => None,
            CompanionTargetReadingState::Unavailable { .. } => None,
        }
    }

    /// The exact baseline an apply request must confirm. A missing blurb is the empty blurb
    /// baseline; a missing title or unreadable target has no baseline.
    pub fn apply_baseline(&self) -> Option<CompanionTargetBaseline> {
        match &self.state {
            CompanionTargetReadingState::Present { baseline, .. } => Some(baseline.clone()),
            CompanionTargetReadingState::MissingBlurb => Some(CompanionTargetBaseline::from_text(
                CompanionTarget::Blurb,
                "",
            )),
            CompanionTargetReadingState::Unavailable { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionProposalEntry {
    pub proposal: CompanionProposal,
    pub application: Option<CompanionApplicationRecord>,
    /// Present only when the current source identity matches, both source and target are
    /// readable, and `CompanionProposalView::derive` could run.
    pub view: Option<CompanionProposalView>,
    pub source_identity_matches: bool,
    pub source_error: Option<CompanionSourceViewError>,
    pub target_error: Option<CompanionTargetViewError>,
    /// Stable presentation key for view-local dismissal. It changes when the proposal, its
    /// source snapshot/identity, current target baseline, application record or availability
    /// facts change.
    pub key: String,
}

impl CompanionProposalEntry {
    pub fn available(&self) -> bool {
        self.view.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionTextView {
    pub owner_edition: EditionId,
    pub source_identity: CompanionSourceIdentity,
    pub source_language: String,
    pub target_language: String,
    pub title: CompanionTargetReading,
    pub blurb: CompanionTargetReading,
    pub proposals: Vec<CompanionProposalEntry>,
    /// The proposal list is all-or-nothing. A typed issue means current title/blurb remain
    /// readable but no proposal action is available.
    pub store_issue: Option<CompanionStoreViewError>,
    /// Non-durable presentation revision. It is a pure hash of the current source/target
    /// observations and the produced proposal keys; it is not a readiness fingerprint.
    pub revision: String,
}
