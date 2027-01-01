use iriebook::{
    resource_access::translation_store::TranslationStore, utilities::translation::EditionManifest,
};
use iriebook_ui_common::{
    AppState, editorial_commands as api,
    editorial_git::EditorGitInput,
    editorial_libraries::{EditorLibrarySwitchRequest, EditorialLibraries},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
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

fn request(
    from: &Path,
    to: &Path,
    view: &api::EditorWorkspace,
    text: &str,
) -> EditorLibrarySwitchRequest {
    EditorLibrarySwitchRequest {
        workspace_path: from.to_string_lossy().into(),
        destination: to.to_string_lossy().into(),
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

#[test]
fn switching_settles_exact_input_and_returning_retains_owner_and_checkpoint() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let path = book(first.path());
    let libraries = EditorialLibraries::default();
    libraries
        .initialize(first.path().into(), AppState::new)
        .unwrap();
    let owner = libraries.get().unwrap();
    let opened = api::open(&owner.editorial_sessions(), path.to_str().unwrap()).unwrap();
    let result = libraries
        .switch(
            request(first.path(), second.path(), &opened, "Exact 🦇\r\n"),
            AppState::new,
        )
        .unwrap();
    assert!(result.error.is_none());
    let ack = &result.settlements[0].settlement.as_ref().unwrap().workspace;
    assert_eq!(fs::read_to_string(&path).unwrap(), "Exact 🦇\r\n");
    assert!(
        api::open(&owner.editorial_sessions(), path.to_str().unwrap()).is_err(),
        "Detached owner is suspended"
    );
    assert!(
        libraries.for_library(first.path()).is_err(),
        "Wrong-library IPC is refused"
    );
    let back = libraries
        .switch(
            EditorLibrarySwitchRequest {
                workspace_path: second.path().to_string_lossy().into(),
                destination: first.path().to_string_lossy().into(),
                editors: vec![],
            },
            AppState::new,
        )
        .unwrap();
    assert!(back.error.is_none());
    assert!(Arc::ptr_eq(&owner, &libraries.get().unwrap()));
    let detached_view = api::open(&owner.editorial_sessions(), path.to_str().unwrap()).unwrap();
    assert!(detached_view.requires_reconnect);
    assert!(
        api::settle(
            &owner.editorial_sessions(),
            api::EditorWriteRequest {
                edition_id: opened.edition_id,
                expected_revision: ack.revision,
                edit: None,
                intent: api::EditorWriteIntent::Save,
            }
        )
        .is_err(),
        "Server requires reconnect, not only the widget"
    );
    let reconnected = owner
        .editorial_sessions()
        .reconnect(opened.edition_id, ack.revision)
        .unwrap();
    assert_eq!(reconnected.checkpoint.id, ack.checkpoint_id);
    assert_eq!(reconnected.checkpoint.revision, ack.revision);
    assert_eq!(reconnected.chapters[0].text, "Exact 🦇\r\n");
    assert!(
        owner
            .editorial_sessions()
            .reconnect(opened.edition_id, opened.revision)
            .is_err()
    );
}

#[test]
fn partial_settlement_returns_both_outcomes_and_never_changes_active_library() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let path = book(first.path());
    let sibling = book(&first.path().join("additional"));
    let libraries = EditorialLibraries::default();
    libraries
        .initialize(first.path().into(), AppState::new)
        .unwrap();
    let owner = libraries.get().unwrap();
    let view = api::open(&owner.editorial_sessions(), path.to_str().unwrap()).unwrap();
    let other = api::open(&owner.editorial_sessions(), sibling.to_str().unwrap()).unwrap();
    fs::write(&sibling, "External sibling").unwrap();
    let mut batch = request(first.path(), second.path(), &view, "Saved first");
    batch
        .editors
        .extend(request(first.path(), second.path(), &other, "Pending sibling").editors);
    let result = libraries.switch(batch, AppState::new).unwrap();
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
    assert_eq!(fs::read_to_string(path).unwrap(), "Saved first");
    assert_eq!(fs::read_to_string(sibling).unwrap(), "External sibling");
    assert!(Arc::ptr_eq(&owner, &libraries.get().unwrap()));
}

#[tokio::test]
async fn in_flight_git_ownership_refuses_switch_without_detaching_or_editing() {
    use iriebook_ui_common::{
        editorial_git::{self, EditorGitRequest, EditorialRepositorySave},
        git_operations::GitOperationOutcome,
    };
    struct PendingPublisher;
    impl EditorialRepositorySave for PendingPublisher {
        async fn save(&self, _: &Path, _: &str) -> Result<GitOperationOutcome, String> {
            std::future::pending().await
        }
    }
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let libraries = EditorialLibraries::default();
    libraries
        .initialize(first.path().into(), AppState::new)
        .unwrap();
    let owner = libraries.get().unwrap();
    let sessions = owner.editorial_sessions();
    let mut saving = Box::pin(editorial_git::save(
        &sessions,
        EditorGitRequest {
            workspace_path: first.path().to_string_lossy().into(),
            message: "Git".into(),
            editors: vec![],
        },
        &PendingPublisher,
    ));
    assert!(
        std::future::poll_fn(|cx| std::task::Poll::Ready(saving.as_mut().poll(cx).is_pending()))
            .await
    );
    assert!(
        libraries
            .switch(
                EditorLibrarySwitchRequest {
                    workspace_path: first.path().to_string_lossy().into(),
                    destination: second.path().to_string_lossy().into(),
                    editors: vec![]
                },
                AppState::new
            )
            .is_err()
    );
    assert!(Arc::ptr_eq(&owner, &libraries.get().unwrap()));
    drop(saving);
    libraries
        .switch(
            EditorLibrarySwitchRequest {
                workspace_path: first.path().to_string_lossy().into(),
                destination: second.path().to_string_lossy().into(),
                editors: vec![],
            },
            AppState::new,
        )
        .unwrap();
    assert!(libraries.for_library(second.path()).is_ok());
}

#[test]
fn failed_publication_keeps_owner_and_returns_advanced_checkpoint_without_switching() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let path = book(first.path());
    let libraries = EditorialLibraries::default();
    libraries
        .initialize(first.path().into(), AppState::new)
        .unwrap();
    let owner = libraries.get().unwrap();
    let opened = api::open(&owner.editorial_sessions(), path.to_str().unwrap()).unwrap();
    fs::write(&path, "Competing external wording").unwrap();
    let result = libraries
        .switch(
            request(first.path(), second.path(), &opened, "Durable pending"),
            AppState::new,
        )
        .unwrap();
    assert!(result.error.is_some());
    let ack = &result.settlements[0].settlement.as_ref().unwrap().workspace;
    assert_ne!(ack.revision, opened.revision);
    assert_eq!(ack.chapters[0].text, "Durable pending");
    assert!(Arc::ptr_eq(&owner, &libraries.get().unwrap()));
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        "Competing external wording"
    );
    assert!(
        owner
            .editorial_sessions()
            .reconnect(opened.edition_id, ack.revision)
            .is_ok()
    );
}

