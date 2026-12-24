//! Independent acceptance for the shared editor session open path: legacy history migrates
//! locally, dirty/state contract stays intact, and a missing local cache does not block open/save.

use iriebook::{
    managers::{
        editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks,
    },
    resource_access::translation_store::TranslationStore,
    utilities::{
        editorial::SnapshotId, translation::EditionManifest, translation_chapters::ChapterId,
    },
};
use iriebook_ui_common::{editorial_commands as api, editorial_sessions::EditorialSessions};
use std::{fs, path::PathBuf, sync::Arc};
use tempfile::TempDir;

struct Fixture {
    root: TempDir,
    edition: PathBuf,
    manuscript: PathBuf,
    chapter: ChapterId,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let source_folder = root.path().join("original");
        fs::create_dir_all(&source_folder).unwrap();
        let source = source_folder.join("source.md");
        fs::write(&source, "## One\n\nSource text.\n").unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = root.path().join("english");
        fs::create_dir_all(&edition).unwrap();
        let manuscript = edition.join("manuscript.md");
        fs::write(&manuscript, "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        let editorial = Arc::new(EditorialManager::default());
        editorial.initialize(&source, &edition).unwrap();
        let chapter = editorial.open(&edition).unwrap().state.chapters[0].id;
        let drafts = EditorialDraftManager::new(editorial);
        let checkpoint = drafts.start(&edition).unwrap();
        let edited = drafts
            .edit(&edition, &checkpoint, chapter, "Portable session wording\n")
            .unwrap();
        drafts.flush(&edition, &edited).unwrap();
        Self {
            root,
            edition,
            manuscript,
            chapter,
        }
    }

    fn sessions(&self) -> EditorialSessions {
        EditorialSessions::new(
            self.root.path().to_path_buf(),
            Arc::new(ChapterGenerationLocks::new()),
        )
    }

    fn path(&self) -> &str {
        self.manuscript.to_str().unwrap()
    }

    fn translation(&self) -> PathBuf {
        self.edition.join(".iriebook/translation")
    }

    fn local(&self) -> PathBuf {
        self.edition.join(".iriebook/local/translation")
    }
}

#[test]
fn sessions_open_migrates_legacy_history_and_missing_local_cache_never_blocks_save() {
    let f = Fixture::new();
    let legacy_text = "Legacy session history wording\n";
    let legacy_snapshot = SnapshotId::for_text(legacy_text);
    fs::write(
        f.translation()
            .join("snapshots")
            .join(format!("{}.md", legacy_snapshot.as_str())),
        legacy_text,
    )
    .unwrap();
    for name in [
        "operations",
        "assessments",
        "knowledge-revisions",
        "refresh-reviews",
    ] {
        let folder = f.translation().join(name).join("nested");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("record.json"),
            format!("{{\"from\":\"{name}\"}}"),
        )
        .unwrap();
    }
    let before_name = format!("knowledge-before-{}.json", f.chapter);
    fs::write(f.translation().join(&before_name), "{\"before\":true}").unwrap();
    let chapters_before = fs::read(f.translation().join("chapters.json")).unwrap();
    let manuscript_before = fs::read(&f.manuscript).unwrap();

    let sessions = f.sessions();
    let api::EditorOpening::Opened { workspace } = api::inspect_open(&sessions, f.path()).unwrap()
    else {
        panic!("a clean legacy edition must open");
    };
    assert_eq!(workspace.chapters[0].text, "Portable session wording\n");
    assert_eq!(
        fs::read(f.translation().join("chapters.json")).unwrap(),
        chapters_before
    );
    assert_eq!(fs::read(&f.manuscript).unwrap(), manuscript_before);
    assert!(
        !f.translation()
            .join("snapshots")
            .join(format!("{}.md", legacy_snapshot.as_str()))
            .exists(),
        "unreferenced portable history must leave the portable snapshots folder"
    );
    for name in [
        "operations",
        "assessments",
        "knowledge-revisions",
        "refresh-reviews",
    ] {
        assert!(!f.translation().join(name).exists());
        assert!(f.local().join(name).join("nested/record.json").is_file());
    }
    assert!(!f.translation().join(&before_name).exists());
    assert!(f.local().join(&before_name).is_file());

    // The next open is idempotent.
    let api::EditorOpening::Opened { workspace: again } =
        api::inspect_open(&f.sessions(), f.path()).unwrap()
    else {
        panic!("second clean open must succeed");
    };
    assert_eq!(again.chapters[0].text, "Portable session wording\n");

    // Clearing local-only history leaves the portable translation fully editable and savable.
    fs::remove_dir_all(f.edition.join(".iriebook/local")).unwrap();
    let fresh = f.sessions();
    let api::EditorOpening::Opened {
        workspace: after_loss,
    } = api::inspect_open(&fresh, f.path()).unwrap()
    else {
        panic!("clean open must survive missing local history");
    };
    assert_eq!(after_loss.chapters[0].text, "Portable session wording\n");
    let edition_id = after_loss.edition_id;
    let revision = after_loss.revision;
    let chapter_id = after_loss.chapters[0].id;
    let edited = api::apply(
        &fresh,
        api::EditorRequest {
            edition_id,
            expected_revision: revision,
            action: api::EditorAction::Edit {
                chapter_id,
                text: "Saved after local loss\n".into(),
            },
        },
    )
    .unwrap();
    let flushed = api::apply(
        &fresh,
        api::EditorRequest {
            edition_id: edited.edition_id,
            expected_revision: edited.revision,
            action: api::EditorAction::Flush,
        },
    )
    .unwrap();
    assert_eq!(flushed.chapters[0].text, "Saved after local loss\n");
    assert_eq!(
        fs::read_to_string(&f.manuscript).unwrap(),
        "Saved after local loss\n"
    );
}
