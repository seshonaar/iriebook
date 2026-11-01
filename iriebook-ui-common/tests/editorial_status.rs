use iriebook::{
    resource_access::translation_store::TranslationStore, utilities::translation::EditionManifest,
};
use iriebook_ui_common::{
    AppState, editorial_commands as api,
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
fn switch(from: &Path, to: &Path) -> EditorLibrarySwitchRequest {
    EditorLibrarySwitchRequest {
        workspace_path: from.to_string_lossy().into(),
        destination: to.to_string_lossy().into(),
        editors: vec![],
    }
}

#[test]
fn lost_switch_reply_can_be_inspected_and_ui_reattachment_is_read_only_and_generation_pinned() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let book = book(b.path());
    let libraries = EditorialLibraries::default();
    libraries
        .initialize(a.path().into(), AppState::new)
        .unwrap();
    let old = libraries.inspect_status().unwrap();
    libraries
        .switch(switch(a.path(), b.path()), AppState::new)
        .unwrap(); // reply lost
    assert!(libraries.confirm_status(old).is_err());
    let status = libraries.inspect_status().unwrap();
    assert_eq!(Path::new(&status.library_path), b.path());
    let owner = libraries.get().unwrap();
    let result = libraries.confirm_status(status).unwrap();
    assert!(result.books.iter().any(|item| item.path.as_path() == book));
    assert!(Arc::ptr_eq(&owner, &libraries.get().unwrap()));
    assert_eq!(fs::read_to_string(book).unwrap(), "");
}

#[test]
fn status_confirmation_rejects_a_switch_away_and_back_even_to_the_same_path() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let libraries = EditorialLibraries::default();
    libraries
        .initialize(a.path().into(), AppState::new)
        .unwrap();
    let old = libraries.inspect_status().unwrap();
    libraries
        .switch(switch(a.path(), b.path()), AppState::new)
        .unwrap();
    libraries
        .switch(switch(b.path(), a.path()), AppState::new)
        .unwrap();
    assert!(libraries.confirm_status(old).is_err());
    assert!(
        libraries
            .confirm_status(libraries.inspect_status().unwrap())
            .is_ok()
    );
}

#[test]
fn equivalent_displayed_library_alias_preserves_catalog_paths_and_widget_registration_identity() {
    let root = tempfile::tempdir().unwrap();
    let actual = root.path().join("actual");
    let alias = actual.join(".");
    book(&actual);
    let libraries = EditorialLibraries::default();
    libraries.initialize(alias.clone(), AppState::new).unwrap();
    let status = libraries.inspect_status().unwrap();
    assert_eq!(Path::new(&status.library_path), actual);
    let result = libraries
        .confirm_presentation(status, Some(&alias))
        .unwrap();
    assert_eq!(Path::new(&result.presentation_path), alias);
    assert!(!result.books.is_empty());
    assert!(
        result
            .books
            .iter()
            .all(|item| item.path.as_path().starts_with(&alias))
    );
}

#[test]
fn lost_save_acknowledgment_requires_reviewed_revision_and_preserves_owned_checkpoint() {
    let root = tempfile::tempdir().unwrap();
    let path = book(root.path());
    let state = AppState::new(root.path().into());
    let sessions = state.editorial_sessions();
    let opened = api::open(&sessions, path.to_str().unwrap()).unwrap();
    let saved = api::settle(
        &sessions,
        api::EditorWriteRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
            edit: Some(api::EditorChapterInput {
                id: opened.chapters[0].id,
                text: "Acknowledgment lost".into(),
            }),
            intent: api::EditorWriteIntent::Accept {
                chapter_id: opened.chapters[0].id,
            },
        },
    )
    .unwrap()
    .workspace;
    let status = api::inspect_status(&sessions, opened.edition_id).unwrap();
    assert_eq!(status.workspace.revision, saved.revision);
    assert_eq!(status.workspace.checkpoint_id, opened.checkpoint_id);
    assert!(!status.requires_resume && !status.recovery_required);
    assert!(
        api::confirm_status(
            &sessions,
            api::EditorStatusConfirmation {
                edition_id: opened.edition_id,
                checkpoint_id: opened.checkpoint_id,
                expected_revision: opened.revision
            }
        )
        .is_err()
    );
    let confirmed = api::confirm_status(
        &sessions,
        api::EditorStatusConfirmation {
            edition_id: opened.edition_id,
            checkpoint_id: status.workspace.checkpoint_id,
            expected_revision: status.workspace.revision,
        },
    )
    .unwrap()
    .workspace;
    assert_eq!(confirmed.revision, saved.revision);
    assert_eq!(
        confirmed.chapters[0].acceptances,
        saved.chapters[0].acceptances
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "Acknowledgment lost");
}

#[test]
fn status_confirmation_refuses_checkpoint_substitution_and_newer_unreviewed_revision() {
    let root = tempfile::tempdir().unwrap();
    let path = book(root.path());
    let state = AppState::new(root.path().into());
    let sessions = state.editorial_sessions();
    let opened = api::open(&sessions, path.to_str().unwrap()).unwrap();
    let inspected = api::inspect_status(&sessions, opened.edition_id).unwrap();
    api::apply(
        &sessions,
        api::EditorRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
            action: api::EditorAction::Edit {
                chapter_id: opened.chapters[0].id,
                text: "Later edit".into(),
            },
        },
    )
    .unwrap();
    assert!(
        api::confirm_status(
            &sessions,
            api::EditorStatusConfirmation {
                edition_id: opened.edition_id,
                checkpoint_id: inspected.workspace.checkpoint_id,
                expected_revision: inspected.workspace.revision
            }
        )
        .is_err()
    );
    let current = api::inspect_status(&sessions, opened.edition_id).unwrap();
    assert!(
        api::confirm_status(
            &sessions,
            api::EditorStatusConfirmation {
                edition_id: opened.edition_id,
                checkpoint_id: iriebook::utilities::editorial_drafts::EditorialToken::new_v4(),
                expected_revision: current.workspace.revision
            }
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "");
}

