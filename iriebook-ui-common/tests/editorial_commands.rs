use iriebook::managers::generation_locks::ChapterGenerationLocks;
use iriebook::{
    resource_access::translation_store::TranslationStore, utilities::translation::EditionManifest,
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
        let source = root.path().join("novel/original.md");
        let book = root.path().join("novel/translations/edition/manuscript.md");
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        fs::create_dir_all(book.parent().unwrap()).unwrap();
        fs::write(&source, "## One\r\nSource 🦇\r\n\r\n## Two\nOther\n").unwrap();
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
}

fn request(view: &api::EditorWorkspace, action: api::EditorAction) -> api::EditorRequest {
    api::EditorRequest {
        edition_id: view.edition_id,
        expected_revision: view.revision,
        action,
    }
}

#[test]
fn typed_editor_contract_preserves_input_and_separates_checkpoint_saved_and_accepted() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = api::open(&sessions, f.path()).unwrap();
    assert_eq!(opened.chapters[0].source, "## One\r\nSource 🦇\r\n\r\n");
    assert!(opened.chapters[0].saved);
    assert!(!opened.chapters[0].accepted);
    let id = opened.chapters[0].id;
    let edited = api::apply(
        &sessions,
        request(
            &opened,
            api::EditorAction::Edit {
                chapter_id: id,
                text: "Wording é 🦇\r\n".into(),
            },
        ),
    )
    .unwrap();
    assert!(!edited.chapters[0].saved);
    assert!(edited.dirty);
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "");
    assert!(api::apply(&sessions, request(&opened, api::EditorAction::Flush)).is_err());
    let saved = api::apply(&sessions, request(&edited, api::EditorAction::Flush)).unwrap();
    assert!(saved.chapters[0].saved);
    assert!(!saved.chapters[0].accepted);
    let accepted = api::apply(
        &sessions,
        request(&saved, api::EditorAction::Accept { chapter_id: id }),
    )
    .unwrap();
    assert!(accepted.chapters[0].accepted);
    assert_eq!(accepted.chapters[0].acceptances.len(), 1);
    let changed = api::apply(
        &sessions,
        request(
            &accepted,
            api::EditorAction::Edit {
                chapter_id: id,
                text: "New pending".into(),
            },
        ),
    )
    .unwrap();
    assert!(!changed.chapters[0].accepted);
    assert!(changed.chapters[0].edited_since_acceptance);
    assert_eq!(
        changed.chapters[0].acceptances,
        accepted.chapters[0].acceptances
    );
    let wire = serde_json::to_value(&changed).unwrap();
    assert!(wire["edition_id"].is_string());
    assert!(wire["chapters"][0]["id"].is_string());
    assert_eq!(wire["chapters"][0]["text"], "New pending");
    assert!(
        !serde_json::to_string(&wire)
            .unwrap()
            .contains(f.root.path().to_str().unwrap())
    );
}

#[test]
fn restart_requires_explicit_dirty_checkpoint_and_clean_work_opens_normally() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = api::open(&sessions, f.path()).unwrap();
    let edited = api::apply(
        &sessions,
        request(
            &opened,
            api::EditorAction::Edit {
                chapter_id: opened.chapters[0].id,
                text: "Pending".into(),
            },
        ),
    )
    .unwrap();
    drop(sessions);
    let restarted = f.sessions();
    assert!(api::open(&restarted, f.path()).is_err());
    let checkpoints = api::checkpoints(&restarted, f.path()).unwrap();
    assert!(
        checkpoints
            .iter()
            .any(|c| c.id == edited.checkpoint_id && c.dirty)
    );
    let resumed = api::resume(&restarted, f.path(), &edited.checkpoint_id.to_string()).unwrap();
    assert_eq!(resumed.chapters[0].text, "Pending");
    api::apply(&restarted, request(&resumed, api::EditorAction::Flush)).unwrap();
    assert_eq!(
        api::open(&f.sessions(), f.path()).unwrap().chapters[0].text,
        "Pending"
    );
}

