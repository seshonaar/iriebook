//! Filesystem facts and deletion for editorial history retention.
//!
//! The retention policy lives in [`crate::utilities::editorial_retention`]. This adapter only
//! reads the durable directory under the book lock, reports what it found, and removes the
//! exact files a plan names. It never decides that wording is disposable.

use super::{
    editorial_store::EditorialLease,
    translation_store::{local_folder, read_manifest, state_folder},
};
use crate::utilities::{
    editorial::SnapshotId,
    editorial_drafts::{EditorialToken, RefreshReview},
    editorial_retention::{RetentionCheckpoint, RetentionFacts, RetentionPlan, RetentionSnapshot},
};
use anyhow::{Context, Result, bail};
use std::{collections::HashSet, fs, path::Path};

const TRANSLATION: &[&str] = &[".iriebook", "translation"];
const SNAPSHOTS: &str = "snapshots";
const DRAFTS: &str = "drafts";
const REFRESH_REVIEWS: &str = "refresh-reviews";
const PENDING: &str = "pending-editorial.json";

impl EditorialLease<'_> {
    /// Read the retention facts under this lease. The current editorial state is validated
    /// first, so a malformed or missing state refuses cleanup instead of making every snapshot
    /// look unreferenced. A pending write returns a skip fact: recovery owns that decision.
    pub fn retention_facts(&self) -> Result<RetentionFacts> {
        let translation = state_folder(self.edition, TRANSLATION, false)?
            .context("Edition translation storage is missing")?;
        if translation.join(PENDING).try_exists()? {
            return Ok(RetentionFacts {
                pending: true,
                ..RetentionFacts::default()
            });
        }

        // Validates the current state and all snapshots it names. If the state is missing or
        // corrupt, cleanup must not infer that its evidence is dead.
        let _ = self.inspect()?;

        let checkpoints = self.retention_checkpoints(&translation)?;
        let local = local_folder(self.edition, &[], false)?;
        let snapshots = local
            .as_deref()
            .map(retention_snapshots)
            .transpose()?
            .unwrap_or_default();
        let mut external_snapshot_refs = external_snapshot_refs(&translation)?;
        if let Some(local) = &local {
            scan_references(local, &mut external_snapshot_refs)?;
        }
        let referenced_checkpoints = reviewed_checkpoints(local.as_deref())?;

        Ok(RetentionFacts {
            checkpoints,
            snapshots,
            external_snapshot_refs,
            referenced_checkpoints,
            pending: false,
        })
    }

    /// Remove exactly the checkpoint and snapshot files named by the plan. The caller holds
    /// the book lock, so no writer can introduce a reference between facts and deletion.
    pub fn apply_retention(&self, plan: &RetentionPlan) -> Result<()> {
        if plan.is_noop() {
            return Ok(());
        }
        let _translation = state_folder(self.edition, TRANSLATION, false)?
            .context("Edition translation storage is missing")?;
        let drafts = state_folder(self.edition, &[".iriebook", "translation", DRAFTS], false)?
            .context("Editor checkpoint storage is missing")?;
        for checkpoint in &plan.delete_checkpoints {
            remove_if_present(&drafts.join(format!("{}.json", checkpoint.id)))?;
        }
        sync_directory(&drafts)?;
        if let Some(local) = local_folder(self.edition, &[], false)? {
            let snapshots = local.join(SNAPSHOTS);
            for snapshot in &plan.delete_snapshots {
                remove_if_present(&snapshots.join(format!("{}.md", snapshot.id.as_str())))?;
            }
            sync_directory(&snapshots)?;
        }
        Ok(())
    }

    fn retention_checkpoints(&self, translation: &Path) -> Result<Vec<RetentionCheckpoint>> {
        let checkpoints = self.list_checkpoints()?;
        checkpoints
            .into_iter()
            .map(|checkpoint| {
                let path = translation
                    .join(DRAFTS)
                    .join(format!("{}.json", checkpoint.id));
                let metadata = fs::metadata(&path)
                    .with_context(|| format!("Editor checkpoint is missing: {}", path.display()))?;
                let mut snapshot_refs: HashSet<SnapshotId> = checkpoint
                    .baseline
                    .snapshot_references()
                    .into_iter()
                    .cloned()
                    .collect();
                snapshot_refs.extend(
                    checkpoint
                        .chapters
                        .iter()
                        .map(|chapter| chapter.text.clone()),
                );
                Ok(RetentionCheckpoint {
                    id: checkpoint.id,
                    dirty: checkpoint.is_dirty(),
                    snapshot_refs,
                    bytes: metadata.len(),
                    modified: metadata.modified().ok(),
                })
            })
            .collect()
    }
}

