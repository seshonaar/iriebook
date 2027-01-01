use iriebook::managers::generation_locks::ChapterGenerationLocks;
use iriebook::{
    engines::translation::editorial_state::plan_chapter_edits,
    managers::editorial_manager::EditorialManager,
    resource_access::translation_store::TranslationStore,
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
    book: PathBuf,
    sessions: EditorialSessions,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("novel/source.md");
        let book = root.path().join("novel/translations/en/manuscript.md");
        fs::create_dir_all(book.parent().unwrap()).unwrap();
        fs::write(&source, "## One\nOriginal\n").unwrap();
        fs::write(&book, "").unwrap();
        let id = TranslationStore::initialize_source(&source).unwrap();
        TranslationStore::create_edition(
            book.parent().unwrap(),
            &EditionManifest::new(id.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        let sessions =
            EditorialSessions::new(root.path().into(), Arc::new(ChapterGenerationLocks::new()));
        Self {
            root,
            book,
            sessions,
        }
    }
    fn opened(&self) -> api::EditorWorkspace {
        api::open(&self.sessions, self.book.to_str().unwrap()).unwrap()
    }
    fn interrupt(&self) {
        let captured = self.sessions.open(self.book.parent().unwrap()).unwrap();
        let edits = vec![ChapterEdit {
            id: captured.chapters[0].id,
            text: "Recorded intent".into(),
        }];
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
    fn live(
        &self,
        view: &api::EditorWorkspace,
        action: api::EditorLiveAction,
    ) -> anyhow::Result<api::EditorOpening> {
        api::live_recovery(
            &self.sessions,
            api::EditorLiveRequest {
                edition_id: view.edition_id,
                expected_revision: view.revision,
                action,
            },
        )
    }
}

#[test]
fn live_recovery_requires_explicit_owned_checkpoint_and_never_replays_it() {
    let f = Fixture::new();
    let opened = f.opened();
    let accepted = api::settle(
        &f.sessions,
        api::EditorWriteRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
            edit: Some(api::EditorChapterInput {
                id: opened.chapters[0].id,
                text: "Accepted".into(),
            }),
            intent: api::EditorWriteIntent::Accept {
                chapter_id: opened.chapters[0].id,
            },
        },
    )
    .unwrap()
    .workspace;
    f.interrupt();
    assert!(matches!(
        f.live(&accepted, api::EditorLiveAction::Inspect).unwrap(),
        api::EditorOpening::RecoveryRequired
    ));
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "Accepted");
    let result = f.live(&accepted, api::EditorLiveAction::Recover).unwrap();
    let api::EditorOpening::ResumeRequired {
        checkpoints,
        after_recovery,
    } = result
    else {
        panic!("Recovery must require selection")
    };
    assert!(after_recovery);
    assert!(checkpoints.iter().any(|c| c.id == accepted.checkpoint_id));
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "Recorded intent");
    assert!(
        api::settle(
            &f.sessions,
            api::EditorWriteRequest {
                edition_id: accepted.edition_id,
                expected_revision: accepted.revision,
                edit: None,
                intent: api::EditorWriteIntent::Save
            }
        )
        .is_err()
    );
    assert!(
        f.live(
            &accepted,
            api::EditorLiveAction::Resume {
                checkpoint_id: EditorialToken::new_v4()
            }
        )
        .is_err()
    );
    let api::EditorOpening::Opened { workspace } = f
        .live(
            &accepted,
            api::EditorLiveAction::Resume {
                checkpoint_id: accepted.checkpoint_id,
            },
        )
        .unwrap()
    else {
        panic!("Explicit continuation")
    };
    assert_eq!(workspace.checkpoint_id, accepted.checkpoint_id);
    assert_eq!(workspace.revision, accepted.revision);
    assert_eq!(workspace.chapters[0].text, "Accepted");
    assert_eq!(
        workspace.chapters[0].acceptances,
        accepted.chapters[0].acceptances
    );
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "Recorded intent");
    let refreshed = api::settle(
        &f.sessions,
        api::EditorWriteRequest {
            edition_id: workspace.edition_id,
            expected_revision: workspace.revision,
            edit: Some(api::EditorChapterInput {
                id: workspace.chapters[0].id,
                text: "Newer local wording after recovery".into(),
            }),
            intent: api::EditorWriteIntent::Refresh,
        },
    )
    .unwrap();
    assert!(refreshed.operation_error.is_none());
    let reviewed = refreshed.workspace;
    let review = reviewed.review.as_ref().unwrap();
    assert_eq!(review.external_translation, "Recorded intent");
    assert_eq!(
        reviewed.chapters[0].text,
        "Newer local wording after recovery"
    );
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "Recorded intent");
    // Refresh captures competing evidence; it does not silently adopt a baseline.
    let refused = api::settle(
        &f.sessions,
        api::EditorWriteRequest {
            edition_id: reviewed.edition_id,
            expected_revision: reviewed.revision,
            edit: None,
            intent: api::EditorWriteIntent::Save,
        },
    )
    .unwrap();
    assert!(refused.operation_error.is_some());
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "Recorded intent");
    let resolved = api::apply(
        &f.sessions,
        api::EditorRequest {
            edition_id: reviewed.edition_id,
            expected_revision: refused.workspace.revision,
            action: api::EditorAction::Resolve {
                review_id: review.id,
                chapters: vec![api::EditorChapterInput {
                    id: reviewed.chapters[0].id,
                    text: reviewed.chapters[0].text.clone(),
                }],
            },
        },
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(&f.book).unwrap(),
        "Newer local wording after recovery"
    );
    assert_eq!(resolved.checkpoint_id, accepted.checkpoint_id);
    assert!(resolved.review.is_none());
    assert_eq!(
        resolved.chapters[0].acceptances,
        accepted.chapters[0].acceptances
    );
    let saved = api::settle(
        &f.sessions,
        api::EditorWriteRequest {
            edition_id: resolved.edition_id,
            expected_revision: resolved.revision,
            edit: None,
            intent: api::EditorWriteIntent::Save,
        },
    )
    .unwrap();
    assert!(saved.operation_error.is_none());
}