#[test]
fn refresh_exposes_competing_text_without_reloading_a_cached_session() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = api::open(&sessions, f.path()).unwrap();
    fs::write(&f.book, "External translation\r\n").unwrap();
    fs::write(&f.source, "## One renamed\nChanged source\n").unwrap();
    assert!(api::open(&sessions, f.path()).unwrap().review.is_none());
    let reviewed = api::apply(&sessions, request(&opened, api::EditorAction::Refresh)).unwrap();
    let review = reviewed.review.as_ref().unwrap();
    assert_eq!(review.external_translation, "External translation\r\n");
    assert_eq!(review.external_source, "## One renamed\nChanged source\n");
    assert_eq!(reviewed.source_matches_at_last_refresh, Some(false));
    assert!(review.translation_changed);
    assert_eq!(review.observed_chapters[0].id, opened.chapters[0].id);
    assert_eq!(review.observed_chapters[0].saved_text, "");
    let edits = reviewed
        .chapters
        .iter()
        .map(|c| api::EditorChapterInput {
            id: c.id,
            text: if c.id == opened.chapters[0].id {
                "Chosen local".into()
            } else {
                c.text.clone()
            },
        })
        .collect();
    let resolved = api::apply(
        &sessions,
        request(
            &reviewed,
            api::EditorAction::Resolve {
                review_id: review.id,
                chapters: edits,
            },
        ),
    )
    .unwrap();
    assert!(resolved.review.is_none());
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "Chosen local");
    assert!(!resolved.chapters[0].accepted);
}

fn review_request(view: &api::EditorWorkspace) -> api::EditorReviewRequest {
    api::EditorReviewRequest {
        edition_id: view.edition_id,
        expected_revision: view.revision,
        review_id: view.review.as_ref().unwrap().id,
    }
}

#[test]
fn resolution_transport_refuses_incomplete_reordered_and_stale_assignments() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = api::open(&sessions, f.path()).unwrap();
    fs::write(&f.book, "External competing wording\r\n").unwrap();
    let reviewed = api::apply(&sessions, request(&opened, api::EditorAction::Refresh)).unwrap();
    let review_id = reviewed.review.as_ref().unwrap().id;
    let edits = || {
        reviewed
            .review
            .as_ref()
            .unwrap()
            .observed_chapters
            .iter()
            .map(|c| api::EditorChapterInput {
                id: c.id,
                text: format!("Manual {:?}\r\n", c.id),
            })
            .collect::<Vec<_>>()
    };
    for chapters in [vec![], edits().into_iter().rev().collect()] {
        assert!(
            api::apply(
                &sessions,
                request(
                    &reviewed,
                    api::EditorAction::Resolve {
                        review_id,
                        chapters
                    }
                )
            )
            .is_err()
        );
        assert_eq!(
            fs::read_to_string(&f.book).unwrap(),
            "External competing wording\r\n"
        );
    }
    let changed = api::apply(
        &sessions,
        request(
            &reviewed,
            api::EditorAction::Edit {
                chapter_id: reviewed.chapters[0].id,
                text: "Newer pending wording".into(),
            },
        ),
    )
    .unwrap();
    assert!(
        api::apply(
            &sessions,
            request(
                &reviewed,
                api::EditorAction::Resolve {
                    review_id,
                    chapters: edits()
                }
            )
        )
        .is_err()
    );
    assert_eq!(
        fs::read_to_string(&f.book).unwrap(),
        "External competing wording\r\n"
    );
    let current = api::open(&sessions, f.path()).unwrap();
    assert_eq!(current.revision, changed.revision);
    assert_eq!(current.chapters[0].text, "Newer pending wording");
    assert!(current.chapters.iter().all(|c| c.acceptances.is_empty()));
}