#[test]
fn lost_switch_editor_ack_is_reviewed_after_return_without_reopening_or_saving() {
    use iriebook_ui_common::editorial_git::EditorGitInput;
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let path = book(a.path());
    let libraries = EditorialLibraries::default();
    libraries
        .initialize(a.path().into(), AppState::new)
        .unwrap();
    let owner = libraries.get().unwrap();
    let sessions = owner.editorial_sessions();
    let opened = api::open(&sessions, path.to_str().unwrap()).unwrap();
    let mut request = switch(a.path(), b.path());
    request.editors = vec![EditorGitInput {
        edition_id: opened.edition_id,
        expected_revision: opened.revision,
        edit: Some(api::EditorChapterInput {
            id: opened.chapters[0].id,
            text: "Lost switch acknowledgment".into(),
        }),
    }];
    libraries.switch(request, AppState::new).unwrap(); // no widget acknowledgment
    libraries
        .confirm_status(libraries.inspect_status().unwrap())
        .unwrap();
    assert!(
        api::inspect_status(&sessions, opened.edition_id).is_err(),
        "Detached owners stay suspended"
    );
    libraries
        .switch(switch(b.path(), a.path()), AppState::new)
        .unwrap();
    assert!(Arc::ptr_eq(&owner, &libraries.get().unwrap()));
    let observed = api::inspect_status(&sessions, opened.edition_id).unwrap();
    assert!(observed.workspace.requires_reconnect);
    assert_ne!(observed.workspace.revision, opened.revision);
    let manifest = path
        .parent()
        .unwrap()
        .join(".iriebook/translation/chapters.json");
    let before = fs::read(&manifest).unwrap();
    let confirmed = api::confirm_status(
        &sessions,
        api::EditorStatusConfirmation {
            edition_id: opened.edition_id,
            checkpoint_id: opened.checkpoint_id,
            expected_revision: observed.workspace.revision,
        },
    )
    .unwrap();
    assert!(!confirmed.workspace.requires_reconnect);
    assert_eq!(confirmed.workspace.checkpoint_id, opened.checkpoint_id);
    assert_eq!(
        confirmed.workspace.chapters[0].text,
        "Lost switch acknowledgment"
    );
    assert_eq!(fs::read(&manifest).unwrap(), before);
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        "Lost switch acknowledgment"
    );
}

#[test]
fn confirming_observed_status_does_not_bypass_publication_recovery_or_checkpoint_continuation() {
    use iriebook::{
        engines::translation::editorial_state::plan_chapter_edits,
        managers::editorial_manager::EditorialManager,
        utilities::editorial_drafts::{ChapterEdit, EditorialToken},
    };
    let root = tempfile::tempdir().unwrap();
    let path = book(root.path());
    let state = AppState::new(root.path().into());
    let sessions = state.editorial_sessions();
    let opened = api::open(&sessions, path.to_str().unwrap()).unwrap();
    let captured = sessions.open(path.parent().unwrap()).unwrap();
    let (next, snapshots) = plan_chapter_edits(
        &captured.checkpoint.baseline,
        &[ChapterEdit {
            id: opened.chapters[0].id,
            text: "Intent".into(),
        }],
        EditorialToken::new_v4(),
    )
    .unwrap();
    EditorialManager::default()
        .prepare_save(
            path.parent().unwrap(),
            Some(&captured.checkpoint.baseline),
            &next,
            &snapshots,
        )
        .unwrap();
    let observed = api::inspect_status(&sessions, opened.edition_id).unwrap();
    assert!(observed.recovery_required);
    let confirmed = api::confirm_status(
        &sessions,
        api::EditorStatusConfirmation {
            edition_id: opened.edition_id,
            checkpoint_id: opened.checkpoint_id,
            expected_revision: observed.workspace.revision,
        },
    )
    .unwrap();
    assert!(confirmed.recovery_required);
    assert_eq!(fs::read_to_string(&path).unwrap(), "");
    api::live_recovery(
        &sessions,
        api::EditorLiveRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
            action: api::EditorLiveAction::Recover,
        },
    )
    .unwrap();
    let observed = api::inspect_status(&sessions, opened.edition_id).unwrap();
    assert!(observed.requires_resume);
    let confirmed = api::confirm_status(
        &sessions,
        api::EditorStatusConfirmation {
            edition_id: opened.edition_id,
            checkpoint_id: opened.checkpoint_id,
            expected_revision: observed.workspace.revision,
        },
    )
    .unwrap();
    assert!(confirmed.requires_resume);
    assert!(
        api::settle(
            &sessions,
            api::EditorWriteRequest {
                edition_id: opened.edition_id,
                expected_revision: opened.revision,
                edit: None,
                intent: api::EditorWriteIntent::Save
            }
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "Intent");
}
