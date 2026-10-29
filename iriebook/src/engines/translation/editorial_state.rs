//! Pure editorial transition rules shared by normal writes and crash recovery.

use crate::utilities::editorial::EditorialState;
use anyhow::{Context, Result, ensure};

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