#[test]
fn stale_live_actions_cannot_recover_or_replace_owned_work() {
    let f = Fixture::new();
    let opened = f.opened();
    let edited = api::apply(
        &f.sessions,
        api::EditorRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
            action: api::EditorAction::Edit {
                chapter_id: opened.chapters[0].id,
                text: "Pending".into(),
            },
        },
    )
    .unwrap();
    f.interrupt();
    assert!(f.live(&opened, api::EditorLiveAction::Recover).is_err());
    assert!(
        f.book
            .parent()
            .unwrap()
            .join(".iriebook/translation/pending-editorial.json")
            .exists()
    );
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "");
    assert!(matches!(
        f.live(&edited, api::EditorLiveAction::Inspect).unwrap(),
        api::EditorOpening::RecoveryRequired
    ));
    assert!(f.root.path().exists());
}

#[test]
fn failed_recovery_preserves_evidence_and_requires_explicit_retry_and_continuation() {
    let f = Fixture::new();
    let opened = f.opened();
    f.interrupt();
    fs::write(&f.book, "Competing external text").unwrap();
    assert!(f.live(&opened, api::EditorLiveAction::Recover).is_err());
    assert_eq!(
        fs::read_to_string(&f.book).unwrap(),
        "Competing external text"
    );
    assert!(
        f.book
            .parent()
            .unwrap()
            .join(".iriebook/translation/pending-editorial.json")
            .exists()
    );
    assert!(
        f.live(
            &opened,
            api::EditorLiveAction::Resume {
                checkpoint_id: opened.checkpoint_id
            }
        )
        .is_err()
    );
    assert!(
        api::apply(
            &f.sessions,
            api::EditorRequest {
                edition_id: opened.edition_id,
                expected_revision: opened.revision,
                action: api::EditorAction::Edit {
                    chapter_id: opened.chapters[0].id,
                    text: "Must not replace".into()
                }
            }
        )
        .is_err()
    );
    fs::write(&f.book, "").unwrap();
    f.live(&opened, api::EditorLiveAction::Recover).unwrap();
    // A lost recovery reply can be reconciled by explicit inspection. It neither
    // recovers again nor resumes implicitly.
    assert!(matches!(
        f.live(&opened, api::EditorLiveAction::Inspect).unwrap(),
        api::EditorOpening::ResumeRequired {
            after_recovery: true,
            ..
        }
    ));
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "Recorded intent");
}

