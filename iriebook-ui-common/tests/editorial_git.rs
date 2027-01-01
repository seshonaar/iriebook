use iriebook::managers::generation_locks::ChapterGenerationLocks;
use iriebook::utilities::types::GitRebaseConflict;
use iriebook::{
    resource_access::translation_store::TranslationStore, utilities::translation::EditionManifest,
};
use iriebook_ui_common::{
    editorial_commands as api,
    editorial_git::{self, EditorGitInput, EditorGitRequest, EditorialRepositorySave},
    editorial_sessions::EditorialSessions,
    git_operations::GitOperationOutcome,
};
use std::sync::Arc;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

struct Fixture {
    root: tempfile::TempDir,
    book: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("novel/source.md");
        let book = root.path().join("novel/translations/en/manuscript.md");
        fs::create_dir_all(book.parent().unwrap()).unwrap();
        fs::write(&source, "## One\r\nSource\r\n").unwrap();
        fs::write(&book, "").unwrap();
        let identity = TranslationStore::initialize_source(&source).unwrap();
        TranslationStore::create_edition(
            book.parent().unwrap(),
            &EditionManifest::new(identity.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        Self { root, book }
    }
    fn path(&self) -> &str {
        self.book.to_str().unwrap()
    }
    fn request(&self, view: &api::EditorWorkspace) -> EditorGitRequest {
        EditorGitRequest {
            workspace_path: self.root.path().to_string_lossy().into(),
            message: "Save exact input".into(),
            editors: vec![EditorGitInput {
                edition_id: view.edition_id,
                expected_revision: view.revision,
                edit: Some(api::EditorChapterInput {
                    id: view.chapters[0].id,
                    text: "Typed before Git 🦇\r\n".into(),
                }),
            }],
        }
    }
}

struct Publisher<'a> {
    calls: AtomicUsize,
    sessions: &'a EditorialSessions,
    book: &'a Path,
    fail: bool,
}
impl EditorialRepositorySave for Publisher<'_> {
    async fn save(&self, _path: &Path, _message: &str) -> Result<GitOperationOutcome, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        assert_eq!(
            fs::read_to_string(self.book).unwrap(),
            "Typed before Git 🦇\r\n"
        );
        assert!(
            self.sessions.open(self.book.parent().unwrap()).is_err(),
            "Session writes must remain fenced throughout Git"
        );
        tokio::task::yield_now().await;
        if self.fail {
            Err("Git failed after settlement".into())
        } else {
            Ok(GitOperationOutcome::Completed("Published".into()))
        }
    }
}

struct ConflictPublisher<'a> {
    calls: AtomicUsize,
    sessions: &'a EditorialSessions,
    book: &'a Path,
}

impl EditorialRepositorySave for ConflictPublisher<'_> {
    async fn save(&self, path: &Path, _message: &str) -> Result<GitOperationOutcome, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        assert_eq!(
            fs::read_to_string(self.book).unwrap(),
            "Typed before Git 🦇\r\n"
        );
        assert!(self.sessions.open(self.book.parent().unwrap()).is_err());
        Ok(GitOperationOutcome::RebaseConflict(GitRebaseConflict {
            repository_path: path.display().to_string(),
            branch: "master".into(),
            remote_ref: "origin/master".into(),
            files: vec!["novel/translations/en/manuscript.md".into()],
            instructions: "Resolve the conflict".into(),
        }))
    }
}

#[tokio::test]
async fn saves_exact_input_before_git_and_releases_the_fence_after_publication() {
    let f = Fixture::new();
    let sessions = EditorialSessions::new(
        f.root.path().into(),
        Arc::new(ChapterGenerationLocks::new()),
    );
    let opened = api::open(&sessions, f.path()).unwrap();
    let publisher = Publisher {
        calls: AtomicUsize::new(0),
        sessions: &sessions,
        book: &f.book,
        fail: false,
    };
    let result = editorial_git::save(&sessions, f.request(&opened), &publisher)
        .await
        .unwrap();
    assert_eq!(publisher.calls.load(Ordering::SeqCst), 1);
    assert!(result.error.is_none());
    assert_eq!(result.message.as_deref(), Some("Published"));
    let ack = result.settlements[0].settlement.as_ref().unwrap();
    assert!(ack.operation_error.is_none());
    assert!(!ack.workspace.dirty);
    assert!(ack.workspace.chapters[0].acceptances.is_empty());
    assert_eq!(
        api::open(&sessions, f.path()).unwrap().revision,
        ack.workspace.revision
    );
}

