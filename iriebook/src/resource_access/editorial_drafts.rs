//! Durable editor branches and immutable Refresh observations. No checkpoint
//! silently becomes the canonical manuscript merely because it was reopened.

use super::{
    editorial_store::{EditorialLease, EditorialStore, edition_manifest, validate_state},
    translation_store::{
        TranslationWriteLock, atomic_write, local_folder, lock, read_manifest, state_folder,
    },
};
use crate::utilities::{
    editorial::Snapshot,
    editorial_drafts::{DraftCheckpoint, EditorialToken, RefreshReview},
    translation::{TRANSLATION_FORMAT_VERSION, validate_version},
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub struct EditorialDraftStore;

impl EditorialDraftStore {
    pub fn load_review(edition: &Path, id: EditorialToken) -> Result<RefreshReview> {
        let _lock = book_lock(edition)?;
        read_review(edition, id)
    }

    pub fn list_reviews(edition: &Path) -> Result<Vec<RefreshReview>> {
        let _lock = book_lock(edition)?;
        identifiers(edition, "refresh-reviews")?
            .into_iter()
            .map(|id| read_review(edition, id))
            .collect()
    }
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
}

impl EditorialLease<'_> {
    pub fn load_checkpoint(&self, id: EditorialToken) -> Result<DraftCheckpoint> {
        read_draft(self.edition, id)
    }

    pub fn checkpoint_ids(&self) -> Result<Vec<EditorialToken>> {
        identifiers(self.edition, "drafts")
    }

    pub fn quarantine_checkpoint(&self, id: EditorialToken) -> Result<PathBuf> {
        let source = draft_path(self.edition, id)?;
        let metadata = fs::symlink_metadata(&source)
            .with_context(|| format!("Editor checkpoint is unavailable: {}", source.display()))?;
        ensure!(
            metadata.is_file() && !metadata.file_type().is_symlink(),
            "Local editor checkpoint is not a regular file; preserve it externally: {}",
            source.display()
        );
        let folder = local_folder(self.edition, &["quarantine", "drafts"], true)?
            .context("Local quarantine storage is unavailable")?;
        let destination = unused_quarantine_path(&folder, id)?;
        fs::rename(&source, &destination).with_context(|| {
            format!(
                "Cannot move local editor checkpoint {} to {}",
                source.display(),
                destination.display()
            )
        })?;
        Ok(destination)
    }

    pub fn list_checkpoints(&self) -> Result<Vec<DraftCheckpoint>> {
        identifiers(self.edition, "drafts")?
            .into_iter()
            .map(|id| read_draft(self.edition, id))
            .collect()
    }

    pub fn ensure_checkpoint(&self, expected: &DraftCheckpoint) -> Result<()> {
        ensure_current(self.edition, expected)
    }

    pub fn save_checkpoint(
        &self,
        expected: Option<&DraftCheckpoint>,
        updated: &DraftCheckpoint,
        snapshots: &[Snapshot],
    ) -> Result<()> {
        let edition = self.edition;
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

    /// Advance a checkpoint only after its baseline is the committed state.
    /// A crash before this step preserves both the branch and canonical revision.
    pub fn advance_checkpoint(
        &self,
        expected: &DraftCheckpoint,
        updated: &DraftCheckpoint,
    ) -> Result<()> {
        let edition = self.edition;
        ensure_current(edition, expected)?;
        validate_draft(edition, updated)?;
        ensure!(
            expected.id == updated.id && expected.revision != updated.revision,
            "Checkpoint identity must persist and revision must advance"
        );
        ensure!(
            self.load()?.as_ref() == Some(&updated.baseline),
            "Checkpoint advancement requires its committed baseline"
        );
        atomic_write(&draft_path(edition, updated.id)?, updated, true)
    }

    pub fn capture_review(
        &self,
        expected: &DraftCheckpoint,
        external_source: String,
    ) -> Result<RefreshReview> {
        let edition = self.edition;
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

    pub fn load_review(&self, id: EditorialToken) -> Result<RefreshReview> {
        read_review(self.edition, id)
    }

    /// Verify the current branch, saved state, and external manuscript under one
    /// book lock. Source stays pinned to explicit Refresh, never a live disk read.
    pub fn current_review(
        &self,
        expected: &DraftCheckpoint,
        id: EditorialToken,
    ) -> Result<RefreshReview> {
        let edition = self.edition;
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
}

fn book_lock(edition: &Path) -> Result<TranslationWriteLock> {
    edition_manifest(edition)?;
    let folder =
        state_folder(edition, &[".iriebook"], false)?.context("Edition storage is missing")?;
    lock(&folder)
}

fn subfolder(edition: &Path, name: &str, create: bool) -> Result<Option<PathBuf>> {
    if name == "refresh-reviews" {
        local_folder(edition, &[name], create)
    } else {
        state_folder(edition, &[".iriebook", "translation", name], create)
    }
}

fn unused_quarantine_path(folder: &Path, id: EditorialToken) -> Result<PathBuf> {
    for attempt in 0u32.. {
        let name = if attempt == 0 {
            format!("{id}.json")
        } else {
            format!("{id}-{attempt}.json")
        };
        let candidate = folder.join(name);
        match fs::symlink_metadata(&candidate) {
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(candidate),
            Err(error) => return Err(error.into()),
        }
    }
    unreachable!("a finite quarantine directory cannot exhaust names")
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