fn retention_snapshots(translation: &Path) -> Result<Vec<RetentionSnapshot>> {
    let folder = translation.join(SNAPSHOTS);
    if !folder.try_exists()? {
        return Ok(Vec::new());
    }
    let mut snapshots = Vec::new();
    for entry in fs::read_dir(&folder)? {
        let entry = entry?;
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some(stem) = name.strip_suffix(".md") else {
            continue;
        };
        let Ok(id) = SnapshotId::try_from(stem.to_owned()) else {
            continue;
        };
        let metadata = fs::metadata(&path)?;
        if !metadata.is_file() {
            continue;
        }
        snapshots.push(RetentionSnapshot {
            id,
            bytes: metadata.len(),
        });
    }
    snapshots.sort_by(|left, right| left.id.as_str().cmp(right.id.as_str()));
    Ok(snapshots)
}

fn external_snapshot_refs(translation: &Path) -> Result<HashSet<SnapshotId>> {
    let mut refs = HashSet::new();
    scan_references(translation, &mut refs)?;
    Ok(refs)
}

fn scan_references(folder: &Path, refs: &mut HashSet<SnapshotId>) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        let metadata = fs::symlink_metadata(&path)?;
        if metadata.file_type().is_symlink() {
            bail!(
                "Editorial state contains a symlink; preserve it and resolve externally: {}",
                path.display()
            );
        }
        if metadata.is_dir() {
            // Drafts are classified separately; snapshots cannot reference themselves.
            if name == DRAFTS || name == SNAPSHOTS {
                continue;
            }
            scan_references(&path, refs)?;
            continue;
        }
        if !metadata.is_file() {
            continue;
        }
        let bytes = fs::read(&path)
            .with_context(|| format!("Editorial state is unreadable: {}", path.display()))?;
        collect_snapshot_runs(&bytes, refs);
    }
    Ok(())
}

fn collect_snapshot_runs(bytes: &[u8], refs: &mut HashSet<SnapshotId>) {
    let mut start = 0;
    for (index, byte) in bytes.iter().enumerate() {
        if is_lower_hex(*byte) {
            continue;
        }
        collect_snapshot_run(&bytes[start..index], refs);
        start = index + 1;
    }
    collect_snapshot_run(&bytes[start..], refs);
}

fn collect_snapshot_run(run: &[u8], refs: &mut HashSet<SnapshotId>) {
    if run.len() != 64 {
        return;
    }
    let Ok(text) = std::str::from_utf8(run) else {
        return;
    };
    if let Ok(id) = SnapshotId::try_from(text.to_owned()) {
        refs.insert(id);
    }
}

fn is_lower_hex(byte: u8) -> bool {
    byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
}

fn reviewed_checkpoints(local: Option<&Path>) -> Result<HashSet<EditorialToken>> {
    let Some(folder) = local.map(|local| local.join(REFRESH_REVIEWS)) else {
        return Ok(HashSet::new());
    };
    if !folder.try_exists()? {
        return Ok(HashSet::new());
    }
    let mut ids = HashSet::new();
    for entry in fs::read_dir(&folder)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
            continue;
        }
        let review: RefreshReview = read_manifest(&path)?
            .with_context(|| format!("Refresh review is missing: {}", path.display()))?;
        ids.insert(review.checkpoint.id);
    }
    Ok(ids)
}

fn remove_if_present(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error)
            .with_context(|| format!("Failed to remove retained history file: {}", path.display())),
    }
}

fn sync_directory(path: &Path) -> Result<()> {
    #[cfg(unix)]
    if path.try_exists()? {
        fs::File::open(path)?.sync_all()?;
    }
    Ok(())
}
