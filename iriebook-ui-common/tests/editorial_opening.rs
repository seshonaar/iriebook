use iriebook::managers::generation_locks::ChapterGenerationLocks;
use iriebook::{
    engines::translation::editorial_state::plan_chapter_edits,
    managers::editorial_manager::EditorialManager,
    resource_access::{editorial_store::EditorialStore, translation_store::TranslationStore},
    utilities::{
        editorial_drafts::{ChapterEdit, EditorialToken},
        translation::EditionManifest,
    },
};
use iriebook_ui_common::{editorial_commands as api, editorial_sessions::EditorialSessions};
use std::sync::Arc;
use std::{fs, path::PathBuf};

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
        fs::write(&source, "## One\r\nSource 🦇\r\n").unwrap();
        fs::write(&book, "").unwrap();
        let identity = TranslationStore::initialize_source(&source).unwrap();
        TranslationStore::create_edition(
            book.parent().unwrap(),
            &EditionManifest::new(identity.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        Self { root, source, book }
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
    fn interrupt(&self, sessions: &EditorialSessions) {
        let captured = sessions.open(self.book.parent().unwrap()).unwrap();
        let edits = captured
            .chapters
            .iter()
            .map(|c| ChapterEdit {
                id: c.id,
                text: "Recorded intent wording".into(),
            })
            .collect::<Vec<_>>();
        let (next, snapshots) = plan_chapter_edits(
            &captured.checkpoint.baseline,
            &edits,
            EditorialToken::new_v4(),
        )
        .unwrap();
        EditorialManager::default()
            .prepare_save(
                self.book.parent().unwrap(),
                Some(&captured.checkpoint.baseline),
                &next,
                &snapshots,
            )
            .unwrap();
    }
}

#[test]
fn cached_open_does_not_collide_with_another_writer_lease() {
    let f = Fixture::new();
    let sessions = f.sessions();
    api::open(&sessions, f.path()).unwrap();
    let _held = EditorialStore::lease(f.book.parent().unwrap()).unwrap();
    let opening = api::inspect_open(&sessions, f.path()).unwrap();
    assert!(matches!(opening, api::EditorOpening::Opened { .. }));
}

#[test]
fn structured_open_distinguishes_clean_reopen_from_explicit_dirty_resume() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let api::EditorOpening::Opened { workspace } = api::inspect_open(&sessions, f.path()).unwrap()
    else {
        panic!("Clean work must open without a prompt")
    };
    let clean = api::inspect_open(&f.sessions(), f.path()).unwrap();
    assert!(matches!(clean, api::EditorOpening::Opened { .. }));
    let edited = api::apply(
        &sessions,
        api::EditorRequest {
            edition_id: workspace.edition_id,
            expected_revision: workspace.revision,
            action: api::EditorAction::Edit {
                chapter_id: workspace.chapters[0].id,
                text: "Pending 🦇\r\n".into(),
            },
        },
    )
    .unwrap();
    // Navigating an already-owned session is not a restart or an implicit branch switch.
    assert!(matches!(
        api::inspect_open(&sessions, f.path()).unwrap(),
        api::EditorOpening::Opened { .. }
    ));
    let api::EditorOpening::ResumeRequired {
        checkpoints,
        after_recovery,
    } = api::inspect_open(&f.sessions(), f.path()).unwrap()
    else {
        panic!("Dirty work must require named resume")
    };
    assert!(!after_recovery);
    assert!(
        checkpoints
            .iter()
            .any(|c| c.id == edited.checkpoint_id && c.dirty)
    );
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "");
}

#[test]
fn ordinary_clean_opens_retire_dead_heads_without_a_manual_cleanup() {
    let f = Fixture::new();
    for _ in 0..6 {
        let sessions = f.sessions();
        assert!(
            matches!(
                api::inspect_open(&sessions, f.path()).unwrap(),
                api::EditorOpening::Opened { .. }
            ),
            "a clean edition must keep opening without a prompt"
        );
    }
    let drafts = f
        .book
        .parent()
        .unwrap()
        .join(".iriebook/translation/drafts");
    let count = fs::read_dir(drafts).unwrap().count();
    assert!(
        count <= 3,
        "clean opens must not accumulate dead heads; found {count}"
    );
}

