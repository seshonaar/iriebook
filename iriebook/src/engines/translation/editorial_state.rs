//! Pure editorial transition rules shared by normal writes and crash recovery.

use crate::utilities::{
    editorial::{ChapterAcceptance, EditorialState, Snapshot},
    editorial_drafts::ChapterEdit,
    translation_chapters::ChapterId,
};
use anyhow::{Context, Result, ensure};
use uuid::Uuid;

/// Evidence construction has one home for canonical and pending chapter acceptance.
/// The orchestration layer supplies clock and identities explicitly.
pub fn append_acceptance(
    state: &mut EditorialState,
    id: ChapterId,
    acceptance_id: Uuid,
    accepted_at: chrono::DateTime<chrono::Utc>,
) -> Result<()> {
    ensure!(
        !acceptance_id.is_nil(),
        "Acceptance identity must not be nil"
    );
    if state
        .metadata
        .as_ref()
        .is_some_and(|metadata| metadata.id == id)
    {
        let metadata = state.metadata.as_mut().expect("checked above");
        metadata.acceptances.push(ChapterAcceptance {
            acceptance_id,
            accepted_at,
            source_manuscript: state.source.clone(),
            source: metadata.source.clone(),
            translation: metadata.working.clone(),
        });
        metadata.applied = Some(metadata.working.clone());
        return Ok(());
    }
    let chapter = state
        .chapters
        .iter_mut()
        .find(|chapter| chapter.id == id)
        .context("Chapter does not belong to this edition")?;
    ensure!(
        chapter.is_published(),
        "A retired chapter cannot be accepted; restore it to publication first"
    );
    chapter.acceptances.push(ChapterAcceptance {
        acceptance_id,
        accepted_at,
        source_manuscript: chapter
            .captured_manuscript
            .clone()
            .unwrap_or_else(|| state.source.clone()),
        source: chapter.source.clone(),
        translation: chapter.working.clone(),
    });
    Ok(())
}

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
        if chapter.is_published() {
            manuscript.push_str(&snapshot.text);
        }
        snapshots.push(snapshot);
    }
    let manuscript = Snapshot::new(manuscript);
    state.manuscript = manuscript.id.clone();
    snapshots.push(manuscript);
    Ok((state, snapshots))
}

/// Advance the chapter's covered source to one adopted observation and append the
/// acceptance that proves the current working text. The caller has already checked that all
/// source changes are resolved. The observed descriptor supplies kind and heading so the new
/// captured section validates against the observed manuscript.
pub fn advance_source_coverage(
    expected: &EditorialState,
    chapter: ChapterId,
    observed: &crate::utilities::source_structure::ObservedSourceChapter,
    revision: Uuid,
    acceptance: Uuid,
    at: chrono::DateTime<chrono::Utc>,
) -> Result<EditorialState> {
    ensure!(
        !acceptance.is_nil(),
        "Source coverage advancement needs a real acceptance identity"
    );
    ensure!(
        !revision.is_nil(),
        "Source coverage advancement needs a real revision identity"
    );
    let mut next = expected.clone();
    next.revision = revision;
    let target = next
        .chapters
        .iter_mut()
        .find(|candidate| candidate.id == chapter)
        .context("Chapter does not belong to this edition")?;
    target.kind = observed.kind;
    target.heading = observed.heading.clone();
    target.source = observed.source.clone();
    target.captured_manuscript = Some(observed.manuscript.clone());
    target.source_resolutions.clear();
    append_acceptance(&mut next, chapter, acceptance, at)?;
    validate_transition(Some(expected), &next)?;
    Ok(next)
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
            if updated.covered_source() == old.covered_source() {
                for prior in &old.source_resolutions {
                    ensure!(
                        updated
                            .source_resolutions
                            .iter()
                            .any(|current| current.change() == prior.change()),
                        "Prior source resolutions cannot be removed without advancing coverage"
                    );
                }
            }
        }
        for updated in &next.chapters {
            if previous
                .chapters
                .iter()
                .all(|chapter| chapter.id != updated.id)
            {
                ensure!(
                    updated.source_resolutions.is_empty(),
                    "A new chapter cannot arrive with source resolutions"
                );
            }
        }
        for updated in &next.chapters {
            let prior_count = previous
                .chapters
                .iter()
                .find(|c| c.id == updated.id)
                .map_or(0, |c| c.acceptances.len());
            for accepted in &updated.acceptances[prior_count..] {
                ensure!(
                    accepted.source_manuscript
                        == updated
                            .captured_manuscript
                            .as_ref()
                            .unwrap_or(&next.source)
                            .clone()
                        && accepted.source == updated.source
                        && accepted.translation == updated.working,
                    "New acceptance must describe the current whole chapter and its captured source"
                );
            }
        }
        match (&previous.metadata, &next.metadata) {
            (Some(old), Some(new)) => {
                ensure!(
                    old.id == new.id,
                    "Metadata chapter identity cannot be replaced"
                );
                ensure!(
                    new.acceptances.starts_with(&old.acceptances),
                    "Prior metadata acceptance evidence cannot be removed or rewritten"
                );
                // A source projection may advance only through an explicit
                // original-book refresh, which keeps the applied publication
                // projection and every acceptance record intact.
                ensure!(
                    old.source == new.source || old.applied == new.applied,
                    "Metadata source refresh cannot accept new values implicitly"
                );
                let prior_count = old.acceptances.len();
                for accepted in &new.acceptances[prior_count..] {
                    ensure!(
                        accepted.source_manuscript == next.source
                            && accepted.source == new.source
                            && accepted.translation == new.working,
                        "New metadata acceptance must describe the current source and working text"
                    );
                }
            }
            (Some(_), None) => anyhow::bail!("Metadata chapter cannot be removed"),
            (None, Some(new)) => ensure!(
                new.acceptances.is_empty(),
                "Metadata chapter cannot arrive silently accepted"
            ),
            (None, None) => {}
        }
    } else {
        ensure!(
            next.chapters.iter().all(|c| c.acceptances.is_empty()),
            "Initial chapters cannot arrive silently accepted"
        );
    }
    Ok(())
}