#[test]
fn desktop_source_plan_is_read_only_and_adoption_preserves_retained_wording_and_source_facts() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = api::open(&sessions, f.path()).unwrap();
    let retained_id = opened.chapters[0].id;
    let second = opened.chapters[1].id;
    let edited = api::apply(
        &sessions,
        request(
            &opened,
            api::EditorAction::Edit {
                chapter_id: retained_id,
                text: "Retained wording 🦇\r\n".into(),
            },
        ),
    )
    .unwrap();
    let accepted = api::apply(
        &sessions,
        request(
            &edited,
            api::EditorAction::Accept {
                chapter_id: retained_id,
            },
        ),
    )
    .unwrap();
    fs::write(
        &f.source,
        "## Two renamed\nOther changed\n\n## New\nNew source\n",
    )
    .unwrap();
    let reviewed = api::apply(&sessions, request(&accepted, api::EditorAction::Refresh)).unwrap();
    let preview = api::source_preview(&sessions, review_request(&reviewed)).unwrap();
    assert_eq!(
        preview
            .sections
            .iter()
            .map(|s| s.text.as_str())
            .collect::<String>(),
        fs::read_to_string(&f.source).unwrap()
    );
    assert_eq!(preview.previous[0].pending, "Retained wording 🦇\r\n");
    let assignments = || {
        vec![
            api::EditorAssignment {
                section_index: 0,
                previous: Some(second),
            },
            api::EditorAssignment {
                section_index: 1,
                previous: None,
            },
        ]
    };
    let plan = api::source_plan(&sessions, review_request(&reviewed), assignments()).unwrap();
    assert_eq!(plan.active[0].previous, Some(second));
    assert_eq!(plan.retained, [retained_id]);
    assert!(api::open(&sessions, f.path()).unwrap().review.is_some());
    assert_eq!(
        fs::read_to_string(&f.book).unwrap(),
        "Retained wording 🦇\r\n"
    );
    let review_id = reviewed.review.as_ref().unwrap().id;
    let adopted = api::apply(
        &sessions,
        request(
            &reviewed,
            api::EditorAction::Adopt {
                review_id,
                assignments: assignments(),
            },
        ),
    )
    .unwrap();
    assert_eq!(adopted.chapters[0].id, second);
    assert_eq!(adopted.chapters[0].heading.as_deref(), Some("Two renamed"));
    assert!(adopted.chapters[0].observed_source_differs);
    assert_eq!(
        adopted.chapters[0].source,
        "## Two renamed\nOther changed\n\n"
    );
    assert!(adopted.chapters[1].text.is_empty());
    assert!(!adopted.chapters[1].accepted);
    assert!(adopted.chapters[2].retained);
    assert_eq!(adopted.chapters[2].id, retained_id);
    assert_eq!(
        adopted.chapters[2].acceptances,
        accepted.chapters[0].acceptances
    );
    assert_eq!(adopted.source_matches_at_last_refresh, Some(false));
    let new_id = adopted.chapters[1].id;
    let edited = api::apply(
        &sessions,
        request(
            &adopted,
            api::EditorAction::Edit {
                chapter_id: new_id,
                text: "New wording".into(),
            },
        ),
    )
    .unwrap();
    let accepted = api::apply(
        &sessions,
        request(&edited, api::EditorAction::Accept { chapter_id: new_id }),
    )
    .unwrap();
    assert_eq!(accepted.source_matches_at_last_refresh, Some(false));
    assert!(accepted.chapters[0].observed_source_differs);
}

#[test]
fn failed_publication_retains_checkpoint_input_and_stale_reviews_cannot_apply() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = api::open(&sessions, f.path()).unwrap();
    let edited = api::apply(
        &sessions,
        request(
            &opened,
            api::EditorAction::Edit {
                chapter_id: opened.chapters[0].id,
                text: "Pending 🦇\r\n".into(),
            },
        ),
    )
    .unwrap();
    fs::write(&f.book, "External").unwrap();
    assert!(api::apply(&sessions, request(&edited, api::EditorAction::Flush)).is_err());
    let preserved = api::open(&sessions, f.path()).unwrap();
    assert_eq!(preserved.revision, edited.revision);
    assert_eq!(preserved.chapters[0].text, "Pending 🦇\r\n");
    let reviewed = api::apply(&sessions, request(&preserved, api::EditorAction::Refresh)).unwrap();
    let stale = review_request(&reviewed);
    let changed = api::apply(
        &sessions,
        request(
            &reviewed,
            api::EditorAction::Edit {
                chapter_id: opened.chapters[0].id,
                text: "New pending".into(),
            },
        ),
    )
    .unwrap();
    assert!(api::source_preview(&sessions, stale).is_err());
    assert!(changed.review.is_none());
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "External");
}

