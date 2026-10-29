//! Durable editor branches and immutable Refresh observations. No checkpoint
//! silently becomes the canonical manuscript merely because it was reopened.

use super::{
    editorial_store::{EditorialStore, edition_manifest, validate_state},
    translation_store::{TranslationWriteLock, atomic_write, lock, read_manifest, state_folder},
};
use crate::{
    engines::translation::editorial_state::validate_transition,
    utilities::{
        editorial::Snapshot,
        editorial_drafts::{DraftCheckpoint, EditorialToken, RefreshReview},
        translation::{TRANSLATION_FORMAT_VERSION, validate_version},
    },
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub struct EditorialDraftStore;

impl EditorialDraftStore {
    pub fn load(edition: &Path, id: EditorialToken) -> Result<DraftCheckpoint> {
        let _lock = book_lock(edition)?;
        read_draft(edition, id)
    }

    pub fn list(edition: &Path) -> Result<Vec<DraftCheckpoint>> {
        let _lock = book_lock(edition)?;
        identifiers(edition, "drafts")?
            .into_iter()
            .map(|id| read_draft(edition, id))
            .collect()
    }

    pub fn save(
        edition: &Path,
        expected: Option<&DraftCheckpoint>,
        updated: &DraftCheckpoint,
        snapshots: &[Snapshot],
    ) -> Result<()> {
        let _lock = book_lock(edition)?;
        validate_shape(updated)?;
        let folder = subfolder(edition, "drafts", true)?.unwrap();
        let path = folder.join(format!("{}.json", updated.id));
        let current: Option<DraftCheckpoint> = read_manifest(&path)?;
        ensure!(
            current.as_ref() == expected,
            "Editor checkpoint changed; preserve pending input and reload explicitly"
        );
        if let Some(expected) = expected {
            validate_draft(edition, expected)?;
            ensure!(
                updated.id == expected.id
                    && updated.baseline == expected.baseline
                    && updated.revision != expected.revision,
                "A draft edit cannot replace its saved baseline or reuse its revision"
            );
        }
        EditorialStore::write_snapshots_locked(edition, snapshots)?;
        validate_draft(edition, updated)?;
        atomic_write(&path, updated, current.is_some())
    }

    /// Publish an already durable branch, checking its checkpoint and canonical
    /// baselines under one book lock before any manuscript write.
    pub fn publish(
        edition: &Path,
        expected: &DraftCheckpoint,
        updated: &DraftCheckpoint,
        snapshots: &[Snapshot],
    ) -> Result<()> {
        let _lock = book_lock(edition)?;
        ensure_current(edition, expected)?;
        validate_successor(expected, updated)?;
        let folder = state_folder(edition, &[".iriebook", "translation"], false)?.unwrap();
        EditorialStore::prepare_locked(
            edition,
            &folder,
            Some(&expected.baseline),
            &updated.baseline,
            snapshots,
            None,
        )?;
        EditorialStore::finish_locked(edition, &folder)?;
        atomic_write(&draft_path(edition, updated.id)?, updated, true)
    }

    pub fn capture_review(
        edition: &Path,
        expected: &DraftCheckpoint,
        external_source: String,
    ) -> Result<RefreshReview> {
        let _lock = book_lock(edition)?;
        ensure_current(edition, expected)?;
        let (observed, manuscript) = EditorialStore::inspect_locked(edition)?;
        let manuscript = Snapshot::new(manuscript);
        let source = Snapshot::new(external_source);
        EditorialStore::write_snapshots_locked(edition, &[manuscript.clone(), source.clone()])?;
        let review = RefreshReview {
            format_version: TRANSLATION_FORMAT_VERSION,
            id: EditorialToken::new_v4(),
            checkpoint: expected.clone(),
            observed,
            external_manuscript: manuscript.id,
            external_source: source.id,
        };
        let folder = subfolder(edition, "refresh-reviews", true)?.unwrap();
        atomic_write(&folder.join(format!("{}.json", review.id)), &review, false)?;
        Ok(review)
    }

    pub fn load_review(edition: &Path, id: EditorialToken) -> Result<RefreshReview> {
        let _lock = book_lock(edition)?;
        read_review(edition, id)
    }

    /// Verify the current branch, saved state, and external manuscript under one
    /// book lock. Source stays pinned to explicit Refresh, never a live disk read.
    pub fn current_review(
        edition: &Path,
        expected: &DraftCheckpoint,
        id: EditorialToken,
    ) -> Result<RefreshReview> {
        let _lock = book_lock(edition)?;
        ensure_current(edition, expected)?;
        let review = read_review(edition, id)?;
        ensure!(
            review.checkpoint == *expected,
            "Refresh review is outdated after local edits; Refresh again"
        );
        let (observed, manuscript) = EditorialStore::inspect_locked(edition)?;
        ensure!(
            observed == review.observed
                && crate::utilities::editorial::SnapshotId::for_text(&manuscript)
                    == review.external_manuscript,
            "Saved state or external manuscript changed after Refresh; Refresh again"
        );
        Ok(review)
    }

    pub fn list_reviews(edition: &Path) -> Result<Vec<RefreshReview>> {
        let _lock = book_lock(edition)?;
        identifiers(edition, "refresh-reviews")?
            .into_iter()
            .map(|id| read_review(edition, id))
            .collect()
    }

    pub fn resolve(
        edition: &Path,
        expected: &DraftCheckpoint,
        review_id: EditorialToken,
        updated: &DraftCheckpoint,
        snapshots: &[Snapshot],
    ) -> Result<()> {
        let _lock = book_lock(edition)?;
        ensure_current(edition, expected)?;
        let review = read_review(edition, review_id)?;
        ensure!(
            review.checkpoint == *expected,
            "Refresh review is outdated after local edits; Refresh again"
        );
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
        validate_transition(Some(&expected.baseline), &updated.baseline)?;
        ensure!(
            updated.baseline.source == review.observed.source,
            "Translation reconciliation cannot adopt new source coverage"
        );
        let folder = state_folder(edition, &[".iriebook", "translation"], false)?.unwrap();
        EditorialStore::prepare_locked(
            edition,
            &folder,
            Some(&review.observed),
            &updated.baseline,
            snapshots,
            Some(&review.external_manuscript),
        )?;
        EditorialStore::finish_locked(edition, &folder)?;
        // A crash before this checkpoint update leaves BOTH the branch and the
        // committed manuscript recoverable. A stale branch cannot overwrite it.
        atomic_write(&draft_path(edition, updated.id)?, updated, true)
    }
}

fn book_lock(edition: &Path) -> Result<TranslationWriteLock> {
    edition_manifest(edition)?;
    let folder =
        state_folder(edition, &[".iriebook"], false)?.context("Edition storage is missing")?;
    lock(&folder)
}

fn subfolder(edition: &Path, name: &str, create: bool) -> Result<Option<PathBuf>> {
    state_folder(edition, &[".iriebook", "translation", name], create)
}

fn draft_path(edition: &Path, id: EditorialToken) -> Result<PathBuf> {
    ensure!(!id.is_nil(), "Checkpoint identity must not be nil");
    Ok(subfolder(edition, "drafts", false)?
        .context("Editor checkpoints are missing")?
        .join(format!("{id}.json")))
}

fn identifiers(edition: &Path, name: &str) -> Result<Vec<EditorialToken>> {
    let Some(folder) = subfolder(edition, name, false)? else {
        return Ok(Vec::new());
    };
    let mut ids = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "json") {
            let id = EditorialToken::parse_str(
                path.file_stem()
                    .and_then(|n| n.to_str())
                    .context("Checkpoint filename is not UTF-8")?,
            )?;
            ensure!(!id.is_nil(), "Checkpoint identity must not be nil");
            ids.push(id);
        }
    }
    ids.sort();
    Ok(ids)
}

