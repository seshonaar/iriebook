//! Snapshot-backed editorial persistence and explicit two-file recovery.
//!
//! Publish immutable outputs, then transaction intent, then canonical manuscript,
//! then the authoritative chapter manifest. An interrupted intent blocks ordinary
//! writes until explicitly finished. Noncooperating external edits are never
//! replaced unless they still exactly match the transaction's recorded baseline.

use super::translation_store::{
    TranslationStore, TranslationWriteLock, VersionedFile, atomic_write, atomic_write_bytes,
    ensure_regular_file, local_folder, lock, read_manifest, state_folder,
};
use crate::utilities::{
    editorial::{EditorialState, PendingEditorialWrite, Snapshot, SnapshotContents, SnapshotId},
    translation::{EditionManifest, TRANSLATION_FORMAT_VERSION, validate_version},
    translation_chapters::ChapterId,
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

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct KnowledgeBefore {
    format_version: u32,
    source: SnapshotId,
    translation: SnapshotId,
}

impl VersionedFile for KnowledgeBefore {
    const FORMAT_VERSION: u32 = TRANSLATION_FORMAT_VERSION;
}

fn before_path(edition: &Path, chapter: ChapterId, create: bool) -> Result<PathBuf> {
    let name = format!("knowledge-before-{chapter}.json");
    if let Some(folder) = local_folder(edition, &[], create)? {
        let current = folder.join(&name);
        if current.try_exists()? || create {
            return Ok(current);
        }
    }
    Ok(folder(edition)?.join(name))
}

pub struct EditorialStore;

/// Owns one book's writer lock. All reads, staging, intent publication and
/// recovery remain under this guard while the manager invokes pure algorithms.
/// This adapter knows file legality, never editorial transition policy.
pub struct EditorialLease<'a> {
    pub(super) edition: &'a Path,
    _lock: TranslationWriteLock,
}

impl EditorialStore {
    pub fn knowledge_before(
        edition: &Path,
        chapter: ChapterId,
        source: &SnapshotId,
    ) -> Result<Option<String>> {
        let before: Option<KnowledgeBefore> =
            read_manifest(&before_path(edition, chapter, false)?)?;
        before
            .filter(|before| &before.source == source)
            .map(|before| Self::read_snapshot(edition, &before.translation))
            .transpose()
    }

    /// Whether a pending editorial intent exists, read without taking writer ownership.
    /// A present intent still requires full validation under the lease.
    pub(crate) fn pending_present(edition: &Path) -> Result<bool> {
        let folder = folder(edition)?;
        let pending: Option<PendingEditorialWrite> = read_manifest(&folder.join(PENDING))?;
        Ok(pending.is_some())
    }

