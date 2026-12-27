//! Unavailable local draft history never blocks opening the saved edition.
//! Unreadable local branches are preserved under local quarantine instead.

use iriebook::{
    managers::{editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager},
    resource_access::translation_store::TranslationStore,
    utilities::translation::EditionManifest,
};
use std::{fs, path::PathBuf, sync::Arc};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    source: PathBuf,
    edition: PathBuf,
    editorial: Arc<EditorialManager>,
    drafts: EditorialDraftManager,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let source_folder = root.path().join("original");
        fs::create_dir(&source_folder).unwrap();
        let source = source_folder.join("source.md");
        fs::write(&source, "## One\n\nSource text.\n").unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = root.path().join("english");
        fs::create_dir(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        let editorial = Arc::new(EditorialManager::default());
        editorial.initialize(&source, &edition).unwrap();
        let drafts = EditorialDraftManager::new(editorial.clone());
        Self {
            _root: root,
            source,
            edition,
            editorial,
            drafts,
        }
    }

    fn draft_path(&self, id: uuid::Uuid) -> PathBuf {
        self.edition
            .join(".iriebook/translation/drafts")
            .join(format!("{id}.json"))
    }

    fn local_snapshot(&self, snapshot: &str) -> PathBuf {
        self.edition
            .join(".iriebook/local/translation/snapshots")
            .join(format!("{snapshot}.md"))
    }

    fn quarantine_files(&self) -> Vec<PathBuf> {
        let folder = self
            .edition
            .join(".iriebook/local/translation/quarantine/drafts");
        let Ok(entries) = fs::read_dir(folder) else {
            return Vec::new();
        };
        entries
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file())
            .collect()
    }
}

#[test]
fn stale_clean_checkpoint_with_missing_snapshots_is_quarantined_and_skipped() {
    let f = Fixture::new();
    let stale = f.drafts.start(&f.edition).unwrap();
    let original_bytes = fs::read(f.draft_path(stale.id)).unwrap();
    let state = f.editorial.open(&f.edition).unwrap().state;
    let chapter = state.chapters[0].id;
    f.editorial
        .save_chapter(&f.edition, &state, chapter, "New saved wording.\n")
        .unwrap();
    // Simulate another PC pulling the state change: the old tracked snapshot deletion
    // arrives, but the ignored local history produced on the first PC does not.
    fs::remove_dir_all(f.edition.join(".iriebook/local")).unwrap();

    let checkpoints = f.drafts.list_checkpoints(&f.edition).unwrap();

    assert!(checkpoints.is_empty(), "{checkpoints:?}");
    assert!(!f.draft_path(stale.id).exists());
    let quarantined = f.quarantine_files();
    assert_eq!(quarantined.len(), 1);
    assert_eq!(fs::read(&quarantined[0]).unwrap(), original_bytes);
    assert!(f.editorial.open(&f.edition).is_ok());
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "New saved wording.\n"
    );
}

#[test]
fn dirty_checkpoint_with_missing_snapshot_is_preserved_without_blocking_open() {
    let f = Fixture::new();
    let started = f.drafts.start(&f.edition).unwrap();
    let dirty = f
        .drafts
        .edit(
            &f.edition,
            &started,
            started.chapters[0].id,
            "Unsaved wording.\n",
        )
        .unwrap();
    assert!(dirty.is_dirty());
    let original_bytes = fs::read(f.draft_path(dirty.id)).unwrap();
    fs::remove_file(f.local_snapshot(dirty.chapters[0].text.as_str())).unwrap();

    let checkpoints = f.drafts.list_checkpoints(&f.edition).unwrap();

    assert!(checkpoints.is_empty(), "{checkpoints:?}");
    assert!(!f.draft_path(dirty.id).exists());
    let quarantined = f.quarantine_files();
    assert_eq!(quarantined.len(), 1);
    assert_eq!(fs::read(&quarantined[0]).unwrap(), original_bytes);
    assert!(f.editorial.open(&f.edition).is_ok());
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        ""
    );
}

#[test]
fn malformed_local_checkpoint_is_quarantined_instead_of_breaking_listing() {
    let f = Fixture::new();
    let started = f.drafts.start(&f.edition).unwrap();
    let bytes = b"{\"format_version\":999}".to_vec();
    fs::write(f.draft_path(started.id), &bytes).unwrap();

    let checkpoints = f.drafts.list_checkpoints(&f.edition).unwrap();

    assert!(checkpoints.is_empty());
    assert!(!f.draft_path(started.id).exists());
    let quarantined = f.quarantine_files();
    assert_eq!(quarantined.len(), 1);
    assert_eq!(fs::read(&quarantined[0]).unwrap(), bytes);
    assert!(!f.source.as_os_str().is_empty());
}
