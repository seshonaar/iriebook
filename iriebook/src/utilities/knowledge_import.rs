//! Donor-import review values.
//!
//! An import is a one-time proposal from another edition of the same source book. The donor entry
//! keeps its display shape for review, but adoption creates a new locally owned identity and
//! records import provenance; there is no ongoing link and later donor edits do not flow.

use crate::utilities::translation_knowledge::{KnowledgeEntry, KnowledgeId};
use serde::{Deserialize, Serialize};

/// One donor entry as presented to the receiving editor. `language_specific` is a disclosure,
/// not a rejection: a different target language may still be intentionally reusable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeImportCandidate {
    pub entry: KnowledgeEntry,
    pub language_specific: bool,
}

/// One per-entry decision. Identity is the donor entry id; positions are never decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeImportDecision {
    pub entry: KnowledgeId,
    pub accepted: bool,
}