#[test]
fn idle_inspection_is_read_only_and_does_not_observe_new_source() {
    let f = Fixture::new();
    let opened = f.opened();
    fs::write(
        f.root.path().join("novel/source.md"),
        "## One\nChanged source\n",
    )
    .unwrap();
    let api::EditorOpening::Opened { workspace } =
        f.live(&opened, api::EditorLiveAction::Inspect).unwrap()
    else {
        panic!("Idle owner")
    };
    assert_eq!(workspace.revision, opened.revision);
    assert_eq!(workspace.checkpoint_id, opened.checkpoint_id);
    assert_eq!(workspace.chapters[0].source, opened.chapters[0].source);
    assert_eq!(
        workspace.source_matches_at_last_refresh,
        opened.source_matches_at_last_refresh
    );
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "");
}

#[tokio::test]
async fn live_recovery_cannot_cross_an_in_flight_settlement_reservation() {
    use iriebook_ui_common::{
        editorial_git::{self, EditorGitInput, EditorGitRequest, EditorialRepositorySave},
        git_operations::GitOperationOutcome,
    };
    struct Pending;
    impl EditorialRepositorySave for Pending {
        async fn save(&self, _: &std::path::Path, _: &str) -> Result<GitOperationOutcome, String> {
            std::future::pending().await
        }
    }
    let f = Fixture::new();
    let opened = f.opened();
    let mut saving = Box::pin(editorial_git::save(
        &f.sessions,
        EditorGitRequest {
            workspace_path: f.root.path().to_string_lossy().into(),
            message: "Save".into(),
            editors: vec![EditorGitInput {
                edition_id: opened.edition_id,
                expected_revision: opened.revision,
                edit: None,
            }],
        },
        &Pending,
    ));
    assert!(
        std::future::poll_fn(|cx| std::task::Poll::Ready(saving.as_mut().poll(cx).is_pending()))
            .await
    );
    assert!(f.live(&opened, api::EditorLiveAction::Inspect).is_err());
    drop(saving);
    let settled = f.opened();
    assert!(f.live(&settled, api::EditorLiveAction::Inspect).is_ok());
}

#[test]
fn continuation_refuses_an_externally_advanced_checkpoint_without_adopting_it() {
    let f = Fixture::new();
    let opened = f.opened();
    let captured = f.sessions.open(f.book.parent().unwrap()).unwrap();
    f.interrupt();
    f.live(&opened, api::EditorLiveAction::Recover).unwrap();
    let external = iriebook::managers::editorial_drafts::EditorialDraftManager::default()
        .edit(
            f.book.parent().unwrap(),
            &captured.checkpoint,
            opened.chapters[0].id,
            "Other process wording",
        )
        .unwrap();
    assert_ne!(external.revision, opened.revision);
    assert!(
        f.live(
            &opened,
            api::EditorLiveAction::Resume {
                checkpoint_id: opened.checkpoint_id
            }
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "Recorded intent");
    assert!(matches!(
        f.live(&opened, api::EditorLiveAction::Inspect).unwrap(),
        api::EditorOpening::ResumeRequired { .. }
    ));
}
