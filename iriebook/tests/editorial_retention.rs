//! Editorial history retention: dirty work survives, dead clean heads and orphaned snapshots
//! are removed, evidence-referenced heads stay, and a pending write is never cleaned around.

use iriebook::{
    managers::{
        editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager,
        editorial_retention::EditorialRetentionManager,
    },
    resource_access::translation_store::TranslationStore,
    utilities::{
        editorial::SnapshotId, translation::EditionManifest, translation_chapters::ChapterId,
    },
};
use std::{fs, path::PathBuf, sync::Arc};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    source_file: PathBuf,
    edition: PathBuf,
    drafts: EditorialDraftManager,
    chapter: ChapterId,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let source_folder = root.path().join("original");
        fs::create_dir(&source_folder).unwrap();
        let source_file = source_folder.join("source.md");
        fs::write(&source_file, "## One\n\nSource text.\n").unwrap();
        let project = TranslationStore::initialize_source(&source_file).unwrap();
        let edition = root.path().join("english");
        fs::create_dir(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        let editorial = Arc::new(EditorialManager::default());
        editorial.initialize(&source_file, &edition).unwrap();
        let chapter = editorial.open(&edition).unwrap().state.chapters[0].id;
        let drafts = EditorialDraftManager::new(editorial.clone());
        Self {
            _root: root,
            source_file,
            edition,
            drafts,
            chapter,
        }
    }

    fn translation(&self) -> PathBuf {
        self.edition.join(".iriebook/translation")
    }

    fn drafts_folder(&self) -> PathBuf {
        self.translation().join("drafts")
    }

    fn draft_path(&self, id: uuid::Uuid) -> PathBuf {
        self.drafts_folder().join(format!("{id}.json"))
    }

    fn snapshot_path(&self, id: &SnapshotId) -> PathBuf {
        self.edition
            .join(".iriebook/local/translation/snapshots")
            .join(format!("{}.md", id.as_str()))
    }

    fn draft_files(&self) -> usize {
        fs::read_dir(self.drafts_folder())
            .map(|entries| entries.count())
            .unwrap_or(0)
    }

    fn set_modified(&self, id: uuid::Uuid, seconds: u64) {
        let file = fs::File::options()
            .write(true)
            .open(self.draft_path(id))
            .unwrap();
        file.set_times(
            fs::FileTimes::new()
                .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds)),
        )
        .unwrap();
    }
}

#[test]
fn dirty_wording_and_its_snapshot_survive_a_pass() {
    let f = Fixture::new();
    let checkpoint = f.drafts.start(&f.edition).unwrap();
    let edited = f
        .drafts
        .edit(&f.edition, &checkpoint, f.chapter, "Pending wording.\n")
        .unwrap();
    let pending = edited.chapters[0].text.clone();

    let report = EditorialRetentionManager.cleanup(&f.edition).unwrap();

    assert_eq!(report.deleted_checkpoints, 0, "{report:?}");
    assert!(f.draft_path(edited.id).exists());
    assert!(f.snapshot_path(&pending).exists());
    assert!(
        f.drafts
            .resume_checkpoint(&f.edition, edited.id)
            .unwrap()
            .is_dirty()
    );
}

#[test]
fn a_clean_branch_that_replaced_its_own_snapshot_stays_and_the_orphan_goes() {
    let f = Fixture::new();
    let checkpoint = f.drafts.start(&f.edition).unwrap();
    let first = f
        .drafts
        .edit(&f.edition, &checkpoint, f.chapter, "First wording.\n")
        .unwrap();
    let saved = f.drafts.flush(&f.edition, &first).unwrap();
    let second = f
        .drafts
        .edit(&f.edition, &saved, f.chapter, "Second wording.\n")
        .unwrap();
    let orphan = second.chapters[0].text.clone();
    let restored = f
        .drafts
        .edit(&f.edition, &second, f.chapter, "First wording.\n")
        .unwrap();
    assert!(!restored.is_dirty());
    assert!(f.snapshot_path(&orphan).exists());

    let report = EditorialRetentionManager.cleanup(&f.edition).unwrap();

    assert_eq!(report.deleted_checkpoints, 0, "{report:?}");
    assert!(f.draft_path(restored.id).exists());
    assert!(!f.snapshot_path(&orphan).exists());
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "First wording.\n"
    );
}

#[test]
fn only_the_newest_clean_heads_survive_ordinary_open_growth() {
    let f = Fixture::new();
    let first = f.drafts.start(&f.edition).unwrap();
    f.set_modified(first.id, 1);
    let second = f.drafts.start(&f.edition).unwrap();
    f.set_modified(second.id, 2);
    let third = f.drafts.start(&f.edition).unwrap();
    f.set_modified(third.id, 3);
    let fourth = f.drafts.start(&f.edition).unwrap();
    f.set_modified(fourth.id, 4);
    assert_eq!(f.draft_files(), 4);

    let report = EditorialRetentionManager.cleanup(&f.edition).unwrap();

    assert_eq!(report.deleted_checkpoints, 2, "{report:?}");
    assert_eq!(f.draft_files(), 2);
    assert!(!f.draft_path(first.id).exists());
    assert!(!f.draft_path(second.id).exists());
    assert!(f.draft_path(third.id).exists());
    assert!(f.draft_path(fourth.id).exists());
}

#[test]
fn refresh_evidence_keeps_its_checkpoint_even_when_clean_and_old() {
    let f = Fixture::new();
    let reviewed = f.drafts.start(&f.edition).unwrap();
    f.set_modified(reviewed.id, 1);
    fs::write(&f.source_file, "## One\n\nSource changed.\n").unwrap();
    let refresh = f
        .drafts
        .refresh(&f.source_file, &f.edition, &reviewed)
        .unwrap();
    assert!(
        refresh.review.is_some(),
        "the external change must be observed"
    );
    for seconds in [2, 3, 4] {
        let later = f.drafts.start(&f.edition).unwrap();
        f.set_modified(later.id, seconds);
    }

    let report = EditorialRetentionManager.cleanup(&f.edition).unwrap();

    assert!(f.draft_path(reviewed.id).exists(), "{report:?}");
    assert!(report.deleted_checkpoints > 0, "{report:?}");
}

#[test]
fn an_active_head_is_protected_even_when_older_than_retained_clean_heads() {
    let f = Fixture::new();
    let active = f.drafts.start(&f.edition).unwrap();
    f.set_modified(active.id, 1);
    let second = f.drafts.start(&f.edition).unwrap();
    f.set_modified(second.id, 2);
    let third = f.drafts.start(&f.edition).unwrap();
    f.set_modified(third.id, 3);
    let fourth = f.drafts.start(&f.edition).unwrap();
    f.set_modified(fourth.id, 4);

    let report = EditorialRetentionManager
        .cleanup_protected(&f.edition, &[active.id])
        .unwrap();

    assert_eq!(report.deleted_checkpoints, 1, "{report:?}");
    assert!(f.draft_path(active.id).exists());
    assert!(!f.draft_path(second.id).exists());
    assert!(f.draft_path(third.id).exists());
    assert!(f.draft_path(fourth.id).exists());
}

#[test]
fn a_pending_editorial_write_is_skipped_entirely() {
    let f = Fixture::new();
    let first = f.drafts.start(&f.edition).unwrap();
    fs::write(f.translation().join("pending-editorial.json"), "{}").unwrap();

    let report = EditorialRetentionManager.cleanup(&f.edition).unwrap();

    assert!(report.skipped.is_some(), "{report:?}");
    assert!(f.draft_path(first.id).exists());
}
