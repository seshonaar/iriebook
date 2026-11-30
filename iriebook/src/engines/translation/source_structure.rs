//! Conservative source review and explicit one-to-one correspondence.

use crate::engines::traits::TranslationChapterEngine;
use crate::utilities::{
    editorial::{EditorialState, SnapshotContents},
    source_structure::{SourceAlignment, SourceCorrespondencePlan, SourceSectionAssignment},
    translation_chapters::{ChapterId, ChapterRecord},
};
use anyhow::{Context, Result, ensure};
use std::collections::HashSet;

pub fn records(
    state: &EditorialState,
    contents: &SnapshotContents,
    chapters: &dyn TranslationChapterEngine,
) -> Result<Vec<ChapterRecord>> {
    state
        .source_descriptors()
        .into_iter()
        .map(|descriptor| {
            let source = contents
                .get(&descriptor.source)
                .context("Observed source text is missing")?;
            let manuscript = contents
                .get(&descriptor.manuscript)
                .context("Observed source manuscript is missing")?;
            let sections = chapters.detect(manuscript)?;
            let section = sections
                .iter()
                .find(|section| {
                    section.kind == descriptor.kind
                        && section.heading == descriptor.heading
                        && manuscript[section.range.clone()] == *source
                })
                .context("Observed chapter must describe one whole captured source section")?;
            Ok(ChapterRecord {
                id: descriptor.id,
                kind: descriptor.kind,
                heading: descriptor.heading,
                source: source.clone(),
                body: manuscript[section.body_range.clone()].to_owned(),
            })
        })
        .collect()
}

pub fn preview_structure(previous: &[ChapterRecord], source: &str) -> Result<SourceAlignment> {
    preview_with(previous, source, &super::contracts::TranslationChapters)
}

pub(super) fn preview_with(
    previous: &[ChapterRecord],
    source: &str,
    chapters: &dyn TranslationChapterEngine,
) -> Result<SourceAlignment> {
    let reconciliation = chapters.reconcile(previous, source)?;
    let ids: HashSet<_> = previous.iter().map(|chapter| chapter.id).collect();
    let (matches, new): (Vec<_>, Vec<_>) = reconciliation
        .chapters
        .into_iter()
        .partition(|chapter| ids.contains(&chapter.id));
    // Discard provisional IDs allocated by the chapter engine for insertions.
    // Repeated review must be stable; new IDs need a durable adoption transaction.
    Ok(SourceAlignment {
        sections: reconciliation.sections,
        matches,
        new_sections: new
            .into_iter()
            .map(|chapter| chapter.section_index)
            .collect(),
        unresolved_previous: reconciliation.unresolved_previous,
        unresolved_sections: reconciliation.unresolved_sections,
    })
}

pub fn plan_correspondence(
    previous: &[ChapterId],
    section_count: usize,
    assignments: &[SourceSectionAssignment],
) -> Result<SourceCorrespondencePlan> {
    let ids: HashSet<_> = previous.iter().copied().collect();
    ensure!(
        ids.len() == previous.len() && previous.iter().all(|id| !id.is_nil()),
        "Previous chapter identities must be non-nil and unique"
    );
    ensure!(
        section_count > 0
            && assignments.len() == section_count
            && assignments
                .iter()
                .enumerate()
                .all(|(index, assignment)| index == assignment.section_index),
        "Source correspondence requires every new section exactly once in source order"
    );
    let mut used = HashSet::new();
    for assignment in assignments {
        if let Some(id) = assignment.previous {
            ensure!(
                ids.contains(&id),
                "Source correspondence names an unknown previous chapter"
            );
            ensure!(
                used.insert(id),
                "A previous chapter identity cannot supply multiple new sections"
            );
        }
    }
    Ok(SourceCorrespondencePlan {
        assignments: assignments.to_vec(),
        retained_previous: previous
            .iter()
            .filter(|id| !used.contains(id))
            .copied()
            .collect(),
    })
}
