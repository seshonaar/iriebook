//! Independent acceptance for lean translation storage and lazy local-history migration.

use iriebook::{
    managers::{
        editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager,
        editorial_retention::EditorialRetentionManager,
        translation_knowledge::TranslationKnowledgeManager,
    },
    resource_access::{editorial_store::EditorialStore, translation_store::TranslationStore},
    utilities::{
        editorial::SnapshotId,
        translation::EditionManifest,
        translation_chapters::ChapterId,
        translation_knowledge::{Guidance, KnowledgeKind},
    },
};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
};
use tempfile::TempDir;

struct Fixture {
    root: TempDir,
    edition: PathBuf,
    editorial: Arc<EditorialManager>,
    chapter: ChapterId,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let source_folder = root.path().join("library/original");
        fs::create_dir_all(&source_folder).unwrap();
        let source = source_folder.join("source.md");
        fs::write(&source, "## One\n\nSource text.\n").unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = root.path().join("library/english");
        fs::create_dir_all(&edition).unwrap();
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
            root,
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

fn git(directory: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(directory)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn legacy_open_migrates_history_without_rewriting_state_and_preserves_dirty_draft_across_git() {
    let f = Fixture::new();
    let initial = f.editorial.open(&f.edition).unwrap().state;
    let saved = f
        .editorial
        .save_chapter(&f.edition, &initial, f.chapter, "Portable saved wording\n")
        .unwrap();
    let accepted = f
        .editorial
        .accept_chapter(&f.edition, &saved.state, f.chapter)
        .unwrap();
    let accepted_working = accepted.state.chapters[0].working.clone();

    // Active knowledge is portable edition data and must survive the migration untouched.
    let knowledge = TranslationKnowledgeManager
        .add(
            &f.edition,
            None,
            KnowledgeKind::AuthorialVoice(Guidance {
                text: "Dry, clipped narration.".into(),
            }),
            "Author's style",
        )
        .unwrap();
    let knowledge_bytes = fs::read(f.translation().join("knowledge.json")).unwrap();

    // A dirty draft owns a local snapshot; simulate a legacy build that left that snapshot
    // in the portable snapshots folder.
    let drafts = EditorialDraftManager::new(f.editorial.clone());
    let checkpoint = drafts.start(&f.edition).unwrap();
    let dirty = drafts
        .edit(
            &f.edition,
            &checkpoint,
            f.chapter,
            "Dirty local draft wording\n",
        )
        .unwrap();
    let dirty_snapshot = dirty.chapters[0].text.clone();
    assert!(f.local_snapshot(&dirty_snapshot).is_file());
    fs::create_dir_all(f.translation().join("snapshots")).unwrap();
    fs::rename(
        f.local_snapshot(&dirty_snapshot),
        f.tracked_snapshot(&dirty_snapshot),
    )
    .unwrap();

    let legacy_text = "Legacy historical wording\n";
    let legacy_snapshot = SnapshotId::for_text(legacy_text);
    fs::write(f.tracked_snapshot(&legacy_snapshot), legacy_text).unwrap();

    let legacy_dirs = [
        (
            "operations",
            "nested/operation.json",
            "{\"kind\":\"operation\"}",
        ),
        (
            "assessments",
            "nested/assessment.json",
            "{\"kind\":\"assessment\"}",
        ),
        (
            "knowledge-revisions",
            "nested/revision.json",
            "{\"kind\":\"knowledge-revision\"}",
        ),
        (
            "refresh-reviews",
            "nested/review.json",
            "{\"kind\":\"refresh\"}",
        ),
    ];
    for (name, relative, body) in legacy_dirs {
        let folder = f.translation().join(name).join("nested");
        fs::create_dir_all(&folder).unwrap();
        let relative_name = relative.strip_prefix("nested/").unwrap();
        fs::write(folder.join(relative_name), body).unwrap();
    }
    let before_name = format!("knowledge-before-{}.json", f.chapter);
    fs::write(f.translation().join(&before_name), "{\"before\":true}").unwrap();

    let chapters_before = fs::read(f.translation().join("chapters.json")).unwrap();
    let manuscript_before = fs::read(f.edition.join("manuscript.md")).unwrap();
    let edition_before = fs::read(f.translation().join("edition.json")).unwrap();

    // Put the legacy portable history into a real Git commit, forcing the legacy paths
    // that the new scoped ignore rules already ignore.
    git(f.root.path(), &["init", "--quiet"]);
    git(f.root.path(), &["config", "user.email", "test@example.com"]);
    git(
        f.root.path(),
        &["config", "user.name", "Lean storage acceptance"],
    );
    git(f.root.path(), &["add", "-A"]);
    for legacy in [
        "library/english/.iriebook/translation/operations",
        "library/english/.iriebook/translation/assessments",
        "library/english/.iriebook/translation/knowledge-revisions",
        "library/english/.iriebook/translation/refresh-reviews",
    ] {
        git(f.root.path(), &["add", "-f", legacy]);
    }
    git(
        f.root.path(),
        &[
            "add",
            "-f",
            &format!("library/english/.iriebook/translation/{before_name}"),
            &format!(
                "library/english/.iriebook/translation/snapshots/{}.md",
                dirty_snapshot.as_str()
            ),
            &format!(
                "library/english/.iriebook/translation/snapshots/{}.md",
                legacy_snapshot.as_str()
            ),
        ],
    );
    git(
        f.root.path(),
        &["commit", "--quiet", "-m", "seed legacy portable history"],
    );

    let opened = f.editorial.open(&f.edition).unwrap();
    assert_eq!(opened.chapters[0].working, "Portable saved wording\n");
    assert_eq!(
        fs::read(f.translation().join("chapters.json")).unwrap(),
        chapters_before,
        "lazy migration must not rewrite chapters.json"
    );
    assert_eq!(
        fs::read(f.edition.join("manuscript.md")).unwrap(),
        manuscript_before,
        "lazy migration must not rewrite the manuscript"
    );
    assert_eq!(
        fs::read(f.translation().join("edition.json")).unwrap(),
        edition_before,
        "lazy migration must not rewrite the edition manifest"
    );
    assert_eq!(
        fs::read(f.translation().join("knowledge.json")).unwrap(),
        knowledge_bytes,
        "active knowledge.json remains portable and unchanged"
    );
    assert_eq!(
        TranslationKnowledgeManager
            .read(&f.edition)
            .unwrap()
            .unwrap()
            .revision,
        knowledge.revision
    );

    let referenced: HashSet<String> = opened
        .state
        .snapshot_references()
        .into_iter()
        .map(|id| id.as_str().to_owned())
        .collect();
    assert_eq!(f.tracked_snapshot_ids(), referenced);
    assert!(f.tracked_snapshot(&accepted_working).is_file());
    assert!(!f.tracked_snapshot(&dirty_snapshot).exists());
    assert!(f.local_snapshot(&dirty_snapshot).is_file());
    assert!(!f.tracked_snapshot(&legacy_snapshot).exists());
    assert!(f.local_snapshot(&legacy_snapshot).is_file());
    assert_eq!(
        EditorialStore::read_snapshot_optional(&f.edition, &dirty_snapshot)
            .unwrap()
            .as_deref(),
        Some("Dirty local draft wording\n")
    );
    assert_eq!(
        EditorialStore::read_snapshot_optional(&f.edition, &legacy_snapshot)
            .unwrap()
            .as_deref(),
        Some(legacy_text)
    );
    for (name, _, body) in legacy_dirs {
        assert!(!f.translation().join(name).exists());
        assert_eq!(
            fs::read_to_string(f.local().join(name).join("nested").join(format!(
                "{}.json",
                match name {
                    "operations" => "operation",
                    "assessments" => "assessment",
                    "knowledge-revisions" => "revision",
                    _ => "review",
                }
            )))
            .unwrap(),
            body
        );
    }
    assert!(!f.translation().join(&before_name).exists());
    assert_eq!(
        fs::read_to_string(f.local().join(&before_name)).unwrap(),
        "{\"before\":true}"
    );
    let ignore = fs::read_to_string(f.edition.join(".iriebook/.gitignore")).unwrap();
    assert!(ignore.lines().any(|line| line == "local/"), "{ignore}");
    assert!(
        ignore.lines().any(|line| line == "translation/operations/"),
        "{ignore}"
    );

    // Git sees the migrated tracked history disappear; the local cache stays ignored.
    let status = git(
        f.root.path(),
        &["status", "--porcelain", "--untracked-files=all"],
    );
    assert!(
        status.contains("translation/operations/nested/operation.json"),
        "{status}"
    );
    assert!(
        !status.contains(".iriebook/local/") && !status.contains("/drafts/"),
        "local history and drafts must remain ignored:\n{status}"
    );
    git(f.root.path(), &["add", "-A"]);
    git(
        f.root.path(),
        &[
            "commit",
            "--quiet",
            "-m",
            "migrate local history out of portable tree",
        ],
    );
    let tracked = git(f.root.path(), &["ls-files"]);
    for absent in [
        "/local/",
        "/drafts/",
        "/operations/",
        "/assessments/",
        "/knowledge-revisions/",
        "/refresh-reviews/",
        "knowledge-before-",
    ] {
        assert!(
            !tracked.contains(absent),
            "{absent} must not be tracked:\n{tracked}"
        );
    }
    assert!(tracked.contains("translation/chapters.json"));
    assert!(tracked.contains("translation/knowledge.json"));
    assert!(tracked.contains("manuscript.md"));

    // A second open is idempotent, and a clone carries only the portable translation.
    let reopened = f.editorial.open(&f.edition).unwrap();
    assert_eq!(reopened.state, opened.state);
    let clone_root = TempDir::new().unwrap();
    git(
        clone_root.path(),
        &[
            "clone",
            "--quiet",
            f.root.path().to_str().unwrap(),
            clone_root.path().join("clone").to_str().unwrap(),
        ],
    );
    let clone_edition = clone_root.path().join("clone/library/english");
    assert!(!clone_edition.join(".iriebook/local").exists());
    assert!(!clone_edition.join(".iriebook/translation/drafts").exists());
    let cloned = EditorialManager::default().open(&clone_edition).unwrap();
    assert_eq!(cloned.state, opened.state);
    assert_eq!(
        fs::read_to_string(clone_edition.join("manuscript.md")).unwrap(),
        "Portable saved wording\n"
    );

    // The dirty draft survived locally through migration and can still be resumed and flushed.
    let resumed = drafts.resume_checkpoint(&f.edition, dirty.id).unwrap();
    assert!(resumed.is_dirty());
    assert_eq!(resumed.chapters[0].text, dirty_snapshot);
    drafts.flush(&f.edition, &resumed).unwrap();
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "Dirty local draft wording\n"
    );
    assert!(f.tracked_snapshot(&dirty_snapshot).is_file());
    assert!(!f.local_snapshot(&dirty_snapshot).exists());
    assert_eq!(
        EditorialStore::read_snapshot_optional(&f.edition, &dirty_snapshot)
            .unwrap()
            .as_deref(),
        Some("Dirty local draft wording\n")
    );
}

#[test]
fn saves_promote_current_snapshots_demote_replaced_ones_and_retention_never_touches_portable_state()
{
    let f = Fixture::new();
    let initial = f.editorial.open(&f.edition).unwrap().state;
    let first = f
        .editorial
        .save_chapter(&f.edition, &initial, f.chapter, "First saved wording\n")
        .unwrap();
    let first_working = first.state.chapters[0].working.clone();
    let first_referenced: HashSet<String> = first
        .state
        .snapshot_references()
        .into_iter()
        .map(|id| id.as_str().to_owned())
        .collect();
    assert_eq!(f.tracked_snapshot_ids(), first_referenced);
    assert!(f.tracked_snapshot(&first_working).is_file());

    let second = f
        .editorial
        .save_chapter(
            &f.edition,
            &first.state,
            f.chapter,
            "Second saved wording\n",
        )
        .unwrap();
    let second_working = second.state.chapters[0].working.clone();
    let second_referenced: HashSet<String> = second
        .state
        .snapshot_references()
        .into_iter()
        .map(|id| id.as_str().to_owned())
        .collect();
    assert_eq!(f.tracked_snapshot_ids(), second_referenced);
    assert!(f.tracked_snapshot(&second_working).is_file());
    assert!(!f.tracked_snapshot(&first_working).exists());
    assert!(f.local_snapshot(&first_working).is_file());
    assert_eq!(
        EditorialStore::read_snapshot_optional(&f.edition, &first_working)
            .unwrap()
            .as_deref(),
        Some("First saved wording\n")
    );
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "Second saved wording\n"
    );

