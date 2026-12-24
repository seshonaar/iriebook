//! Independent acceptance for automatic editorial-history retention.
//!
//! Uses the real edition layout, draft manager, retention manager and editorial state reader.
//! It does not call the production policy directly; the manager must make the decision through
//! the same filesystem seam a clean open uses.

use iriebook::{
    managers::{
        editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager,
        editorial_retention::EditorialRetentionManager,
    },
    resource_access::{editorial_store::EditorialStore, translation_store::TranslationStore},
    utilities::{
        editorial::SnapshotId, translation::EditionManifest, translation_chapters::ChapterId,
    },
};
use std::{fs, path::PathBuf, sync::Arc};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    edition: PathBuf,
    drafts: EditorialDraftManager,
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
        let drafts = EditorialDraftManager::new(editorial);
        Self {
            _root: root,
            edition,
            drafts,
            chapter,
        }
    }

    fn translation(&self) -> PathBuf {
        self.edition.join(".iriebook/translation")
    }

    fn draft_count(&self) -> usize {
        fs::read_dir(self.translation().join("drafts"))
            .map(|entries| entries.count())
            .unwrap_or(0)
    }

    fn set_modified(&self, id: uuid::Uuid, seconds: u64) {
        let path = self.translation().join("drafts").join(format!("{id}.json"));
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_times(
            fs::FileTimes::new()
                .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds)),
        )
        .unwrap();
    }
}

#[test]
fn clean_history_is_bounded_and_orphaned_snapshots_are_removed() {
    let f = Fixture::new();
    let mut ids = Vec::new();
    for seconds in 1..=5 {
        let checkpoint = f.drafts.start(&f.edition).unwrap();
        f.set_modified(checkpoint.id, seconds);
        ids.push(checkpoint.id);
    }
    let orphan = SnapshotId::for_text("orphaned wording");
    let orphan_path = f
        .edition
        .join(".iriebook/local/translation/snapshots")
        .join(format!("{}.md", orphan.as_str()));
    fs::write(&orphan_path, "orphaned wording").unwrap();

    let report = EditorialRetentionManager.cleanup(&f.edition).unwrap();

    assert_eq!(report.deleted_checkpoints, 3, "{report:?}");
    assert_eq!(report.deleted_snapshots, 1, "{report:?}");
    assert!(report.reclaimed_bytes > 0, "{report:?}");
    assert_eq!(f.draft_count(), 2, "clean history must stay bounded");
    assert!(
        !orphan_path.exists(),
        "the unreferenced snapshot must be removed"
    );
    assert!(f.drafts.resume_checkpoint(&f.edition, ids[3]).is_ok());
    assert!(f.drafts.resume_checkpoint(&f.edition, ids[4]).is_ok());
    assert!(
        EditorialStore::read_state(&f.edition).is_ok(),
        "current state must remain readable"
    );
}

#[test]
fn dirty_work_survives_and_pending_work_skips_the_pass() {
    let f = Fixture::new();
    let dirty = f.drafts.start(&f.edition).unwrap();
    let dirty = f
        .drafts
        .edit(&f.edition, &dirty, f.chapter, "Dirty wording.\n")
        .unwrap();
    for seconds in 2..=4 {
        let checkpoint = f.drafts.start(&f.edition).unwrap();
        f.set_modified(checkpoint.id, seconds);
    }

    let report = EditorialRetentionManager.cleanup(&f.edition).unwrap();
    assert_eq!(report.deleted_checkpoints, 1, "{report:?}");
    assert!(
        f.drafts
            .resume_checkpoint(&f.edition, dirty.id)
            .unwrap()
            .is_dirty(),
        "dirty work must remain resumable"
    );

    fs::write(f.translation().join("pending-editorial.json"), "{}").unwrap();
    let before = f.draft_count();
    let skipped = EditorialRetentionManager.cleanup(&f.edition).unwrap();
    assert!(skipped.skipped.is_some(), "{skipped:?}");
    assert_eq!(
        f.draft_count(),
        before,
        "pending work must not be cleaned around"
    );
}

#[test]
fn a_symlink_in_editorial_state_refuses_without_deleting_history() {
    let f = Fixture::new();
    for seconds in 1..=4 {
        let checkpoint = f.drafts.start(&f.edition).unwrap();
        f.set_modified(checkpoint.id, seconds);
    }
    let before = f.draft_count();
    #[cfg(unix)]
    std::os::unix::fs::symlink("/tmp", f.translation().join("foreign-link")).unwrap();

    let error = EditorialRetentionManager
        .cleanup(&f.edition)
        .expect_err("a symlink in editorial state must refuse the pass");
    assert!(format!("{error:#}").contains("symlink"), "{error:#}");
    assert_eq!(
        f.draft_count(),
        before,
        "a refused pass must not delete history"
    );
}