#[test]
fn malformed_transport_requests_are_rejected_without_coercing_identity_or_indices() {
    for value in [
        serde_json::json!({"edition_id":"not-uuid", "expected_revision":"not-uuid", "action":{"type":"flush"}}),
        serde_json::json!({"section_index":-1,"previous":null}),
        serde_json::json!({"section_index":1.5,"previous":null}),
        serde_json::json!({"section_index":4294967296_u64,"previous":null}),
        serde_json::json!({"section_index":0,"previous":"unknown"}),
        serde_json::json!({"section_index":0,"previous":null,"inferred":true}),
    ] {
        if value.get("action").is_some() {
            assert!(serde_json::from_value::<api::EditorRequest>(value).is_err());
        } else {
            assert!(serde_json::from_value::<api::EditorAssignment>(value).is_err());
        }
    }
}

#[test]
fn explicit_recovery_finishes_disk_intent_without_selecting_or_replaying_a_branch() {
    use iriebook::{
        engines::translation::editorial_state::plan_chapter_edits,
        managers::editorial_manager::EditorialManager,
        utilities::editorial_drafts::{ChapterEdit, EditorialToken},
    };
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = api::open(&sessions, f.path()).unwrap();
    let edited = api::apply(
        &sessions,
        request(
            &opened,
            api::EditorAction::Edit {
                chapter_id: opened.chapters[0].id,
                text: "Pending input".into(),
            },
        ),
    )
    .unwrap();
    let captured = sessions.open(f.book.parent().unwrap()).unwrap();
    let edits = captured
        .chapters
        .iter()
        .map(|c| ChapterEdit {
            id: c.id,
            text: c.text.clone(),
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
            f.book.parent().unwrap(),
            Some(&captured.checkpoint.baseline),
            &next,
            &snapshots,
        )
        .unwrap();
    api::recover(&sessions, f.path()).unwrap();
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "Pending input");
    let still_open = api::open(&sessions, f.path()).unwrap();
    assert_eq!(still_open.revision, edited.revision);
    assert_eq!(still_open.saved_revision, edited.saved_revision);
    assert!(still_open.dirty);
    drop(sessions);
    assert!(api::open(&f.sessions(), f.path()).is_err());
    let checkpoints = api::checkpoints(&f.sessions(), f.path()).unwrap();
    assert!(
        checkpoints
            .iter()
            .any(|c| c.id == edited.checkpoint_id && c.dirty)
    );
}

#[test]
fn refresh_keeps_captured_saved_text_separate_from_a_competing_canonical_save() {
    use iriebook::managers::editorial_manager::EditorialManager;
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = api::open(&sessions, f.path()).unwrap();
    let captured = sessions.open(f.book.parent().unwrap()).unwrap();
    let other = EditorialManager::default()
        .save_chapter(
            f.book.parent().unwrap(),
            &captured.checkpoint.baseline,
            opened.chapters[0].id,
            "Saved elsewhere",
        )
        .unwrap();
    let cached = api::open(&sessions, f.path()).unwrap();
    assert_eq!(cached.chapters[0].saved_text, "");
    let refreshed = api::apply(&sessions, request(&cached, api::EditorAction::Refresh)).unwrap();
    assert_eq!(refreshed.chapters[0].saved_text, "");
    let review = refreshed.review.as_ref().unwrap();
    assert!(review.saved_state_changed);
    assert_eq!(review.observed_revision, other.state.revision);
    assert_eq!(review.observed_chapters[0].saved_text, "Saved elsewhere");
    assert_eq!(review.external_translation, "Saved elsewhere");
    let edits = review
        .observed_chapters
        .iter()
        .map(|c| api::EditorChapterInput {
            id: c.id,
            text: c.saved_text.clone(),
        })
        .collect();
    let resolved = api::apply(
        &sessions,
        request(
            &refreshed,
            api::EditorAction::Resolve {
                review_id: review.id,
                chapters: edits,
            },
        ),
    )
    .unwrap();
    assert_eq!(resolved.chapters[0].saved_text, "Saved elsewhere");
    assert!(!resolved.chapters[0].accepted);
}

