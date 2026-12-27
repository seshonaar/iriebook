//! Presentation-facing views for manual instructions.
//!
//! The managers remain the only writers and readers of durable truth. This module resolves the
//! edition/source paths, converts their durable shapes into UI values, and parses the small input
//! vocabulary a form uses.

use crate::edition_lineage::{edition_folder, resolve_edition_source};
use anyhow::{Context, Result, bail};
use iriebook::{
    managers::translation_guidance::TranslationGuidanceManager,
    resource_access::translation_instructions::{InstructionLevel, InstructionText},
    utilities::editorial::SnapshotId,
};
use serde::Serialize;
use specta::Type;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct InstructionTextView {
    pub text: String,
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct InstructionsView {
    pub book: Option<InstructionTextView>,
    pub edition: Option<InstructionTextView>,
}

pub fn instructions_view(book_path: &str, library_path: &str) -> Result<InstructionsView> {
    let (edition, source) = paths(book_path, library_path)?;
    let guidance = TranslationGuidanceManager.read(&source, &edition)?;
    Ok(InstructionsView {
        book: guidance.book.as_ref().map(instruction_view),
        edition: guidance.edition.as_ref().map(instruction_view),
    })
}

pub fn save_instructions(
    book_path: &str,
    library_path: &str,
    level: &str,
    expected_hash: Option<&str>,
    text: &str,
) -> Result<InstructionsView> {
    let (edition, source) = paths(book_path, library_path)?;
    let level = instruction_level(level)?;
    let expected = parse_snapshot(expected_hash)?;
    TranslationGuidanceManager.save(&source, &edition, level, expected.as_ref(), text)?;
    instructions_view(book_path, library_path)
}

fn instruction_view(text: &InstructionText) -> InstructionTextView {
    InstructionTextView {
        text: text.text.clone(),
        hash: text.hash.as_str().to_owned(),
    }
}

fn instruction_level(level: &str) -> Result<InstructionLevel> {
    match level {
        "book" => Ok(InstructionLevel::Book),
        "edition" => Ok(InstructionLevel::Edition),
        other => bail!("Unknown instruction level {other:?}"),
    }
}

fn parse_snapshot(hash: Option<&str>) -> Result<Option<SnapshotId>> {
    hash.filter(|value| !value.is_empty())
        .map(|value| SnapshotId::try_from(value.to_owned()))
        .transpose()
}

fn paths(book_path: &str, library_path: &str) -> Result<(std::path::PathBuf, std::path::PathBuf)> {
    let edition = edition_folder(book_path)?;
    let (edition, source_manuscript) = resolve_edition_source(Path::new(library_path), &edition)?;
    let source = source_manuscript
        .parent()
        .context("Source manuscript has no book folder")?
        .to_path_buf();
    Ok((edition, source))
}
