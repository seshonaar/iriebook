use iriebook::managers::generation_locks::ChapterGenerationLocks;
use iriebook::{
    resource_access::translation_store::TranslationStore,
    utilities::{translation::EditionManifest, types::GitRebaseConflict},
};
use iriebook_ui_common::{
    editorial_commands as api,
    editorial_git::EditorGitInput,
    editorial_sessions::EditorialSessions,
    editorial_sync::{self, EditorLatestRequest, EditorialRepositoryLatest},
    git_operations::GitOperationOutcome,
};
use std::sync::Arc;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

fn book(root: &Path) -> PathBuf {
    let source = root.join("novel/source.md");
    let book = root.join("novel/translations/en/manuscript.md");
    fs::create_dir_all(book.parent().unwrap()).unwrap();
    fs::write(&source, "## One\nOriginal\n").unwrap();
    fs::write(&book, "").unwrap();
    let id = TranslationStore::initialize_source(&source).unwrap();
    TranslationStore::create_edition(
        book.parent().unwrap(),
        &EditionManifest::new(id.source_id, "English", "ro", "en").unwrap(),
    )
    .unwrap();
    book
}

#[derive(Default)]
struct RecordingLatest {
    calls: Mutex<Vec<PathBuf>>,
    message: Mutex<Option<Result<GitOperationOutcome, String>>>,
    pulled: AtomicBool,
    local_changes: Mutex<Option<Result<bool, String>>>,
}

impl RecordingLatest {
    fn failing(error: &str) -> Self {
        Self {
            calls: Mutex::default(),
            message: Mutex::new(Some(Err(error.into()))),
            pulled: AtomicBool::new(false),
            local_changes: Mutex::default(),
        }
    }
    fn dirty() -> Self {
        Self {
            local_changes: Mutex::new(Some(Ok(true))),
            ..Self::default()
        }
    }
    fn unreadable_status() -> Self {
        Self {
            local_changes: Mutex::new(Some(Err("Cannot inspect the working tree".into()))),
            ..Self::default()
        }
    }
    fn conflict(conflict: GitRebaseConflict) -> Self {
        Self {
            message: Mutex::new(Some(Ok(GitOperationOutcome::RebaseConflict(conflict)))),
            ..Self::default()
        }
    }
    fn calls(&self) -> usize {
        self.calls.lock().unwrap().len()
    }
}

impl EditorialRepositoryLatest for RecordingLatest {
    async fn has_local_changes(&self, _path: &Path) -> Result<bool, String> {
        self.local_changes
            .lock()
            .unwrap()
            .clone()
            .unwrap_or(Ok(false))
    }

    async fn latest(&self, path: &Path) -> Result<GitOperationOutcome, String> {
        self.calls.lock().unwrap().push(path.into());
        self.pulled.store(true, Ordering::Release);
        self.message
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| Ok(GitOperationOutcome::Completed("Pulled".into())))
    }
}

fn request(root: &Path, view: &api::EditorWorkspace, text: &str) -> EditorLatestRequest {
    EditorLatestRequest {
        workspace_path: root.to_string_lossy().into(),
        editors: vec![EditorGitInput {
            edition_id: view.edition_id,
            expected_revision: view.revision,
            edit: Some(api::EditorChapterInput {
                id: view.chapters[0].id,
                text: text.into(),
            }),
        }],
    }
}

#[tokio::test]
async fn get_latest_settles_exact_buffers_before_pulling() {
    let root = tempfile::tempdir().unwrap();
    let path = book(root.path());
    let sessions =
        EditorialSessions::new(root.path().into(), Arc::new(ChapterGenerationLocks::new()));
    let opened = api::open(&sessions, path.to_str().unwrap()).unwrap();
    let source = RecordingLatest::default();
    let result = editorial_sync::latest(
        &sessions,
        request(root.path(), &opened, "Settled before pull 🦇"),
        &source,
    )
    .await
    .unwrap();
    assert!(result.error.is_none());
    assert_eq!(result.message.as_deref(), Some("Pulled"));
    assert_eq!(source.calls(), 1, "pull must start once, after settlement");
    assert!(source.pulled.load(Ordering::Acquire));
    assert_eq!(fs::read_to_string(&path).unwrap(), "Settled before pull 🦇");
    let ack = &result.settlements[0].settlement.as_ref().unwrap().workspace;
    assert_eq!(ack.chapters[0].text, "Settled before pull 🦇");
}

