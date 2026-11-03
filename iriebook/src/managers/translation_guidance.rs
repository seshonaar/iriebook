//! Manual guidance orchestration: read both homes, write one, and compose what generation and
//! assessment receive.

use crate::{
    engines::translation::guidance::{ComposedGuidance, compose},
    resource_access::translation_instructions::{
        InstructionLevel, InstructionStore, InstructionText,
    },
};
use anyhow::Result;
use std::path::Path;

/// Both homes as read, plus the composition the prompt will see. The parts are returned
/// separately so a surface can edit each one against its own hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuidanceView {
    pub book: Option<InstructionText>,
    pub edition: Option<InstructionText>,
    pub composed: ComposedGuidance,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct TranslationGuidanceManager;

impl TranslationGuidanceManager {
    pub fn read(&self, source: &Path, edition: &Path) -> Result<GuidanceView> {
        let book = InstructionStore::read(InstructionLevel::Book, source, edition)?;
        let edition_text = InstructionStore::read(InstructionLevel::Edition, source, edition)?;
        let composed = compose(
            book.as_ref().map(|text| text.text.as_str()),
            edition_text.as_ref().map(|text| text.text.as_str()),
        );
        Ok(GuidanceView {
            book,
            edition: edition_text,
            composed,
        })
    }

    /// Write one home against the hash it was read at, then return the settled view. Writing
    /// one level never touches the other.
    pub fn save(
        &self,
        source: &Path,
        edition: &Path,
        level: InstructionLevel,
        expected: Option<&crate::utilities::editorial::SnapshotId>,
        text: &str,
    ) -> Result<GuidanceView> {
        InstructionStore::write(level, source, edition, expected, text)?;
        self.read(source, edition)
    }
}
