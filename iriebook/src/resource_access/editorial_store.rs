//! Snapshot-backed editorial persistence and explicit two-file recovery.
//!
//! Publish immutable outputs, then transaction intent, then canonical manuscript,
//! then the authoritative chapter manifest. An interrupted intent blocks ordinary
//! writes until explicitly finished. Noncooperating external edits are never
//! replaced unless they still exactly match the transaction's recorded baseline.

use super::translation_store::{
    TranslationStore, atomic_write, atomic_write_bytes, ensure_regular_file, lock, read_manifest,
    state_folder,
};
use crate::{
    engines::translation::{chapters::detect_sections, editorial_state::validate_transition},
    utilities::{
        editorial::{EditorialState, PendingEditorialWrite, Snapshot, SnapshotId},
        translation::{EditionManifest, TRANSLATION_FORMAT_VERSION, validate_version},
    },
};
use anyhow::{Context, Result, ensure};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

const PARTS: &[&str] = &[".iriebook", "translation"];
const STATE: &str = "chapters.json";
const PENDING: &str = "pending-editorial.json";

pub struct EditorialStore;

impl EditorialStore {
    /// Validate registered source/edition lineage; no source refresh is implicit.
    pub fn initial_source(source: &Path, edition: &Path) -> Result<String> {
        let source_folder = source.parent().context("Source has no parent")?;
        let project =
            TranslationStore::load_source(source_folder)?.context("Source is not registered")?;
        let manifest = edition_manifest(edition)?;
        ensure!(
            TranslationStore::load_edition(source_folder)?.is_none(),
            "An edition cannot be a source"
        );
        ensure!(
            project.source_id == manifest.source_id,
            "Source and edition lineage do not match"
        );
        ensure!(
            source.file_name().and_then(|v| v.to_str()) == Some(project.manuscript.as_str()),
            "Source path is not its registered manuscript"
        );
        read_text(source)
    }

    pub fn load(edition: &Path) -> Result<Option<EditorialState>> {
        let folder = folder(edition)?;
        let _lock = lock(folder.parent().unwrap())?;
        let manifest = edition_manifest(edition)?;
        ensure_no_pending(&folder)?;
        let state: Option<EditorialState> = read_manifest(&folder.join(STATE))?;
        if let Some(state) = &state {
            validate_state(edition, &manifest, state)?;
            ensure_manuscript(edition, &manifest, &state.manuscript)?;
        }
        Ok(state)
    }

    /// Explicit inspection tolerates a changed canonical manuscript, but never
    /// invalid manifests, missing snapshots, or an unfinished write transaction.
    pub fn inspect(edition: &Path) -> Result<(EditorialState, String)> {
        let folder = folder(edition)?;
        let _lock = lock(folder.parent().unwrap())?;
        Self::inspect_locked(edition)
    }

    pub(super) fn inspect_locked(edition: &Path) -> Result<(EditorialState, String)> {
        let manifest = edition_manifest(edition)?;
        ensure_no_pending(&folder(edition)?)?;
        let state = read_manifest(&folder(edition)?.join(STATE))?
            .context("Editorial workspace has not been initialized")?;
        validate_state(edition, &manifest, &state)?;
        Ok((state, read_text(&edition.join(&manifest.manuscript))?))
    }

    pub fn read_snapshot(edition: &Path, id: &SnapshotId) -> Result<String> {
        let snapshots = state_folder(edition, &[".iriebook", "translation", "snapshots"], false)?
            .context("Editorial snapshots are missing")?;
        let text = read_text(&snapshots.join(format!("{}.md", id.as_str())))?;
        ensure!(
            SnapshotId::for_text(&text) == *id,
            "Editorial snapshot content hash does not match; preserve files and resolve externally"
        );
        Ok(text)
    }

    /// First phase of a save, also the crash/restart seam. No manuscript change
    /// occurs here. Snapshot leftovers from a failed preparation remain recoverable.
    pub fn prepare(
        edition: &Path,
        expected: Option<&EditorialState>,
        next: &EditorialState,
        snapshots: &[Snapshot],
    ) -> Result<()> {
        let folder = folder(edition)?;
        let _lock = lock(folder.parent().unwrap())?;
        Self::prepare_locked(edition, &folder, expected, next, snapshots, None)
    }

