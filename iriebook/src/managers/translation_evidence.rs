//! The one canonical read of durable guidance before planning.
//!
//! Translation, assessment and source updates send the same frozen manual instructions, so the
//! snapshot form must not be reconstructed independently: instructions are snapshotted as the
//! **composed** guidance text. A second reader that hashed the pretty bytes on disk, or composed
//! guidance with different labels, would record a different id for identical content and make
//! every report read as stale.

use crate::{
    managers::translation_guidance::TranslationGuidanceManager,
    resource_access::chapter_operations::OperationLease, utilities::editorial::SnapshotId,
};
use anyhow::Result;
use std::path::Path;

/// Durable context as it reads today, before any snapshot exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextSources {
    /// Composed guidance text. Empty when neither home has content; still the canonical form.
    pub instructions: String,
}

impl ContextSources {
    /// The snapshot id the planner would assign to today's guidance.
    pub fn instructions_snapshot(&self) -> Option<SnapshotId> {
        if self.instructions.trim().is_empty() {
            None
        } else {
            Some(SnapshotId::for_text(&self.instructions))
        }
    }
}

/// Read both durable manual-instruction homes now. Planners call this and nothing else: a later
/// edit changes the next attempt, never a plan that already froze these forms.
pub fn read(edition: &Path, source: &Path) -> Result<ContextSources> {
    let guidance = TranslationGuidanceManager.read(source, edition)?;
    Ok(ContextSources {
        instructions: guidance.composed.text,
    })
}

/// The immutable ids a plan records for the context it read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrozenContext {
    pub instructions: Option<SnapshotId>,
}

pub fn freeze(lease: &OperationLease<'_>, sources: &ContextSources) -> Result<FrozenContext> {
    Ok(FrozenContext {
        instructions: match sources.instructions_snapshot() {
            Some(_) => Some(lease.store_snapshot(&sources.instructions)?),
            None => None,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_ids_are_the_canonical_text_hashes() {
        let sources = ContextSources {
            instructions: "Keep the irony.".into(),
        };
        assert_eq!(
            sources.instructions_snapshot(),
            Some(SnapshotId::for_text("Keep the irony."))
        );
    }

    #[test]
    fn empty_guidance_has_one_representation() {
        let empty = ContextSources {
            instructions: "  \n".into(),
        };
        assert_eq!(empty.instructions_snapshot(), None);
    }
}