fn read_draft(edition: &Path, id: EditorialToken) -> Result<DraftCheckpoint> {
    let checkpoint: DraftCheckpoint =
        read_manifest(&draft_path(edition, id)?)?.context("Editor checkpoint is missing")?;
    ensure!(
        checkpoint.id == id,
        "Checkpoint filename and identity do not match"
    );
    validate_draft(edition, &checkpoint)?;
    Ok(checkpoint)
}

fn ensure_current(edition: &Path, expected: &DraftCheckpoint) -> Result<()> {
    ensure!(
        read_draft(edition, expected.id)? == *expected,
        "Editor checkpoint changed; preserve pending input and reload explicitly"
    );
    Ok(())
}

fn validate_shape(checkpoint: &DraftCheckpoint) -> Result<()> {
    validate_version(checkpoint.format_version)?;
    ensure!(
        !checkpoint.id.is_nil() && !checkpoint.revision.is_nil(),
        "Editor identities must not be nil"
    );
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

fn validate_draft(edition: &Path, checkpoint: &DraftCheckpoint) -> Result<()> {
    validate_shape(checkpoint)?;
    validate_state(edition, &edition_manifest(edition)?, &checkpoint.baseline)?;
    for chapter in &checkpoint.chapters {
        EditorialStore::read_snapshot(edition, &chapter.text)?;
    }
    Ok(())
}

fn validate_successor(expected: &DraftCheckpoint, updated: &DraftCheckpoint) -> Result<()> {
    validate_shape(updated)?;
    ensure!(
        expected.id == updated.id && expected.revision != updated.revision,
        "Checkpoint identity must persist and revision must advance"
    );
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

fn read_review(edition: &Path, id: EditorialToken) -> Result<RefreshReview> {
    ensure!(!id.is_nil(), "Refresh identity must not be nil");
    let folder =
        subfolder(edition, "refresh-reviews", false)?.context("Refresh review is missing")?;
    let review: RefreshReview =
        read_manifest(&folder.join(format!("{id}.json")))?.context("Refresh review is missing")?;
    ensure!(
        review.id == id,
        "Refresh filename and identity do not match"
    );
    validate_draft(edition, &review.checkpoint)?;
    validate_state(edition, &edition_manifest(edition)?, &review.observed)?;
    EditorialStore::read_snapshot(edition, &review.external_manuscript)?;
    EditorialStore::read_snapshot(edition, &review.external_source)?;
    Ok(review)
}