#[tokio::test]
async fn failed_canonical_publication_returns_advanced_checkpoint_and_never_starts_git() {
    let f = Fixture::new();
    let sessions = EditorialSessions::new(
        f.root.path().into(),
        Arc::new(ChapterGenerationLocks::new()),
    );
    let opened = api::open(&sessions, f.path()).unwrap();
    fs::write(&f.book, "External competing wording").unwrap();
    let publisher = Publisher {
        calls: AtomicUsize::new(0),
        sessions: &sessions,
        book: &f.book,
        fail: false,
    };
    let result = editorial_git::save(&sessions, f.request(&opened), &publisher)
        .await
        .unwrap();
    assert_eq!(publisher.calls.load(Ordering::SeqCst), 0);
    assert!(result.error.is_some());
    let ack = result.settlements[0].settlement.as_ref().unwrap();
    assert!(ack.operation_error.is_some());
    assert_ne!(ack.workspace.revision, opened.revision);
    assert_eq!(ack.workspace.chapters[0].text, "Typed before Git 🦇\r\n");
    assert_eq!(
        fs::read_to_string(&f.book).unwrap(),
        "External competing wording"
    );
    assert!(api::open(&sessions, f.path()).is_ok());
}

#[tokio::test]
async fn rebase_conflict_returns_copyable_recovery_without_error_and_releases_the_fence() {
    let f = Fixture::new();
    let sessions = EditorialSessions::new(
        f.root.path().into(),
        Arc::new(ChapterGenerationLocks::new()),
    );
    let opened = api::open(&sessions, f.path()).unwrap();
    let publisher = ConflictPublisher {
        calls: AtomicUsize::new(0),
        sessions: &sessions,
        book: &f.book,
    };
    let result = editorial_git::save(&sessions, f.request(&opened), &publisher)
        .await
        .unwrap();
    assert_eq!(publisher.calls.load(Ordering::SeqCst), 1);
    assert!(result.error.is_none());
    assert!(result.message.is_none());
    let conflict = result.conflict.unwrap();
    assert_eq!(
        conflict.repository_path,
        f.root.path().display().to_string()
    );
    assert_eq!(conflict.branch, "master");
    assert_eq!(conflict.instructions, "Resolve the conflict");
    assert!(api::open(&sessions, f.path()).is_ok());
}

#[tokio::test]
async fn git_failure_keeps_successful_editor_acknowledgments_and_releases_the_fence() {
    let f = Fixture::new();
    let sessions = EditorialSessions::new(
        f.root.path().into(),
        Arc::new(ChapterGenerationLocks::new()),
    );
    let opened = api::open(&sessions, f.path()).unwrap();
    let publisher = Publisher {
        calls: AtomicUsize::new(0),
        sessions: &sessions,
        book: &f.book,
        fail: true,
    };
    let result = editorial_git::save(&sessions, f.request(&opened), &publisher)
        .await
        .unwrap();
    assert_eq!(result.error.as_deref(), Some("Git failed after settlement"));
    assert!(
        !result.settlements[0]
            .settlement
            .as_ref()
            .unwrap()
            .workspace
            .dirty
    );
    assert!(api::open(&sessions, f.path()).is_ok());
}