    /// Normal writes hold one lock through both publication phases. The separate
    /// prepare/finish APIs remain the explicit interrupted-write recovery seam.
    pub fn commit(
        edition: &Path,
        expected: Option<&EditorialState>,
        next: &EditorialState,
        snapshots: &[Snapshot],
    ) -> Result<()> {
        let folder = folder(edition)?;
        let _lock = lock(folder.parent().unwrap())?;
        Self::prepare_locked(edition, &folder, expected, next, snapshots, None)?;
        Self::finish_locked(edition, &folder)?;
        Ok(())
    }

    pub(super) fn prepare_locked(
        edition: &Path,
        folder: &Path,
        expected: Option<&EditorialState>,
        next: &EditorialState,
        snapshots: &[Snapshot],
        observed_manuscript: Option<&SnapshotId>,
    ) -> Result<()> {
        let manifest = edition_manifest(edition)?;
        ensure_no_pending(folder)?;
        let current: Option<EditorialState> = read_manifest(&folder.join(STATE))?;
        ensure!(
            current.as_ref() == expected,
            "Editorial state changed since it was loaded; Refresh and reconcile before saving"
        );
        if let Some(current) = &current {
            validate_state(edition, &manifest, current)?;
        }
        let previous_manuscript = observed_manuscript
            .cloned()
            .or_else(|| expected.map(|s| s.manuscript.clone()))
            .unwrap_or_else(|| SnapshotId::for_text(""));
        if let Some(observed) = observed_manuscript {
            Self::read_snapshot(edition, observed)?;
        }
        ensure_manuscript(edition, &manifest, &previous_manuscript)?;
        validate_transition(expected, next)?;
        Self::write_snapshots_locked(edition, snapshots)?;
        validate_state(edition, &manifest, next)?;
        let intent = PendingEditorialWrite {
            format_version: TRANSLATION_FORMAT_VERSION,
            previous: expected.cloned(),
            next: next.clone(),
            observed_manuscript: observed_manuscript.cloned(),
        };
        atomic_write(&folder.join(PENDING), &intent, false)
    }

    /// Finish immediately after prepare, or by explicit recovery after restart.
    /// Reject any third manuscript/manifest revision rather than picking a side.
    pub fn finish_prepared(edition: &Path) -> Result<EditorialState> {
        let folder = folder(edition)?;
        let _lock = lock(folder.parent().unwrap())?;
        Self::finish_locked(edition, &folder)
    }

    pub(super) fn finish_locked(edition: &Path, folder: &Path) -> Result<EditorialState> {
        let manifest = edition_manifest(edition)?;
        let intent: PendingEditorialWrite = read_manifest(&folder.join(PENDING))?
            .context("No interrupted editorial save is available")?;
        validate_version(intent.format_version)?;
        validate_transition(intent.previous.as_ref(), &intent.next)?;
        validate_state(edition, &manifest, &intent.next)?;
        if let Some(observed) = &intent.observed_manuscript {
            Self::read_snapshot(edition, observed)?;
        }
        let current: Option<EditorialState> = read_manifest(&folder.join(STATE))?;
        if let Some(current) = &current {
            validate_state(edition, &manifest, current)?;
        }
        let manuscript = read_text(&edition.join(&manifest.manuscript))?;
        let manuscript_id = SnapshotId::for_text(&manuscript);
        if current.as_ref() == Some(&intent.next) {
            ensure!(
                manuscript_id == intent.next.manuscript,
                "Committed manuscript changed externally; preserve both revisions and reconcile"
            );
        } else {
            ensure!(
                current == intent.previous,
                "Editorial manifest changed during interrupted save; preserve files and reconcile"
            );
            let prior_id = intent
                .observed_manuscript
                .clone()
                .or_else(|| intent.previous.as_ref().map(|s| s.manuscript.clone()))
                .unwrap_or_else(|| SnapshotId::for_text(""));
            ensure!(
                manuscript_id == prior_id || manuscript_id == intent.next.manuscript,
                "Manuscript changed externally during save; preserve local snapshots and external text for reconciliation"
            );
            let text = Self::read_snapshot(edition, &intent.next.manuscript)?;
            if manuscript_id != intent.next.manuscript {
                atomic_write_bytes(&edition.join(&manifest.manuscript), text.as_bytes(), true)?;
            }
            atomic_write(&folder.join(STATE), &intent.next, current.is_some())?;
        }
        fs::remove_file(folder.join(PENDING))?;
        #[cfg(unix)]
        fs::File::open(folder)?.sync_all()?;
        Ok(intent.next)
    }

