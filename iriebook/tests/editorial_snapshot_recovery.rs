//! Missing historical snapshots are recovered from the local Git object history
//! before the portable state or local draft branches are rejected.

use iriebook::{
    managers::{editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager},
    resource_access::{editorial_store::EditorialStore, translation_store::TranslationStore},
    utilities::{editorial::SnapshotId, translation::EditionManifest},
};
use std::{fs, process::Command};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    repo: std::path::PathBuf,
    edition: std::path::PathBuf,
    editorial: EditorialManager,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let repo = root.path().join("My Book Repository");
        let source_folder = repo.join("original");
        let edition = repo.join("translations").join("en");
        fs::create_dir_all(&source_folder).unwrap();
        fs::create_dir_all(&edition).unwrap();
        let source = source_folder.join("source.md");
        fs::write(&source, "## One\n\nSource text.\n").unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        let editorial = EditorialManager::default();
        editorial.initialize(&source, &edition).unwrap();
        Self {
            _root: root,
            repo,
            edition,
            editorial,
        }
    }

    fn tracked_snapshot(&self, id: &SnapshotId) -> std::path::PathBuf {
        self.edition
            .join(".iriebook/translation/snapshots")
            .join(format!("{}.md", id.as_str()))
    }

    fn local_snapshot(&self, id: &SnapshotId) -> std::path::PathBuf {
        self.edition
            .join(".iriebook/local/translation/snapshots")
            .join(format!("{}.md", id.as_str()))
    }

    fn run_git(&self, args: &[&str]) {
        let result = Command::new("git")
            .current_dir(&self.repo)
            .args(args)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }

    fn commit_all(&self, message: &str) {
        self.run_git(&["add", "."]);
        self.run_git(&["commit", "--quiet", "-m", message]);
    }
}

#[test]
fn missing_snapshot_is_restored_from_local_git_history_and_cached() {
    let f = Fixture::new();
    let initial = f.editorial.open(&f.edition).unwrap().state;
    let chapter = initial.chapters[0].id;
    let first = f
        .editorial
        .save_chapter(&f.edition, &initial, chapter, "First saved wording.\n")
        .unwrap()
        .state;
    let first_working = first.chapters[0].working.clone();
    assert_eq!(
        fs::read_to_string(f.tracked_snapshot(&first_working)).unwrap(),
        "First saved wording.\n"
    );

    f.run_git(&["init", "--quiet"]);
    f.run_git(&["config", "user.name", "Snapshot Test"]);
    f.run_git(&["config", "user.email", "snapshot@example.com"]);
    f.run_git(&["config", "commit.gpgsign", "false"]);
    f.commit_all("first translation state");

    let second = f
        .editorial
        .save_chapter(&f.edition, &first, chapter, "Second saved wording.\n")
        .unwrap()
        .state;
    assert_ne!(second.chapters[0].working, first_working);
    fs::remove_dir_all(f.edition.join(".iriebook/local")).unwrap();
    assert!(!f.tracked_snapshot(&first_working).exists());
    assert!(!f.local_snapshot(&first_working).exists());

    let restored = EditorialStore::read_snapshot_optional(&f.edition, &first_working).unwrap();
    assert_eq!(restored.as_deref(), Some("First saved wording.\n"));
    assert_eq!(
        fs::read_to_string(f.local_snapshot(&first_working)).unwrap(),
        "First saved wording.\n"
    );
}

#[test]
fn stale_clean_draft_with_git_history_is_restored_instead_of_quarantined() {
    let f = Fixture::new();
    let initial = f.editorial.open(&f.edition).unwrap().state;
    let chapter = initial.chapters[0].id;
    let first = f
        .editorial
        .save_chapter(&f.edition, &initial, chapter, "First saved wording.\n")
        .unwrap()
        .state;

    f.run_git(&["init", "--quiet"]);
    f.run_git(&["config", "user.name", "Snapshot Test"]);
    f.run_git(&["config", "user.email", "snapshot@example.com"]);
    f.run_git(&["config", "commit.gpgsign", "false"]);
    f.commit_all("first translation state");
    let drafts = EditorialDraftManager::new(std::sync::Arc::new(EditorialManager::default()));
    let stale = drafts.start(&f.edition).unwrap();

    let _second = f
        .editorial
        .save_chapter(&f.edition, &first, chapter, "Second saved wording.\n")
        .unwrap();
    fs::remove_dir_all(f.edition.join(".iriebook/local")).unwrap();

    let checkpoints = drafts.list_checkpoints(&f.edition).unwrap();
    assert!(
        checkpoints
            .iter()
            .any(|checkpoint| checkpoint.id == stale.id),
        "the stale branch should become readable again from Git history"
    );
    assert!(
        !f.edition
            .join(".iriebook/local/translation/quarantine")
            .exists()
    );
}
