use iriebook::{
    managers::{
        editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks,
    },
    resource_access::translation_store::TranslationStore,
    utilities::{editorial::SnapshotId, translation::EditionManifest},
};
use iriebook_ui_common::{editorial_commands as api, editorial_sessions::EditorialSessions};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

struct Fixture {
    root: tempfile::TempDir,
    source: PathBuf,
    book: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("novel/source.md");
        let book = root.path().join("novel/translations/en/manuscript.md");
        fs::create_dir_all(book.parent().unwrap()).unwrap();
        fs::write(&source, "## One\r\nSource text.\r\n").unwrap();
        fs::write(&book, "").unwrap();
        let identity = TranslationStore::initialize_source(&source).unwrap();
        TranslationStore::create_edition(
            book.parent().unwrap(),
            &EditionManifest::new(identity.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        Self { root, source, book }
    }

    fn edition(&self) -> &Path {
        self.book.parent().unwrap()
    }

    fn sessions(&self) -> EditorialSessions {
        EditorialSessions::new(
            self.root.path().into(),
            Arc::new(ChapterGenerationLocks::new()),
        )
    }

    fn path(&self) -> &str {
        self.book.to_str().unwrap()
    }

    fn snapshot_paths(&self, id: &SnapshotId) -> [PathBuf; 2] {
        [
            self.edition().join(format!(
                ".iriebook/translation/snapshots/{}.md",
                id.as_str()
            )),
            self.edition().join(format!(
                ".iriebook/local/translation/snapshots/{}.md",
                id.as_str()
            )),
        ]
    }

    fn delete_only_referenced_by(
        &self,
        stale: &HashSet<SnapshotId>,
        current: &HashSet<SnapshotId>,
    ) {
        for id in stale.difference(current) {
            for path in self.snapshot_paths(id) {
                let _ = fs::remove_file(path);
            }
        }
    }

    fn quarantined_drafts(&self) -> Vec<PathBuf> {
        let folder = self
            .edition()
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
fn stale_clean_local_checkpoint_does_not_block_opening_new_state() {
    let f = Fixture::new();
    let first_sessions = f.sessions();
    api::open(&first_sessions, f.path()).unwrap();
    let manager = EditorialManager::default();
    let before = manager.open(f.edition()).unwrap().state;
    let chapter = before.chapters[0].id;
    let saved = manager
        .save_chapter(f.edition(), &before, chapter, "Saved on another PC\n")
        .unwrap()
        .state;
    let stale_refs: HashSet<SnapshotId> =
        before.snapshot_references().into_iter().cloned().collect();
    let current_refs: HashSet<SnapshotId> =
        saved.snapshot_references().into_iter().cloned().collect();
    f.delete_only_referenced_by(&stale_refs, &current_refs);

    let restarted = f.sessions();
    let api::EditorOpening::Opened { workspace } = api::inspect_open(&restarted, f.path()).unwrap()
    else {
        panic!("stale local draft history must not block opening the saved edition")
    };

    assert!(
        workspace
            .chapters
            .iter()
            .any(|chapter| chapter.text == "Saved on another PC\n")
    );
    assert_eq!(f.quarantined_drafts().len(), 1);
}

#[test]
fn dirty_local_checkpoint_with_unavailable_snapshot_does_not_block_opening() {
    let f = Fixture::new();
    let manager = EditorialManager::default();
    manager.initialize(&f.source, f.edition()).unwrap();
    let drafts = EditorialDraftManager::new(Arc::new(EditorialManager::default()));
    let started = drafts.start(f.edition()).unwrap();
    let dirty = drafts
        .edit(
            f.edition(),
            &started,
            started.chapters[0].id,
            "Unsaved local wording\n",
        )
        .unwrap();
    for path in f.snapshot_paths(&dirty.chapters[0].text) {
        let _ = fs::remove_file(path);
    }

    let restarted = f.sessions();
    let api::EditorOpening::Opened { .. } = api::inspect_open(&restarted, f.path()).unwrap() else {
        panic!("unrecoverable local draft history must be parked instead of blocking open")
    };
    assert_eq!(f.quarantined_drafts().len(), 1);
    assert_eq!(
        fs::read_to_string(&f.book).unwrap(),
        "",
        "parking an unrecoverable local draft must not change saved wording"
    );
}