    pub(super) fn write_snapshots_locked(edition: &Path, snapshots: &[Snapshot]) -> Result<()> {
        let folder =
            state_folder(edition, &[".iriebook", "translation", "snapshots"], true)?.unwrap();
        for snapshot in snapshots {
            ensure!(
                snapshot.id == SnapshotId::for_text(&snapshot.text),
                "Snapshot payload does not match its reference"
            );
            let path = folder.join(format!("{}.md", snapshot.id.as_str()));
            match fs::symlink_metadata(&path) {
                Ok(_) => ensure!(
                    Self::read_snapshot(edition, &snapshot.id)? == snapshot.text,
                    "Immutable snapshot cannot be replaced"
                ),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    atomic_write_bytes(&path, snapshot.text.as_bytes(), false)?
                }
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }
}

pub(super) fn edition_manifest(edition: &Path) -> Result<EditionManifest> {
    ensure!(
        TranslationStore::load_source(edition)?.is_none(),
        "Conflicting source and edition roles"
    );
    TranslationStore::load_edition(edition)?.context("A complete edition manifest is required")
}

fn folder(edition: &Path) -> Result<PathBuf> {
    state_folder(edition, PARTS, false)?.context("Edition storage is missing")
}

fn ensure_no_pending(folder: &Path) -> Result<()> {
    let pending: Option<PendingEditorialWrite> = read_manifest(&folder.join(PENDING))?;
    ensure!(
        pending.is_none(),
        "An interrupted editorial save needs explicit recovery before further operations"
    );
    Ok(())
}

fn read_text(path: &Path) -> Result<String> {
    ensure_regular_file(path)?;
    fs::read_to_string(path)
        .with_context(|| format!("Cannot read editorial text: {}", path.display()))
}

fn ensure_manuscript(
    edition: &Path,
    manifest: &EditionManifest,
    expected: &SnapshotId,
) -> Result<()> {
    let actual = read_text(&edition.join(&manifest.manuscript))?;
    ensure!(
        SnapshotId::for_text(&actual) == *expected,
        "Manuscript changed externally or requires import; Refresh and reconcile before saving"
    );
    Ok(())
}

pub(super) fn validate_state(
    edition: &Path,
    manifest: &EditionManifest,
    state: &EditorialState,
) -> Result<()> {
    validate_version(state.format_version)?;
    ensure!(
        state.edition_id == manifest.edition_id && state.source_id == manifest.source_id,
        "Editorial state does not belong to this edition"
    );
    ensure!(
        !state.revision.is_nil(),
        "Editorial revision identity must not be nil"
    );
    let source = EditorialStore::read_snapshot(edition, &state.source)?;
    let sections = detect_sections(&source)?;
    ensure!(
        sections.len() == state.chapters.len(),
        "Stored chapter structure does not cover the captured source"
    );
    let mut ids = HashSet::new();
    let mut acceptances = HashSet::new();
    let mut manuscript = String::new();
    for (chapter, section) in state.chapters.iter().zip(&sections) {
        ensure!(
            !chapter.id.is_nil() && ids.insert(chapter.id),
            "Chapter identities must be non-nil and unique"
        );
        ensure!(
            chapter.kind == section.kind && chapter.heading == section.heading,
            "Stored chapter structure does not match its source"
        );
        let text = EditorialStore::read_snapshot(edition, &chapter.source)?;
        ensure!(
            text == source[section.range.clone()],
            "Stored chapter source does not match its captured manuscript"
        );
        manuscript.push_str(&EditorialStore::read_snapshot(edition, &chapter.working)?);
        for accepted in &chapter.acceptances {
            ensure!(
                !accepted.acceptance_id.is_nil() && acceptances.insert(accepted.acceptance_id),
                "Acceptance identities must be non-nil and unique"
            );
            let accepted_manuscript =
                EditorialStore::read_snapshot(edition, &accepted.source_manuscript)?;
            let accepted_source = EditorialStore::read_snapshot(edition, &accepted.source)?;
            let accepted_sections = detect_sections(&accepted_manuscript)?;
            ensure!(
                accepted_sections
                    .iter()
                    .any(|section| accepted_manuscript[section.range.clone()] == accepted_source),
                "Acceptance source must be a whole section of its captured manuscript"
            );
            let translation = EditorialStore::read_snapshot(edition, &accepted.translation)?;
            ensure!(
                !translation.trim().is_empty(),
                "An empty untranslated chapter cannot be accepted"
            );
            detect_sections(&translation)?;
        }
    }
    ensure!(
        EditorialStore::read_snapshot(edition, &state.manuscript)? == manuscript,
        "Working chapter text does not match the publication manuscript snapshot"
    );
    Ok(())
}