#[test]
fn wrong_library_missing_editor_or_invalid_destination_is_refused_before_editing() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let path = book(first.path());
    let libraries = EditorialLibraries::default();
    libraries
        .initialize(first.path().into(), AppState::new)
        .unwrap();
    let owner = libraries.get().unwrap();
    let view = api::open(&owner.editorial_sessions(), path.to_str().unwrap()).unwrap();
    let mut missing = request(first.path(), second.path(), &view, "Must not write");
    missing.editors.clear();
    assert!(libraries.switch(missing, AppState::new).is_err());
    assert!(
        libraries
            .switch(
                request(second.path(), first.path(), &view, "Must not write"),
                AppState::new
            )
            .is_err()
    );
    assert!(
        libraries
            .switch(
                request(
                    first.path(),
                    &second.path().join("absent"),
                    &view,
                    "Must not write"
                ),
                AppState::new
            )
            .is_err()
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "");
    assert!(Arc::ptr_eq(&owner, &libraries.get().unwrap()));
}

#[test]
fn legacy_initialization_cannot_replace_live_owners_or_reconnect_cached_libraries() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let path = book(first.path());
    let libraries = EditorialLibraries::default();
    libraries
        .initialize(first.path().into(), AppState::new)
        .unwrap();
    let owner = libraries.get().unwrap();
    let view = api::open(&owner.editorial_sessions(), path.to_str().unwrap()).unwrap();
    assert!(
        libraries
            .initialize(second.path().into(), AppState::new)
            .is_err()
    );
    libraries
        .switch(
            request(first.path(), second.path(), &view, "Saved"),
            AppState::new,
        )
        .unwrap();
    assert!(
        libraries
            .initialize(first.path().into(), AppState::new)
            .is_err()
    );
    assert!(api::open(&owner.editorial_sessions(), path.to_str().unwrap()).is_err());
}

#[test]
fn reconnect_preserves_acceptance_and_captured_source_until_explicit_refresh() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let path = book(first.path());
    let libraries = EditorialLibraries::default();
    libraries
        .initialize(first.path().into(), AppState::new)
        .unwrap();
    let owner = libraries.get().unwrap();
    let opened = api::open(&owner.editorial_sessions(), path.to_str().unwrap()).unwrap();
    let accepted = api::settle(
        &owner.editorial_sessions(),
        api::EditorWriteRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
            edit: Some(api::EditorChapterInput {
                id: opened.chapters[0].id,
                text: "Accepted wording".into(),
            }),
            intent: api::EditorWriteIntent::Accept {
                chapter_id: opened.chapters[0].id,
            },
        },
    )
    .unwrap()
    .workspace;
    assert_eq!(accepted.chapters[0].acceptances.len(), 1);
    let result = libraries
        .switch(
            request(first.path(), second.path(), &accepted, "Accepted wording"),
            AppState::new,
        )
        .unwrap();
    let ack = &result.settlements[0].settlement.as_ref().unwrap().workspace;
    assert_eq!(
        ack.chapters[0].acceptances,
        accepted.chapters[0].acceptances
    );
    fs::write(
        first.path().join("novel/source.md"),
        "## One\nExternal source change\n",
    )
    .unwrap();
    libraries
        .switch(
            EditorLibrarySwitchRequest {
                workspace_path: second.path().to_string_lossy().into(),
                destination: first.path().to_string_lossy().into(),
                editors: vec![],
            },
            AppState::new,
        )
        .unwrap();
    let reconnected = api::reconnect(
        &owner.editorial_sessions(),
        api::EditorReconnectRequest {
            edition_id: accepted.edition_id,
            expected_revision: ack.revision,
        },
    )
    .unwrap();
    assert_eq!(reconnected.chapters[0].source, accepted.chapters[0].source);
    assert_eq!(
        reconnected.chapters[0].acceptances,
        accepted.chapters[0].acceptances
    );
    assert_eq!(
        reconnected.source_matches_at_last_refresh,
        accepted.source_matches_at_last_refresh
    );
    let refreshed = api::settle(
        &owner.editorial_sessions(),
        api::EditorWriteRequest {
            edition_id: accepted.edition_id,
            expected_revision: reconnected.revision,
            edit: None,
            intent: api::EditorWriteIntent::Refresh,
        },
    )
    .unwrap();
    assert!(refreshed.workspace.review.unwrap().source_changed);
}
