//! Lazy migration from the legacy portable-history layout to local-only review evidence.
//!
//! Translation state and the snapshots it names remain portable. Historical operations,
//! assessments, knowledge revisions, pre-edit records, Refresh reviews and snapshots named by
//! none of the current state are moved under `.iriebook/local/translation/`, which is ignored
//! by Git. The active translation state is never rewritten, so local checkpoints and an older
//! app build can still read it.

use super::{
    editorial_store::{EditorialLease, EditorialStore},
    translation_store::{local_folder, read_manifest, state_folder},
};
use crate::utilities::editorial::{EditorialState, SnapshotId};
use anyhow::{Context, Result, bail, ensure};
use std::{collections::HashSet, fs, path::Path};

const TRANSLATION: &[&str] = &[".iriebook", "translation"];
const LEGACY_DIRS: &[&str] = &[
    "operations",
    "assessments",
    "knowledge-revisions",
    "refresh-reviews",
];

impl EditorialStore {
    /// Move legacy history out of the portable edition store. Idempotent and safe while a
    /// checkpoint exists: moved snapshot text stays readable through the local cache.
    pub fn migrate_local_history_locked(lease: &EditorialLease<'_>) -> Result<()> {
        migrate_local_history(lease.edition)
    }
}

pub(super) fn migrate_local_history(edition: &Path) -> Result<()> {
    let Some(translation) = state_folder(edition, TRANSLATION, false)? else {
        return Ok(());
    };
    let Some(state) = read_manifest::<EditorialState>(&translation.join("chapters.json"))? else {
        return Ok(());
    };
    let referenced: HashSet<SnapshotId> =
        state.snapshot_references().into_iter().cloned().collect();

    move_legacy_sidecars(edition, &translation)?;
    move_unreferenced_snapshots(edition, &referenced)?;
    Ok(())
}

fn move_legacy_sidecars(edition: &Path, translation: &Path) -> Result<()> {
    let entries: Vec<_> = fs::read_dir(translation)?.collect::<std::io::Result<_>>()?;
    for entry in entries {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let legacy = LEGACY_DIRS.contains(&name)
            || (name.starts_with("knowledge-before-") && name.ends_with(".json"));
        if !legacy {
            continue;
        }
        let source = entry.path();
        let destination = if LEGACY_DIRS.contains(&name) {
            local_folder(edition, &[name], true)?.unwrap()
        } else {
            local_folder(edition, &[], true)?.unwrap().join(name)
        };
        move_path(&source, &destination)?;
    }
    Ok(())
}

fn move_unreferenced_snapshots(edition: &Path, referenced: &HashSet<SnapshotId>) -> Result<()> {
    let Some(snapshots) = state_folder(edition, &[".iriebook", "translation", "snapshots"], false)?
    else {
        return Ok(());
    };
    let entries: Vec<_> = fs::read_dir(&snapshots)?.collect::<std::io::Result<_>>()?;
    for entry in entries {
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)?;
        ensure!(
            !metadata.file_type().is_symlink(),
            "Editorial snapshot must not be a symlink: {}",
            path.display()
        );
        if !metadata.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some(stem) = name.strip_suffix(".md") else {
            continue;
        };
        let Ok(id) = SnapshotId::try_from(stem.to_owned()) else {
            continue;
        };
        if referenced.contains(&id) {
            continue;
        }
        let destination = local_folder(edition, &["snapshots"], true)?
            .unwrap()
            .join(name);
        move_path(&path, &destination)?;
    }
    Ok(())
}

fn move_path(source: &Path, destination: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(source)?;
    if metadata.file_type().is_symlink() {
        bail!(
            "Legacy translation history contains a symlink; preserve it and resolve externally: {}",
            source.display()
        );
    }
    if metadata.is_dir() {
        if let Ok(existing) = fs::symlink_metadata(destination) {
            if existing.file_type().is_symlink() || !existing.is_dir() {
                bail!(
                    "Local translation history path conflicts with its legacy directory: {}",
                    destination.display()
                );
            }
        } else {
            fs::create_dir_all(destination)?;
        }
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            let name = entry.file_name();
            move_path(&entry.path(), &destination.join(name))?;
        }
        fs::remove_dir(source)?;
        return Ok(());
    }
    if !metadata.is_file() {
        return Ok(());
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::symlink_metadata(destination) {
        Ok(existing) if existing.file_type().is_symlink() || !existing.is_file() => bail!(
            "Local translation history path conflicts with a legacy file: {}",
            destination.display()
        ),
        Ok(_) => {
            if fs::read(source)? != fs::read(destination)? {
                bail!(
                    "Local translation history already exists with different content; preserve both: {}",
                    destination.display()
                );
            }
            fs::remove_file(source)?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::rename(source, destination).with_context(|| {
                format!(
                    "Cannot move legacy history file {} to {}",
                    source.display(),
                    destination.display()
                )
            })?;
        }
        Err(error) => return Err(error.into()),
    }
    Ok(())
}