#[tokio::test]
async fn blocked_settlement_never_starts_get_latest_and_keeps_the_advanced_checkpoint() {
    let root = tempfile::tempdir().unwrap();
    let path = book(root.path());
    let sessions =
        EditorialSessions::new(root.path().into(), Arc::new(ChapterGenerationLocks::new()));
    let opened = api::open(&sessions, path.to_str().unwrap()).unwrap();
    fs::write(&path, "Competing external wording").unwrap();
    let source = RecordingLatest::default();
    let result = editorial_sync::latest(
        &sessions,
        request(root.path(), &opened, "Pending wording"),
        &source,
    )
    .await
    .unwrap();
    assert!(result.error.is_some());
    assert_eq!(source.calls(), 0, "a failed settlement must not pull");
    assert!(!source.pulled.load(Ordering::Acquire));
    let ack = result.settlements[0].settlement.as_ref().unwrap();
    assert!(ack.operation_error.is_some());
    assert_ne!(ack.workspace.revision, opened.revision);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "Competing external wording"
    );
}

#[tokio::test]
async fn pull_failure_returns_acknowledgments_without_retrying_or_losing_input() {
    let root = tempfile::tempdir().unwrap();
    let path = book(root.path());
    let sessions =
        EditorialSessions::new(root.path().into(), Arc::new(ChapterGenerationLocks::new()));
    let opened = api::open(&sessions, path.to_str().unwrap()).unwrap();
    let source = RecordingLatest::failing("Pull rejected: divergent branches");
    let result = editorial_sync::latest(
        &sessions,
        request(root.path(), &opened, "Settled despite pull failure"),
        &source,
    )
    .await
    .unwrap();
    assert_eq!(
        source.calls(),
        1,
        "a pull failure is reported once, never retried"
    );
    assert_eq!(
        result.error.as_deref(),
        Some("Pull rejected: divergent branches")
    );
    assert!(result.message.is_none());
    assert!(result.settlements[0].settlement.is_some());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "Settled despite pull failure"
    );
}

#[tokio::test]
async fn owned_editors_outside_the_batch_block_get_latest_before_any_pull() {
    let root = tempfile::tempdir().unwrap();
    let path = book(root.path());
    let sessions =
        EditorialSessions::new(root.path().into(), Arc::new(ChapterGenerationLocks::new()));
    api::open(&sessions, path.to_str().unwrap()).unwrap();
    let source = RecordingLatest::default();
    let error = editorial_sync::latest(
        &sessions,
        EditorLatestRequest {
            workspace_path: root.path().to_string_lossy().into(),
            editors: vec![],
        },
        &source,
    )
    .await;
    assert!(error.is_err());
    assert_eq!(source.calls(), 0);
}

#[tokio::test]
async fn another_library_cannot_pull_through_this_owner() {
    let root = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let path = book(root.path());
    let sessions =
        EditorialSessions::new(root.path().into(), Arc::new(ChapterGenerationLocks::new()));
    let opened = api::open(&sessions, path.to_str().unwrap()).unwrap();
    let source = RecordingLatest::default();
    let mut request = request(root.path(), &opened, "Must not publish");
    request.workspace_path = other.path().to_string_lossy().into();
    assert!(
        editorial_sync::latest(&sessions, request, &source)
            .await
            .is_err()
    );
    assert_eq!(source.calls(), 0);
    assert_eq!(fs::read_to_string(path).unwrap(), "");
}

#[tokio::test]
async fn settled_editorial_state_must_be_committed_before_the_pull_is_attempted() {
    let root = tempfile::tempdir().unwrap();
    let path = book(root.path());
    let sessions =
        EditorialSessions::new(root.path().into(), Arc::new(ChapterGenerationLocks::new()));
    let opened = api::open(&sessions, path.to_str().unwrap()).unwrap();
    let source = RecordingLatest::dirty();
    let result = editorial_sync::latest(
        &sessions,
        request(root.path(), &opened, "Settled but uncommitted"),
        &source,
    )
    .await
    .unwrap();
    assert_eq!(source.calls(), 0, "a dirty tree must not attempt a pull");
    let error = result.error.unwrap();
    assert!(error.contains("Save to GitHub"), "{error}");
    assert!(result.message.is_none());
    // Settlement still succeeded and remains durable: the wording is canonical and
    // the acknowledgment carries the advanced checkpoint.
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "Settled but uncommitted"
    );
    let ack = &result.settlements[0].settlement.as_ref().unwrap();
    assert!(ack.operation_error.is_none());
    assert_ne!(ack.workspace.revision, opened.revision);
}

