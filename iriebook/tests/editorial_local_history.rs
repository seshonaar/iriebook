//! Lazy migration and lean persistence: only translation state stays portable; review and
//! operation history moves under the ignored local cache and never blocks reopening.

use iriebook::{
    managers::{editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager},
    resource_access::{editorial_store::EditorialStore, translation_store::TranslationStore},
    utilities::{
        editorial::SnapshotId, translation::EditionManifest, translation_chapters::ChapterId,
    },
};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    source: PathBuf,
    edition: PathBuf,
    editorial: Arc<EditorialManager>,
    chapter: ChapterId,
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
        let chapter = editorial.open(&edition).unwrap().state.chapters[0].id;
        Self {
            _root: root,
            source,
            edition,
            editorial,
            chapter,
        }
    }

    fn translation(&self) -> PathBuf {
        self.edition.join(".iriebook/translation")
    }

    fn local(&self) -> PathBuf {
        self.edition.join(".iriebook/local/translation")
    }

    fn tracked_snapshot(&self, id: &SnapshotId) -> PathBuf {
        self.translation()
            .join("snapshots")
            .join(format!("{}.md", id.as_str()))
    }

    fn local_snapshot(&self, id: &SnapshotId) -> PathBuf {
        self.local()
            .join("snapshots")
            .join(format!("{}.md", id.as_str()))
    }

    fn tracked_snapshot_ids(&self) -> HashSet<String> {
        fs::read_dir(self.translation().join("snapshots"))
            .map(|entries| {
                entries
                    .filter_map(|entry| {
                        let name = entry.ok()?.file_name().into_string().ok()?;
                        name.strip_suffix(".md").map(str::to_owned)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[test]
fn lazy_migration_moves_legacy_history_into_local_cache_without_rewriting_translation() {
    let f = Fixture::new();
    let saved = f
        .editorial
        .save_chapter(
            &f.edition,
            &f.editorial.open(&f.edition).unwrap().state,
            f.chapter,
            "Saved translation\n",
        )
        .unwrap();
    let working = saved.state.chapters[0].working.clone();
    let manuscript_before = fs::read_to_string(f.edition.join("manuscript.md")).unwrap();
    let state_before = fs::read(f.translation().join("chapters.json")).unwrap();

    let legacy_text = "Legacy historical wording\n";
    let legacy_id = SnapshotId::for_text(legacy_text);
    fs::write(f.tracked_snapshot(&legacy_id), legacy_text).unwrap();
    let legacy_dirs = [
        "operations",
        "assessments",
        "knowledge-revisions",
        "refresh-reviews",
    ];
    for name in legacy_dirs {
        let folder = f.translation().join(name);
        fs::create_dir_all(folder.join("nested")).unwrap();
        fs::write(
            folder.join("nested/record.json"),
            format!("{{\"from\":\"{name}\"}}"),
        )
        .unwrap();
    }
    let before_name = format!("knowledge-before-{}.json", f.chapter);
    fs::write(f.translation().join(&before_name), "{\"before\":true}").unwrap();

    let opened = f.editorial.open(&f.edition).unwrap();

    assert_eq!(opened.state.chapters[0].working, working);
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        manuscript_before
    );
    assert_eq!(
        fs::read(f.translation().join("chapters.json")).unwrap(),
        state_before
    );
    assert!(!f.tracked_snapshot(&legacy_id).exists());
    assert_eq!(
        fs::read_to_string(f.local_snapshot(&legacy_id)).unwrap(),
        legacy_text
    );
    assert_eq!(
        EditorialStore::read_snapshot(&f.edition, &legacy_id).unwrap(),
        legacy_text
    );
    assert!(f.tracked_snapshot(&working).exists());
    assert!(!f.local_snapshot(&working).exists());
    for name in legacy_dirs {
        assert!(
            !f.translation().join(name).exists(),
            "{name} must leave translation/"
        );
        assert!(
            f.local().join(name).join("nested/record.json").exists(),
            "{name} must remain locally readable"
        );
    }
    assert!(!f.translation().join(&before_name).exists());
    assert!(f.local().join(&before_name).exists());

    let ignore = fs::read_to_string(f.edition.join(".iriebook/.gitignore")).unwrap();
    assert!(ignore.lines().any(|line| line == "local/"), "{ignore}");
    assert!(
        ignore.lines().any(|line| line == "translation/operations/"),
        "{ignore}"
    );

    // A second open is a no-op and still reads the current translation.
    let reopened = f.editorial.open(&f.edition).unwrap();
    assert_eq!(reopened.state, opened.state);
}

#[test]
fn committed_saves_publish_only_current_state_snapshots_and_keep_old_text_local() {
    let f = Fixture::new();
    let initial = f.editorial.open(&f.edition).unwrap().state;
    let first = f
        .editorial
        .save_chapter(&f.edition, &initial, f.chapter, "First wording\n")
        .unwrap();
    let first_id = first.state.chapters[0].working.clone();
    let second = f
        .editorial
        .save_chapter(&f.edition, &first.state, f.chapter, "Second wording\n")
        .unwrap();
    let second_id = second.state.chapters[0].working.clone();

    let referenced: HashSet<String> = second
        .state
        .snapshot_references()
        .into_iter()
        .map(|id| id.as_str().to_owned())
        .collect();
    assert_eq!(f.tracked_snapshot_ids(), referenced);
    assert!(f.tracked_snapshot(&second_id).exists());
    assert!(!f.tracked_snapshot(&first_id).exists());
    assert_eq!(
        fs::read_to_string(f.local_snapshot(&first_id)).unwrap(),
        "First wording\n"
    );
    assert_eq!(
        EditorialStore::read_snapshot(&f.edition, &first_id).unwrap(),
        "First wording\n"
    );
}

#[test]
fn draft_snapshots_stay_local_and_lazy_migration_preserves_dirty_work() {
    let f = Fixture::new();
    let drafts = EditorialDraftManager::new(f.editorial.clone());
    let checkpoint = drafts.start(&f.edition).unwrap();
    let dirty = drafts
        .edit(
            &f.edition,
            &checkpoint,
            f.chapter,
            "Pending chapter twelve\n",
        )
        .unwrap();
    let pending_id = dirty.chapters[0].text.clone();
    assert!(!f.tracked_snapshot(&pending_id).exists());
    assert!(f.local_snapshot(&pending_id).exists());

    // Simulate a legacy build that wrote draft snapshots into the portable folder.
    let legacy_path = f.tracked_snapshot(&pending_id);
    fs::rename(f.local_snapshot(&pending_id), &legacy_path).unwrap();

    let opened = f.editorial.open(&f.edition).unwrap();
    assert_eq!(opened.chapters[0].working, "");
    assert!(!legacy_path.exists());
    assert!(f.local_snapshot(&pending_id).exists());

    let resumed = drafts.resume_checkpoint(&f.edition, dirty.id).unwrap();
    assert!(resumed.is_dirty());
    assert_eq!(resumed.chapters[0].text, pending_id);
    let saved = drafts.flush(&f.edition, &resumed).unwrap();
    assert_eq!(saved.baseline.chapters[0].working, pending_id);
    assert!(f.tracked_snapshot(&pending_id).exists());
    assert!(!f.local_snapshot(&pending_id).exists());
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "Pending chapter twelve\n"
    );
}

#[cfg(unix)]
#[test]
fn legacy_history_symlink_is_not_moved_and_does_not_block_opening() {
    let f = Fixture::new();
    let outside = TempDir::new().unwrap();
    let target = outside.path().join("outside.json");
    fs::write(&target, "outside").unwrap();
    let legacy = f
        .translation()
        .join(format!("knowledge-before-{}.json", f.chapter));
    std::os::unix::fs::symlink(&target, &legacy).unwrap();

    let opened = f.editorial.open(&f.edition).unwrap();
    assert_eq!(opened.chapters.len(), 1);
    assert!(
        fs::symlink_metadata(&legacy)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&target).unwrap(), "outside");
}

#[test]
fn translation_state_opens_after_local_history_is_lost() {
    let f = Fixture::new();
    let saved = f
        .editorial
        .save_chapter(
            &f.edition,
            &f.editorial.open(&f.edition).unwrap().state,
            f.chapter,
            "Only the translation survives\n",
        )
        .unwrap();
    let _ = saved;
    fs::remove_dir_all(f.edition.join(".iriebook/local")).unwrap();

    let original = fs::read(Path::new(&f.source)).unwrap();
    assert!(!original.is_empty());
    let opened = f.editorial.open(&f.edition).unwrap();
    assert_eq!(
        opened.chapters[0].working,
        "Only the translation survives\n"
    );
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "Only the translation survives\n"
    );
}