#[tokio::test]
async fn wrong_library_or_duplicate_input_is_refused_before_any_editor_write() {
    let f = Fixture::new();
    let sessions = EditorialSessions::new(
        f.root.path().into(),
        Arc::new(ChapterGenerationLocks::new()),
    );
    let opened = api::open(&sessions, f.path()).unwrap();
    let publisher = Publisher {
        calls: AtomicUsize::new(0),
        sessions: &sessions,
        book: &f.book,
        fail: false,
    };
    let mut request = f.request(&opened);
    request.workspace_path = f.book.parent().unwrap().to_string_lossy().into();
    assert!(
        editorial_git::save(&sessions, request, &publisher)
            .await
            .is_err()
    );
    let mut request = f.request(&opened);
    request.editors.extend(f.request(&opened).editors);
    assert!(
        editorial_git::save(&sessions, request, &publisher)
            .await
            .is_err()
    );
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "");
    assert_eq!(publisher.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn missing_owned_editor_is_refused_for_clean_or_dirty_checkpoints() {
    let f = Fixture::new();
    let sessions = EditorialSessions::new(
        f.root.path().into(),
        Arc::new(ChapterGenerationLocks::new()),
    );
    let opened = api::open(&sessions, f.path()).unwrap();
    let publisher = Publisher {
        calls: AtomicUsize::new(0),
        sessions: &sessions,
        book: &f.book,
        fail: false,
    };
    let mut clean = f.request(&opened);
    clean.editors.clear();
    assert!(
        editorial_git::save(&sessions, clean, &publisher)
            .await
            .is_err()
    );
    let edited = api::apply(
        &sessions,
        api::EditorRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
            action: api::EditorAction::Edit {
                chapter_id: opened.chapters[0].id,
                text: "Owned pending".into(),
            },
        },
    )
    .unwrap();
    let mut request = f.request(&edited);
    request.editors.clear();
    assert!(
        editorial_git::save(&sessions, request, &publisher)
            .await
            .is_err()
    );
    assert_eq!(publisher.calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        api::open(&sessions, f.path()).unwrap().chapters[0].text,
        "Owned pending"
    );
}

#[tokio::test]
async fn cancelling_git_releases_the_session_fence_without_undoing_settled_work() {
    struct PendingPublisher;
    impl EditorialRepositorySave for PendingPublisher {
        async fn save(&self, _: &Path, _: &str) -> Result<GitOperationOutcome, String> {
            std::future::pending().await
        }
    }
    let f = Fixture::new();
    let sessions = EditorialSessions::new(
        f.root.path().into(),
        Arc::new(ChapterGenerationLocks::new()),
    );
    let opened = api::open(&sessions, f.path()).unwrap();
    let mut saving = Box::pin(editorial_git::save(
        &sessions,
        f.request(&opened),
        &PendingPublisher,
    ));
    tokio::select! {
        _ = &mut saving => panic!("Publisher must remain pending"),
        _ = tokio::task::yield_now() => {},
    }
    assert!(api::open(&sessions, f.path()).is_err());
    drop(saving);
    let reopened = api::open(&sessions, f.path()).unwrap();
    assert_eq!(reopened.chapters[0].text, "Typed before Git 🦇\r\n");
    assert!(!reopened.dirty);
}

#[tokio::test]
async fn one_failed_edition_blocks_git_but_returns_both_successful_and_pending_checkpoints() {
    let f = Fixture::new();
    let second = f.root.path().join("novel/translations/fr/manuscript.md");
    fs::create_dir_all(second.parent().unwrap()).unwrap();
    fs::write(&second, "").unwrap();
    let identity =
        TranslationStore::initialize_source(&f.root.path().join("novel/source.md")).unwrap();
    TranslationStore::create_edition(
        second.parent().unwrap(),
        &EditionManifest::new(identity.source_id, "French", "ro", "fr").unwrap(),
    )
    .unwrap();
    let sessions = EditorialSessions::new(
        f.root.path().into(),
        Arc::new(ChapterGenerationLocks::new()),
    );
    let first = api::open(&sessions, f.path()).unwrap();
    let other = api::open(&sessions, second.to_str().unwrap()).unwrap();
    fs::write(&second, "Competing French wording").unwrap();
    let publisher = Publisher {
        calls: AtomicUsize::new(0),
        sessions: &sessions,
        book: &f.book,
        fail: false,
    };
    let mut request = f.request(&first);
    request.editors.extend(f.request(&other).editors);
    let result = editorial_git::save(&sessions, request, &publisher)
        .await
        .unwrap();
    assert_eq!(publisher.calls.load(Ordering::SeqCst), 0);
    assert!(result.error.is_some());
    assert_eq!(result.settlements.len(), 2);
    assert!(
        result.settlements[0]
            .settlement
            .as_ref()
            .unwrap()
            .operation_error
            .is_none()
    );
    assert!(
        result.settlements[1]
            .settlement
            .as_ref()
            .unwrap()
            .operation_error
            .is_some()
    );
    assert_eq!(
        fs::read_to_string(&f.book).unwrap(),
        "Typed before Git 🦇\r\n"
    );
    assert_eq!(
        fs::read_to_string(&second).unwrap(),
        "Competing French wording"
    );
    assert_eq!(
        api::open(&sessions, second.to_str().unwrap())
            .unwrap()
            .chapters[0]
            .text,
        "Typed before Git 🦇\r\n"
    );
}