#[tokio::test]
async fn unreadable_working_tree_is_reported_without_pulling() {
    let root = tempfile::tempdir().unwrap();
    let path = book(root.path());
    let sessions =
        EditorialSessions::new(root.path().into(), Arc::new(ChapterGenerationLocks::new()));
    let opened = api::open(&sessions, path.to_str().unwrap()).unwrap();
    let source = RecordingLatest::unreadable_status();
    let result = editorial_sync::latest(
        &sessions,
        request(root.path(), &opened, "Settled first"),
        &source,
    )
    .await
    .unwrap();
    assert_eq!(source.calls(), 0);
    assert_eq!(
        result.error.as_deref(),
        Some("Cannot inspect the working tree")
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "Settled first");
}

#[tokio::test]
async fn clean_tree_pulls_only_after_the_batch_settles() {
    let root = tempfile::tempdir().unwrap();
    let path = book(root.path());
    let sessions =
        EditorialSessions::new(root.path().into(), Arc::new(ChapterGenerationLocks::new()));
    let opened = api::open(&sessions, path.to_str().unwrap()).unwrap();
    let source = RecordingLatest::default();
    let result = editorial_sync::latest(
        &sessions,
        request(root.path(), &opened, "Clean tree pull"),
        &source,
    )
    .await
    .unwrap();
    assert_eq!(source.calls(), 1);
    assert!(result.error.is_none());
    assert_eq!(fs::read_to_string(&path).unwrap(), "Clean tree pull");
}

#[tokio::test]
async fn rebase_conflict_returns_copyable_recovery_without_error() {
    let root = tempfile::tempdir().unwrap();
    let path = book(root.path());
    let sessions =
        EditorialSessions::new(root.path().into(), Arc::new(ChapterGenerationLocks::new()));
    let opened = api::open(&sessions, path.to_str().unwrap()).unwrap();
    let source = RecordingLatest::conflict(GitRebaseConflict {
        repository_path: root.path().display().to_string(),
        branch: "master".into(),
        remote_ref: "origin/master".into(),
        files: vec!["novel/translations/en/manuscript.md".into()],
        instructions: "Resolve the conflict".into(),
    });
    let result = editorial_sync::latest(
        &sessions,
        request(root.path(), &opened, "Clean tree pull"),
        &source,
    )
    .await
    .unwrap();
    assert_eq!(source.calls(), 1);
    assert!(result.error.is_none());
    assert!(result.message.is_none());
    let conflict = result.conflict.unwrap();
    assert_eq!(conflict.branch, "master");
    assert_eq!(conflict.instructions, "Resolve the conflict");
}

#[tokio::test]
async fn an_idle_acknowledgment_leaves_the_library_pullable() {
    let root = tempfile::tempdir().unwrap();
    let path = book(root.path());
    let sessions =
        EditorialSessions::new(root.path().into(), Arc::new(ChapterGenerationLocks::new()));
    let opened = api::open(&sessions, path.to_str().unwrap()).unwrap();
    let source = RecordingLatest::default();
    // A mounted editor resubmits the text its checkpoint already publishes: the
    // settlement has nothing to persist, so the tree stays clean and a pull can run
    // without restarting the app.
    let current = opened.chapters[0].text.clone();
    let result =
        editorial_sync::latest(&sessions, request(root.path(), &opened, &current), &source)
            .await
            .unwrap();
    assert_eq!(
        source.calls(),
        1,
        "an unchanged acknowledgment must not dirty the tree"
    );
    assert!(result.error.is_none());
    assert_eq!(result.message.as_deref(), Some("Pulled"));
    let ack = result.settlements[0].settlement.as_ref().unwrap();
    assert!(ack.operation_error.is_none());
    assert_eq!(ack.workspace.revision, opened.revision);
}