#[test]
fn interrupted_publication_has_precedence_and_recovery_does_not_resume_a_branch() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = api::open(&sessions, f.path()).unwrap();
    let edited = api::apply(
        &sessions,
        api::EditorRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
            action: api::EditorAction::Edit {
                chapter_id: opened.chapters[0].id,
                text: "Checkpoint wording".into(),
            },
        },
    )
    .unwrap();
    f.interrupt(&sessions);
    assert!(matches!(
        api::inspect_open(&sessions, f.path()).unwrap(),
        api::EditorOpening::RecoveryRequired
    ));
    let restarted = f.sessions();
    assert!(matches!(
        api::inspect_open(&restarted, f.path()).unwrap(),
        api::EditorOpening::RecoveryRequired
    ));
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "");
    let api::EditorOpening::ResumeRequired {
        checkpoints,
        after_recovery,
    } = api::recover_open(&restarted, f.path()).unwrap()
    else {
        panic!("Recovery must not choose a branch")
    };
    assert!(after_recovery);
    assert!(
        checkpoints
            .iter()
            .any(|c| c.id == edited.checkpoint_id && c.dirty)
    );
    assert_eq!(
        fs::read_to_string(&f.book).unwrap(),
        "Recorded intent wording"
    );
    // The restart owner still has no selected branch after recovery.
    assert!(
        api::settle(
            &restarted,
            api::EditorWriteRequest {
                edition_id: edited.edition_id,
                expected_revision: edited.revision,
                edit: None,
                intent: api::EditorWriteIntent::Save
            }
        )
        .is_err()
    );
    let resumed = api::resume(&restarted, f.path(), &edited.checkpoint_id.to_string()).unwrap();
    assert!(resumed.dirty);
    assert!(resumed.review.is_none());
    assert_eq!(resumed.chapters[0].text, "Checkpoint wording");
    assert_eq!(
        fs::read_to_string(&f.book).unwrap(),
        "Recorded intent wording"
    );
    let refreshed = api::settle(
        &restarted,
        api::EditorWriteRequest {
            edition_id: resumed.edition_id,
            expected_revision: resumed.revision,
            edit: None,
            intent: api::EditorWriteIntent::Refresh,
        },
    )
    .unwrap();
    assert!(refreshed.operation_error.is_none());
    assert!(refreshed.workspace.review.is_some());
}

#[test]
fn initial_recovery_without_checkpoints_requires_explicit_open_not_invented_resume() {
    let f = Fixture::new();
    let manager = EditorialManager::default();
    let initialized = manager
        .initialize(&f.source, f.book.parent().unwrap())
        .unwrap();
    let edits = initialized
        .chapters
        .iter()
        .map(|c| ChapterEdit {
            id: c.id,
            text: "Recovered saved text".into(),
        })
        .collect::<Vec<_>>();
    let (next, snapshots) =
        plan_chapter_edits(&initialized.state, &edits, EditorialToken::new_v4()).unwrap();
    manager
        .prepare_save(
            f.book.parent().unwrap(),
            Some(&initialized.state),
            &next,
            &snapshots,
        )
        .unwrap();
    let sessions = f.sessions();
    let api::EditorOpening::ResumeRequired {
        checkpoints,
        after_recovery,
    } = api::recover_open(&sessions, f.path()).unwrap()
    else {
        panic!("Explicit continuation required")
    };
    assert!(checkpoints.is_empty());
    assert!(after_recovery);
    let api::EditorOpening::Opened { workspace } = api::inspect_open(&sessions, f.path()).unwrap()
    else {
        panic!("Explicit clean open must work")
    };
    assert_eq!(workspace.chapters[0].text, "Recovered saved text");
}

#[test]
fn corrupt_intent_is_an_error_not_a_guessed_recovery_prompt() {
    let f = Fixture::new();
    let sessions = f.sessions();
    api::open(&sessions, f.path()).unwrap();
    fs::write(
        f.book
            .parent()
            .unwrap()
            .join(".iriebook/translation/pending-editorial.json"),
        "{\"format_version\":999}",
    )
    .unwrap();
    assert!(api::inspect_open(&sessions, f.path()).is_err());
    assert!(api::recover_open(&sessions, f.path()).is_err());
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "");
}

#[test]
fn recovery_requires_explicit_reselection_even_for_an_already_cached_owner() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = api::open(&sessions, f.path()).unwrap();
    let other = iriebook::managers::editorial_drafts::EditorialDraftManager::default()
        .start(f.book.parent().unwrap())
        .unwrap();
    f.interrupt(&sessions);
    assert!(api::resume(&sessions, f.path(), &other.id.to_string()).is_err());
    api::recover_open(&sessions, f.path()).unwrap();
    assert!(matches!(
        api::inspect_open(&sessions, f.path()).unwrap(),
        api::EditorOpening::ResumeRequired {
            after_recovery: true,
            ..
        }
    ));
    assert!(
        api::apply(
            &sessions,
            api::EditorRequest {
                edition_id: opened.edition_id,
                expected_revision: opened.revision,
                action: api::EditorAction::Flush
            }
        )
        .is_err()
    );
    let resumed = api::resume(&sessions, f.path(), &other.id.to_string()).unwrap();
    assert_eq!(resumed.checkpoint_id, other.id);
    assert!(resumed.review.is_none());
    assert!(
        api::checkpoints(&sessions, f.path())
            .unwrap()
            .iter()
            .any(|c| c.id == opened.checkpoint_id)
    );
}
