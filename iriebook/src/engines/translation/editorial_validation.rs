//! Pure rules over captured state and immutable text, independent of storage.

use crate::engines::traits::TranslationChapterEngine;
use crate::utilities::{
    editorial::{EditorialState, SnapshotContents},
    editorial_drafts::{DraftCheckpoint, RefreshReview},
};
use anyhow::{Context, Result, ensure};
use std::collections::HashSet;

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
    if let Some(structure) = &state.source_structure {
        ensure!(
            !structure.review_id.is_nil(),
            "Adopted source must identify its reviewed evidence"
        );
        let observed = text(&structure.source)?;
        let observed_sections = chapters.detect(observed)?;
        ensure!(
            observed_sections.len() == structure.chapters.len(),
            "Observed chapter structure does not cover its captured source"
        );
        for (descriptor, section) in structure.chapters.iter().zip(&observed_sections) {
            ensure!(
                descriptor.kind == section.kind
                    && descriptor.heading == section.heading
                    && descriptor.manuscript == structure.source
                    && *text(&descriptor.source)? == observed[section.range.clone()],
                "Observed chapter does not match its captured source section"
            );
        }
        let descriptors: Vec<_> = structure
            .chapters
            .iter()
            .chain(&structure.retained)
            .collect();
        let mut ids = HashSet::new();
        ensure!(
            descriptors.len() == state.chapters.len()
                && descriptors
                    .iter()
                    .zip(&state.chapters)
                    .all(|(descriptor, chapter)| descriptor.id == chapter.id
                        && ids.insert(descriptor.id)),
            "Observed and retained chapters must partition publication identities in order"
        );
        for descriptor in &structure.retained {
            let retained_manuscript = text(&descriptor.manuscript)?;
            let retained_source = text(&descriptor.source)?;
            ensure!(
                chapters
                    .detect(retained_manuscript)?
                    .iter()
                    .any(|section| section.kind == descriptor.kind
                        && section.heading == descriptor.heading
                        && retained_manuscript[section.range.clone()] == *retained_source),
                "Retained observation must preserve a whole source section"
            );
        }
    } else {
        ensure!(
            sections.len() == state.chapters.len(),
            "Stored chapter structure does not cover the captured source"
        );
    }
    let mut manuscript = String::new();
    for (index, chapter) in state.chapters.iter().enumerate() {
        if state.source_structure.is_none() {
            let section = &sections[index];
            ensure!(
                chapter.captured_manuscript.is_none()
                    && chapter.kind == section.kind
                    && chapter.heading == section.heading,
                "Stored chapter structure does not match its source"
            );
            ensure!(
                *text(&chapter.source)? == source[section.range.clone()],
                "Stored chapter source does not match its captured manuscript"
            );
        } else {
            let captured = text(
                chapter
                    .captured_manuscript
                    .as_ref()
                    .unwrap_or(&state.source),
            )?;
            let captured_chapter = text(&chapter.source)?;
            ensure!(
                chapters
                    .detect(captured)?
                    .iter()
                    .any(|section| chapter.kind == section.kind
                        && chapter.heading == section.heading
                        && captured[section.range.clone()] == *captured_chapter),
                "Chapter translation baseline must remain a whole captured source section"
            );
        }
        if chapter.is_published() {
            manuscript.push_str(text(&chapter.working)?);
        }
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
        let mut resolved_changes = HashSet::new();
        for resolution in &chapter.source_resolutions {
            resolution.validate()?;
            ensure!(
                resolved_changes.insert(resolution.change().clone()),
                "A chapter cannot resolve the same source change twice"
            );
            text(resolution.working())
                .context("A source resolution must reference a captured working snapshot")?;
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
            && expected.baseline.source_structure == updated.baseline.source_structure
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
            && review.observed.source_structure == expected.baseline.source_structure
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