    pub fn lease(edition: &Path) -> Result<EditorialLease<'_>> {
        let folder = folder(edition)?;
        let guard = lock(folder.parent().unwrap())?;
        edition_manifest(edition)?;
        Ok(EditorialLease {
            edition,
            _lock: guard,
        })
    }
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
        Self::lease(edition)?.load()
    }

    /// Read the canonical state without taking writer ownership. Files are published by
    /// atomic rename; a pending editorial transaction is still refused. This is for view
    /// projections, which must not make a run wait behind their snapshot reads.
    pub fn read_state(edition: &Path) -> Result<EditorialState> {
        read_current(edition)?.context("Editorial workspace has not been initialized")
    }

    /// Snapshot contents referenced by a state, read without writer ownership.
    pub fn read_state_snapshots(
        edition: &Path,
        state: &EditorialState,
    ) -> Result<SnapshotContents> {
        read_state_snapshots(edition, state)
    }

    /// Explicit inspection tolerates a changed canonical manuscript, but never
    /// invalid manifests, missing snapshots, or an unfinished write transaction.
    pub fn inspect(edition: &Path) -> Result<(EditorialState, String)> {
        Self::lease(edition)?.inspect()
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
        Self::read_snapshot_optional(edition, id)?
            .context("Editorial snapshot is missing; preserve files and restore it from history")
    }

    /// Read a snapshot while distinguishing absence from unreadability. A caller that may
    /// refuse on a missing snapshot (the assessment gate) must not turn a permission or
    /// corruption error into "it is gone".
    pub fn read_snapshot_optional(edition: &Path, id: &SnapshotId) -> Result<Option<String>> {
        let tracked = state_folder(edition, &[".iriebook", "translation", "snapshots"], false)?;
        let local = local_folder(edition, &["snapshots"], false)?;
        for snapshots in [tracked, local].into_iter().flatten() {
            let path = snapshots.join(format!("{}.md", id.as_str()));
            if !path.try_exists()? {
                continue;
            }
            let text = read_text(&path)?;
            ensure!(
                SnapshotId::for_text(&text) == *id,
                "Editorial snapshot content hash does not match; preserve files and resolve externally"
            );
            return Ok(Some(text));
        }
        Ok(None)
    }

    pub(super) fn prepare_locked(
        edition: &Path,
        folder: &Path,
        expected: Option<&EditorialState>,
        next: &EditorialState,
        observed_manuscript: Option<&SnapshotId>,
    ) -> Result<()> {
        let manifest = check_baseline(edition, expected, observed_manuscript)?;
        validate_state(edition, &manifest, next)?;
        let intent = PendingEditorialWrite {
            format_version: TRANSLATION_FORMAT_VERSION,
            previous: expected.cloned(),
            next: next.clone(),
            observed_manuscript: observed_manuscript.cloned(),
        };
        atomic_write(&folder.join(PENDING), &intent, false)
    }

    pub(super) fn finish_locked(edition: &Path, folder: &Path) -> Result<EditorialState> {
        let manifest = edition_manifest(edition)?;
        let intent: PendingEditorialWrite = read_manifest(&folder.join(PENDING))?
            .context("No interrupted editorial save is available")?;
        validate_version(intent.format_version)?;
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
        Self::reconcile_tracked_snapshots(edition, &intent.next)?;
        fs::remove_file(folder.join(PENDING))?;
        #[cfg(unix)]
        fs::File::open(folder)?.sync_all()?;
        Ok(intent.next)
    }

    /// Persist immutable text locally while a state transition or session evidence is being
    /// prepared. Only snapshots named by the committed editorial state are published into the
    /// portable edition store; all other history stays in the local cache.
    pub(super) fn write_snapshots_locked(edition: &Path, snapshots: &[Snapshot]) -> Result<()> {
        for snapshot in snapshots {
            ensure!(
                snapshot.id == SnapshotId::for_text(&snapshot.text),
                "Snapshot payload does not match its reference"
            );
            if let Some(existing) = Self::read_snapshot_optional(edition, &snapshot.id)? {
                ensure!(
                    existing == snapshot.text,
                    "Immutable snapshot cannot be replaced"
                );
                continue;
            }
            let folder = local_folder(edition, &["snapshots"], true)?.unwrap();
            let path = folder.join(format!("{}.md", snapshot.id.as_str()));
            atomic_write_bytes(&path, snapshot.text.as_bytes(), false)?;
        }
        Ok(())
    }

    fn reconcile_tracked_snapshots(edition: &Path, state: &EditorialState) -> Result<()> {
        let referenced: HashSet<SnapshotId> =
            state.snapshot_references().into_iter().cloned().collect();
        let tracked =
            state_folder(edition, &[".iriebook", "translation", "snapshots"], true)?.unwrap();
        let local = local_folder(edition, &["snapshots"], true)?.unwrap();
        for id in &referenced {
            let path = tracked.join(format!("{}.md", id.as_str()));
            let local_path = local.join(format!("{}.md", id.as_str()));
            if !path.try_exists()? {
                let text = Self::read_snapshot(edition, id)?;
                atomic_write_bytes(&path, text.as_bytes(), false)?;
            } else {
                let text = read_text(&path)?;
                ensure!(
                    SnapshotId::for_text(&text) == *id,
                    "Editorial snapshot content hash does not match; preserve files and resolve externally"
                );
            }
            if local_path.try_exists()? {
                let local_text = read_text(&local_path)?;
                ensure!(
                    SnapshotId::for_text(&local_text) == *id,
                    "Editorial snapshot content hash does not match; preserve files and resolve externally"
                );
                fs::remove_file(&local_path)?;
            }
        }
        let mut removed = false;
        for entry in fs::read_dir(&tracked)? {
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
            if referenced.contains(&id) {
                continue;
            }
            let text = read_text(&path)?;
            ensure!(
                SnapshotId::for_text(&text) == id,
                "Editorial snapshot content hash does not match; preserve files and resolve externally"
            );
            let destination = local.join(format!("{}.md", id.as_str()));
            if !destination.try_exists()? {
                atomic_write_bytes(&destination, text.as_bytes(), false)?;
            }
            fs::remove_file(&path)?;
            removed = true;
        }
        if removed {
            #[cfg(unix)]
            fs::File::open(&tracked)?.sync_all()?;
        }
        Ok(())
    }
}

fn read_current(edition: &Path) -> Result<Option<EditorialState>> {
    let manifest = edition_manifest(edition)?;
    let folder = folder(edition)?;
    ensure_no_pending(&folder)?;
    let state: Option<EditorialState> = read_manifest(&folder.join(STATE))?;
    if let Some(state) = &state {
        validate_state(edition, &manifest, state)?;
        ensure_manuscript(edition, &manifest, &state.manuscript)?;
    }
    Ok(state)
}

