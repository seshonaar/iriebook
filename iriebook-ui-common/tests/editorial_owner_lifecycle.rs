use iriebook::managers::generation_locks::ChapterGenerationLocks;
use iriebook::{
    resource_access::translation_store::TranslationStore, utilities::translation::EditionManifest,
};
use iriebook_ui_common::{editorial_commands as api, editorial_sessions::EditorialSessions};
use std::sync::Arc;
use std::{fs, path::PathBuf};

fn fixture() -> (tempfile::TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("novel/source.md");
    let book = root.path().join("novel/translations/en/manuscript.md");
    fs::create_dir_all(book.parent().unwrap()).unwrap();
    fs::write(&source, "## One\nOriginal\n").unwrap();
    fs::write(&book, "").unwrap();
    let identity = TranslationStore::initialize_source(&source).unwrap();
    TranslationStore::create_edition(
        book.parent().unwrap(),
        &EditionManifest::new(identity.source_id, "English", "ro", "en").unwrap(),
    )
    .unwrap();
    (root, book)
}

#[test]
fn even_a_clean_editor_prevents_unsettled_owner_retirement() {
    let (root, book) = fixture();
    let sessions =
        EditorialSessions::new(root.path().into(), Arc::new(ChapterGenerationLocks::new()));
    let opened = api::open(&sessions, book.to_str().unwrap()).unwrap();
    assert!(!opened.dirty);
    // A clean checkpoint does not imply the mounted widget has no transient input.
    assert!(sessions.retire_if_unowned().is_err());
    assert_eq!(
        api::open(&sessions, book.to_str().unwrap())
            .unwrap()
            .revision,
        opened.revision
    );
}

#[test]
fn refused_retirement_preserves_dirty_branch_and_acceptance_history() {
    let (root, book) = fixture();
    let sessions =
        EditorialSessions::new(root.path().into(), Arc::new(ChapterGenerationLocks::new()));
    let opened = api::open(&sessions, book.to_str().unwrap()).unwrap();
    let edited = api::apply(
        &sessions,
        api::EditorRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
            action: api::EditorAction::Edit {
                chapter_id: opened.chapters[0].id,
                text: "Durable pending 🦇\r\n".into(),
            },
        },
    )
    .unwrap();
    assert!(sessions.retire_if_unowned().is_err());
    let preserved = api::open(&sessions, book.to_str().unwrap()).unwrap();
    assert_eq!(preserved.revision, edited.revision);
    assert_eq!(preserved.chapters[0].text, "Durable pending 🦇\r\n");
    assert!(preserved.chapters[0].acceptances.is_empty());
    assert_eq!(fs::read_to_string(book).unwrap(), "");
}

#[test]
fn retired_empty_owner_refuses_late_opens_without_creating_editorial_files() {
    let (root, book) = fixture();
    let sessions =
        EditorialSessions::new(root.path().into(), Arc::new(ChapterGenerationLocks::new()));
    sessions.retire_if_unowned().unwrap();
    assert!(api::open(&sessions, book.to_str().unwrap()).is_err());
    assert!(
        !book
            .parent()
            .unwrap()
            .join(".iriebook/translation/chapters.json")
            .exists()
    );
}

#[tokio::test]
async fn even_an_empty_owner_cannot_retire_during_an_in_flight_git_save() {
    use iriebook_ui_common::{
        editorial_git::{self, EditorGitRequest, EditorialRepositorySave},
        git_operations::GitOperationOutcome,
    };
    struct PendingPublisher;
    impl EditorialRepositorySave for PendingPublisher {
        async fn save(&self, _: &std::path::Path, _: &str) -> Result<GitOperationOutcome, String> {
            std::future::pending().await
        }
    }
    let (root, _) = fixture();
    let sessions =
        EditorialSessions::new(root.path().into(), Arc::new(ChapterGenerationLocks::new()));
    let mut saving = Box::pin(editorial_git::save(
        &sessions,
        EditorGitRequest {
            workspace_path: root.path().to_string_lossy().into(),
            message: "Save".into(),
            editors: vec![],
        },
        &PendingPublisher,
    ));
    // Poll once deterministically: pending publication means the owner is reserved.
    assert!(
        std::future::poll_fn(|cx| std::task::Poll::Ready(saving.as_mut().poll(cx).is_pending()))
            .await
    );
    assert!(sessions.retire_if_unowned().is_err());
    drop(saving);
    sessions.retire_if_unowned().unwrap();
}

#[test]
fn open_racing_retirement_cannot_attach_to_a_successfully_retired_owner() {
    for _ in 0..12 {
        let (root, book) = fixture();
        let sessions =
            EditorialSessions::new(root.path().into(), Arc::new(ChapterGenerationLocks::new()));
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            let opening = scope.spawn(|| {
                barrier.wait();
                api::open(&sessions, book.to_str().unwrap())
            });
            barrier.wait();
            let retired = sessions.retire_if_unowned();
            let opened = opening.join().unwrap();
            assert_ne!(retired.is_ok(), opened.is_ok());
        });
    }
}
