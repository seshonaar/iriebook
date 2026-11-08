//! Explicit structural adoption. Observed source never rebases existing wording's
//! captured source or acceptance history. No clock, randomness, or resource access.

use super::editorial_state::{plan_chapter_edits, validate_transition};
use crate::{
    engines::traits::TranslationChapterEngine,
    utilities::{
        editorial::{EditorialChapter, EditorialState, Snapshot},
        editorial_drafts::ChapterEdit,
        source_structure::{AdoptedSourceStructure, ObservedSourceChapter, SourceAdoptionInput},
    },
};
use anyhow::{Context, Result, ensure};
use std::collections::HashSet;

pub fn adopt(
    input: SourceAdoptionInput<'_>,
    chapters: &dyn TranslationChapterEngine,
) -> Result<(EditorialState, Vec<Snapshot>)> {
    let SourceAdoptionInput {
        baseline,
        review_id,
        source,
        contents,
        correspondence,
        new_ids,
        revision,
    } = input;
    ensure!(
        !review_id.is_nil(),
        "Source adoption requires an explicit Refresh review"
    );
    let sections = chapters.detect(source)?;
    let previous: Vec<_> = baseline.chapters.iter().map(|chapter| chapter.id).collect();
    let assignments = &correspondence.assignments;
    ensure!(
        assignments.len() == sections.len()
            && assignments
                .iter()
                .enumerate()
                .all(|(index, choice)| choice.section_index == index),
        "Adoption correspondence must describe the observed sections in order"
    );
    let mut ids: HashSet<_> = previous.iter().copied().collect();
    ensure!(
        new_ids.len()
            == assignments
                .iter()
                .filter(|choice| choice.previous.is_none())
                .count()
            && new_ids.iter().all(|id| !id.is_nil() && ids.insert(*id)),
        "New source sections require distinct new chapter identities"
    );
    let mut new_ids = new_ids.iter();
    let source_snapshot = Snapshot::new(source.to_owned());
    let empty = Snapshot::new(String::new());
    let mut snapshots = vec![source_snapshot.clone(), empty.clone()];
    let mut active = Vec::new();
    let mut reordered = Vec::new();
    let mut edits = Vec::new();
    for (section, assignment) in sections.into_iter().zip(assignments) {
        let snapshot = Snapshot::new(source[section.range].to_owned());
        let (chapter, text) = if let Some(id) = assignment.previous {
            let chapter = baseline
                .chapters
                .iter()
                .find(|chapter| chapter.id == id)
                .context("Adoption correspondence names an unknown chapter")?
                .clone();
            let text = contents
                .get(&chapter.working)
                .context("Saved wording is missing")?
                .clone();
            (chapter, text)
        } else {
            (
                EditorialChapter {
                    id: *new_ids.next().context("New chapter identity is missing")?,
                    kind: section.kind,
                    heading: section.heading.clone(),
                    source: snapshot.id.clone(),
                    captured_manuscript: Some(source_snapshot.id.clone()),
                    working: empty.id.clone(),
                    acceptances: Vec::new(),
                    source_resolutions: Vec::new(),
                    retired: false,
                },
                String::new(),
            )
        };
        active.push(ObservedSourceChapter {
            id: chapter.id,
            kind: section.kind,
            heading: section.heading,
            source: snapshot.id.clone(),
            manuscript: source_snapshot.id.clone(),
        });
        edits.push(ChapterEdit {
            id: chapter.id,
            text,
        });
        reordered.push(chapter);
        snapshots.push(snapshot);
    }
    let previous_descriptors = baseline.source_descriptors();
    let mut retained = Vec::new();
    let retained_ids: HashSet<_> = correspondence.retained_previous.iter().copied().collect();
    ensure!(
        retained_ids.len() == correspondence.retained_previous.len()
            && retained_ids.iter().all(|id| previous.contains(id)),
        "Retained correspondence must name distinct prior chapters"
    );
    for chapter in baseline
        .chapters
        .iter()
        .filter(|chapter| retained_ids.contains(&chapter.id))
    {
        let chapter = chapter.clone();
        let id = chapter.id;
        let text = contents
            .get(&chapter.working)
            .context("Retained wording is missing")?
            .clone();
        retained.push(
            previous_descriptors
                .iter()
                .find(|chapter| chapter.id == id)
                .context("Retained source descriptor is missing")?
                .clone(),
        );
        edits.push(ChapterEdit { id, text });
        reordered.push(chapter);
    }
    let mut next = baseline.clone();
    next.chapters = reordered;
    next.source_structure = Some(AdoptedSourceStructure {
        review_id,
        source: source_snapshot.id,
        chapters: active,
        retained,
    });
    let (next, publication) = plan_chapter_edits(&next, &edits, revision)?;
    let mut published = HashSet::new();
    ensure!(
        next.chapters
            .iter()
            .all(|chapter| published.insert(chapter.id)),
        "Adoption cannot duplicate a chapter identity"
    );
    validate_transition(Some(baseline), &next)?;
    snapshots.extend(publication);
    Ok((next, snapshots))
}