impl EditorialLease<'_> {
    /// Edition path owning this writer lease, for edition-local config reads.
    pub fn edition(&self) -> &Path {
        self.edition
    }

    pub fn set_knowledge_before(
        &self,
        chapter: ChapterId,
        source: SnapshotId,
        text: String,
    ) -> Result<()> {
        let snapshot = Snapshot::new(text);
        self.stage(std::slice::from_ref(&snapshot))?;
        let path = before_path(self.edition, chapter, true)?;
        let existing: Option<KnowledgeBefore> = read_manifest(&path)?;
        atomic_write(
            &path,
            &KnowledgeBefore {
                format_version: KnowledgeBefore::FORMAT_VERSION,
                source,
                translation: snapshot.id,
            },
            existing.is_some(),
        )
    }

    pub fn load(&self) -> Result<Option<EditorialState>> {
        if let Err(error) = super::editorial_migration::migrate_local_history(self.edition) {
            tracing::warn!(
                edition = %self.edition.display(),
                error = %format!("{error:#}"),
                "Local history migration was skipped"
            );
        }
        read_current(self.edition)
    }

    pub fn inspect(&self) -> Result<(EditorialState, String)> {
        EditorialStore::inspect_locked(self.edition)
    }

    pub fn snapshots(&self, state: &EditorialState) -> Result<SnapshotContents> {
        read_state_snapshots(self.edition, state)
    }

    pub fn stage(&self, snapshots: &[Snapshot]) -> Result<()> {
        EditorialStore::write_snapshots_locked(self.edition, snapshots)
    }

    pub fn check_baseline(
        &self,
        expected: Option<&EditorialState>,
        observed: Option<&SnapshotId>,
    ) -> Result<()> {
        check_baseline(self.edition, expected, observed).map(|_| ())
    }

    /// Persist an intent only. The manager has checked policy while holding this
    /// lease; compare disk baselines again here before publishing file changes.
    pub fn prepare(
        &self,
        expected: Option<&EditorialState>,
        next: &EditorialState,
        observed: Option<&SnapshotId>,
    ) -> Result<()> {
        EditorialStore::prepare_locked(
            self.edition,
            &folder(self.edition)?,
            expected,
            next,
            observed,
        )
    }

    pub fn pending(&self) -> Result<PendingEditorialWrite> {
        self.pending_write()?
            .context("No interrupted editorial save is available")
    }

    /// Optional resource evidence; absence is not inferred from an error string.
    pub fn pending_write(&self) -> Result<Option<PendingEditorialWrite>> {
        let Some(intent): Option<PendingEditorialWrite> =
            read_manifest(&folder(self.edition)?.join(PENDING))?
        else {
            return Ok(None);
        };
        validate_version(intent.format_version)?;
        let manifest = edition_manifest(self.edition)?;
        validate_state(self.edition, &manifest, &intent.next)?;
        if let Some(observed) = &intent.observed_manuscript {
            EditorialStore::read_snapshot(self.edition, observed)?;
        }
        Ok(Some(intent))
    }

    /// Read the on-disk manifest during recovery, when a pending intent is legal.
    pub fn stored_state(&self) -> Result<Option<EditorialState>> {
        let state: Option<EditorialState> = read_manifest(&folder(self.edition)?.join(STATE))?;
        if let Some(state) = &state {
            validate_state(self.edition, &edition_manifest(self.edition)?, state)?;
        }
        Ok(state)
    }

    pub fn finish(&self) -> Result<EditorialState> {
        EditorialStore::finish_locked(self.edition, &folder(self.edition)?)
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

fn check_baseline(
    edition: &Path,
    expected: Option<&EditorialState>,
    observed: Option<&SnapshotId>,
) -> Result<EditionManifest> {
    let manifest = edition_manifest(edition)?;
    let folder = folder(edition)?;
    ensure_no_pending(&folder)?;
    let current: Option<EditorialState> = read_manifest(&folder.join(STATE))?;
    ensure!(
        current.as_ref() == expected,
        "Editorial state changed since it was loaded; Refresh and reconcile before saving"
    );
    if let Some(current) = &current {
        validate_state(edition, &manifest, current)?;
    }
    let previous = observed
        .cloned()
        .or_else(|| expected.map(|state| state.manuscript.clone()))
        .unwrap_or_else(|| SnapshotId::for_text(""));
    if let Some(observed) = observed {
        EditorialStore::read_snapshot(edition, observed)?;
    }
    ensure_manuscript(edition, &manifest, &previous)?;
    Ok(manifest)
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
    let mut ids = HashSet::new();
    let mut acceptances = HashSet::new();
    for chapter in &state.chapters {
        ensure!(
            !chapter.id.is_nil() && ids.insert(chapter.id),
            "Chapter identities must be non-nil and unique"
        );
        for accepted in &chapter.acceptances {
            ensure!(
                !accepted.acceptance_id.is_nil() && acceptances.insert(accepted.acceptance_id),
                "Acceptance identities must be non-nil and unique"
            );
        }
    }
    read_state_snapshots(edition, state)?;
    Ok(())
}

fn read_state_snapshots(edition: &Path, state: &EditorialState) -> Result<SnapshotContents> {
    let mut contents = SnapshotContents::new();
    let mut read = |id: &SnapshotId| -> Result<()> {
        if !contents.contains_key(id) {
            contents.insert(id.clone(), EditorialStore::read_snapshot(edition, id)?);
        }
        Ok(())
    };
    for reference in state.snapshot_references() {
        read(reference)?;
    }
    Ok(contents)
}
