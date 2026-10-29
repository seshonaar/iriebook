//! Pure rules over captured state and immutable text, independent of storage.

use crate::engines::traits::TranslationChapterEngine;
use crate::utilities::{
    editorial::{EditorialState, SnapshotContents},
    editorial_drafts::{DraftCheckpoint, RefreshReview},
};
use anyhow::{Context, Result, ensure};

pub fn validate_state(
    state: &EditorialState,
    contents: &SnapshotContents,
    chapters: &dyn TranslationChapterEngine,
) -> Result<()> {
    let text = |id| {
        contents
            .get(id)
            .context("Captured editorial text is missing")
    };
    let source = text(&state.source)?;
    let sections = chapters.detect(source)?;
    ensure!(
        sections.len() == state.chapters.len(),
        "Stored chapter structure does not cover the captured source"
    );
    let mut manuscript = String::new();
    for (chapter, section) in state.chapters.iter().zip(&sections) {
        ensure!(
            chapter.kind == section.kind && chapter.heading == section.heading,
            "Stored chapter structure does not match its source"
        );
        ensure!(
            *text(&chapter.source)? == source[section.range.clone()],
            "Stored chapter source does not match its captured manuscript"
        );
        manuscript.push_str(text(&chapter.working)?);
        for accepted in &chapter.acceptances {
            let accepted_manuscript = text(&accepted.source_manuscript)?;
            let accepted_source = text(&accepted.source)?;
            ensure!(
                chapters
                    .detect(accepted_manuscript)?
                    .iter()
                    .any(|section| accepted_manuscript[section.range.clone()] == *accepted_source),
                "Acceptance source must be a whole section of its captured manuscript"
            );
            let translation = text(&accepted.translation)?;
            ensure!(
                !translation.trim().is_empty(),
                "An empty untranslated chapter cannot be accepted"
            );
            chapters.detect(translation)?;
        }
    }
    ensure!(
        *text(&state.manuscript)? == manuscript,
        "Working chapter text does not match the publication manuscript snapshot"
    );
    Ok(())
}

pub fn validate_checkpoint(checkpoint: &DraftCheckpoint) -> Result<()> {
    ensure!(
        checkpoint.chapters.len() == checkpoint.baseline.chapters.len()
            && checkpoint
                .chapters
                .iter()
                .zip(&checkpoint.baseline.chapters)
                .all(|(draft, saved)| draft.id == saved.id),
        "Checkpoint must retain every chapter in source order"
    );
    Ok(())
}

pub fn validate_successor(expected: &DraftCheckpoint, updated: &DraftCheckpoint) -> Result<()> {
    validate_checkpoint(updated)?;
    ensure!(
        !updated.is_dirty(),
        "Published checkpoint must match its new saved baseline"
    );
    ensure!(
        expected.baseline.source == updated.baseline.source
            && expected
                .chapters
                .iter()
                .map(|c| c.id)
                .eq(updated.chapters.iter().map(|c| c.id)),
        "Draft publication cannot replace source structure or chapter correspondence"
    );
    Ok(())
}

pub fn validate_resolution(
    expected: &DraftCheckpoint,
    review: &RefreshReview,
    updated: &DraftCheckpoint,
) -> Result<()> {
    ensure!(
        review.observed.source == expected.baseline.source
            && review
                .observed
                .chapters
                .iter()
                .map(|c| c.id)
                .eq(expected.chapters.iter().map(|c| c.id)),
        "Source structure changed in saved project state; explicit structural reconciliation is required"
    );
    validate_successor(expected, updated)?;
    super::editorial_state::validate_transition(Some(&expected.baseline), &updated.baseline)?;
    ensure!(
        updated.baseline.source == review.observed.source,
        "Translation reconciliation cannot adopt new source coverage"
    );
    Ok(())
}
