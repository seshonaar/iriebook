//! Pure editorial transition rules shared by normal writes and crash recovery.

use crate::utilities::{
    editorial::{EditorialState, Snapshot},
    editorial_drafts::ChapterEdit,
};
use anyhow::{Context, Result, ensure};
use uuid::Uuid;

/// Construct both canonical and checkpoint publication with the same lossless
/// composition rule. The caller supplies revision identity; no clock, I/O, or
/// random allocation occurs in this algorithm.
pub fn plan_chapter_edits(
    expected: &EditorialState,
    edits: &[ChapterEdit],
    revision: Uuid,
) -> Result<(EditorialState, Vec<Snapshot>)> {
    ensure!(
        !revision.is_nil() && revision != expected.revision,
        "A save requires a new non-nil editorial revision identity"
    );
    ensure!(
        expected.chapters.len() == edits.len()
            && expected
                .chapters
                .iter()
                .zip(edits)
                .all(|(chapter, edit)| chapter.id == edit.id),
        "Explicit assignment must include every chapter once in source order"
    );
    let mut state = expected.clone();
    state.revision = revision;
    let mut snapshots = Vec::new();
    let mut manuscript = String::new();
    for (chapter, edit) in state.chapters.iter_mut().zip(edits) {
        let snapshot = Snapshot::new(edit.text.clone());
        chapter.working = snapshot.id.clone();
        manuscript.push_str(&snapshot.text);
        snapshots.push(snapshot);
    }
    let manuscript = Snapshot::new(manuscript);
    state.manuscript = manuscript.id.clone();
    snapshots.push(manuscript);
    Ok((state, snapshots))
}

pub fn validate_transition(previous: Option<&EditorialState>, next: &EditorialState) -> Result<()> {
    if let Some(previous) = previous {
        ensure!(
            previous.edition_id == next.edition_id && previous.source_id == next.source_id,
            "Editorial identity and lineage cannot be replaced"
        );
        ensure!(
            previous.revision != next.revision,
            "A save requires a new editorial revision identity"
        );
        for old in &previous.chapters {
            let updated = next.chapters.iter().find(|c| c.id == old.id).context(
                "Prior chapters must be retained until explicit structural reconciliation",
            )?;
            ensure!(
                updated.acceptances.starts_with(&old.acceptances),
                "Prior acceptance evidence cannot be removed or rewritten"
            );
        }
        for updated in &next.chapters {
            let prior_count = previous
                .chapters
                .iter()
                .find(|c| c.id == updated.id)
                .map_or(0, |c| c.acceptances.len());
            for accepted in &updated.acceptances[prior_count..] {
                ensure!(
                    accepted.source_manuscript == next.source
                        && accepted.source == updated.source
                        && accepted.translation == updated.working,
                    "New acceptance must describe the current whole chapter and its captured source"
                );
            }
        }
    } else {
        ensure!(
            next.chapters.iter().all(|c| c.acceptances.is_empty()),
            "Initial chapters cannot arrive silently accepted"
        );
    }
    Ok(())
}