#[test]
fn single_request_settlement_returns_checkpoint_even_when_publication_fails() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = api::open(&sessions, f.path()).unwrap();
    let id = opened.chapters[0].id;
    fs::write(&f.book, "External").unwrap();
    let failed = api::settle(
        &sessions,
        api::EditorWriteRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
            edit: Some(api::EditorChapterInput {
                id,
                text: "Preserved 🦇\r\n".into(),
            }),
            intent: api::EditorWriteIntent::Save,
        },
    )
    .unwrap();
    assert!(failed.operation_error.is_some());
    assert_eq!(failed.workspace.chapters[0].text, "Preserved 🦇\r\n");
    assert!(failed.workspace.dirty);
    assert_ne!(failed.workspace.revision, opened.revision);
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "External");
    let refreshed = api::settle(
        &sessions,
        api::EditorWriteRequest {
            edition_id: opened.edition_id,
            expected_revision: failed.workspace.revision,
            edit: None,
            intent: api::EditorWriteIntent::Refresh,
        },
    )
    .unwrap();
    assert!(refreshed.operation_error.is_none());
    assert_eq!(
        refreshed.workspace.review.unwrap().external_translation,
        "External"
    );
}

#[test]
fn single_request_accept_uses_latest_input_and_stale_settlement_cannot_checkpoint() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = api::open(&sessions, f.path()).unwrap();
    let id = opened.chapters[0].id;
    let accepted = api::settle(
        &sessions,
        api::EditorWriteRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
            edit: Some(api::EditorChapterInput {
                id,
                text: "Latest wording".into(),
            }),
            intent: api::EditorWriteIntent::Accept { chapter_id: id },
        },
    )
    .unwrap();
    assert!(accepted.operation_error.is_none());
    assert!(accepted.workspace.chapters[0].accepted);
    assert_eq!(fs::read_to_string(&f.book).unwrap(), "Latest wording");
    assert!(
        api::settle(
            &sessions,
            api::EditorWriteRequest {
                edition_id: opened.edition_id,
                expected_revision: opened.revision,
                edit: Some(api::EditorChapterInput {
                    id,
                    text: "Stale".into()
                }),
                intent: api::EditorWriteIntent::Save,
            }
        )
        .is_err()
    );
    assert_eq!(
        api::open(&sessions, f.path()).unwrap().chapters[0].text,
        "Latest wording"
    );
}

#[test]
fn refresh_failure_after_a_successful_flush_returns_the_advanced_checkpoint() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = api::open(&sessions, f.path()).unwrap();
    fs::remove_file(&f.source).unwrap();
    let attempt = api::settle(
        &sessions,
        api::EditorWriteRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
            edit: Some(api::EditorChapterInput {
                id: opened.chapters[0].id,
                text: "Saved before observation failed".into(),
            }),
            intent: api::EditorWriteIntent::Refresh,
        },
    )
    .unwrap();
    assert!(attempt.operation_error.is_some());
    assert!(!attempt.workspace.dirty);
    assert!(attempt.workspace.chapters[0].saved);
    assert_eq!(
        fs::read_to_string(&f.book).unwrap(),
        "Saved before observation failed"
    );
    fs::write(&f.source, "## One\nRestored\n").unwrap();
    let retry = api::settle(
        &sessions,
        api::EditorWriteRequest {
            edition_id: opened.edition_id,
            expected_revision: attempt.workspace.revision,
            edit: None,
            intent: api::EditorWriteIntent::Refresh,
        },
    )
    .unwrap();
    assert!(retry.operation_error.is_none());
    assert!(retry.workspace.review.is_some());
}