    // Keep a clean local draft head so retention has its checkpoint folder, then add
    // an orphan local snapshot and run retention: only local unreferenced evidence
    // is pruned; portable current-state snapshots and manuscript stay untouched.
    let drafts = EditorialDraftManager::new(f.editorial.clone());
    let _clean_head = drafts.start(&f.edition).unwrap();
    let orphan_text = "Orphan local wording\n";
    let orphan = SnapshotId::for_text(orphan_text);
    fs::create_dir_all(f.local().join("snapshots")).unwrap();
    fs::write(f.local_snapshot(&orphan), orphan_text).unwrap();
    let chapters_before = fs::read(f.translation().join("chapters.json")).unwrap();
    let manuscript_before = fs::read(f.edition.join("manuscript.md")).unwrap();
    let report = EditorialRetentionManager.cleanup(&f.edition).unwrap();
    assert!(
        report.skipped.is_none(),
        "retention must run for the local cache: {report:?}"
    );
    assert!(!f.local_snapshot(&orphan).exists(), "{report:?}");
    assert!(
        !f.local_snapshot(&first_working).exists(),
        "unreferenced replaced snapshot is pruned from local history: {report:?}"
    );
    assert_eq!(f.tracked_snapshot_ids(), second_referenced);
    assert_eq!(
        fs::read(f.translation().join("chapters.json")).unwrap(),
        chapters_before
    );
    assert_eq!(
        fs::read(f.edition.join("manuscript.md")).unwrap(),
        manuscript_before
    );
    assert_eq!(
        EditorialStore::read_snapshot_optional(&f.edition, &first_working).unwrap(),
        None
    );
    assert!(f.tracked_snapshot(&second_working).is_file());
}
