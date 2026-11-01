use iriebook::managers::generation_locks::ChapterGenerationLocks;
use iriebook::{
    managers::editorial_manager::EditorialManager,
    resource_access::translation_store::TranslationStore,
    utilities::{editorial_drafts::ChapterEdit, translation::EditionManifest},
};
use iriebook_ui_common::{
    AppState,
    editorial_sessions::{EditorialSessionView, EditorialSessions},
};
use std::{fs, path::PathBuf, sync::Arc};
use tempfile::TempDir;

#[test]
fn source_structure_review_requires_active_refresh_and_preserves_session_facts() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = sessions.open(&f.edition).unwrap();
    let id = opened.checkpoint.baseline.edition_id;
    let revision = opened.checkpoint.revision;
    let random_review = iriebook::utilities::editorial_drafts::EditorialToken::new_v4();
    assert!(
        sessions
            .review_source_structure(id, revision, random_review)
            .is_err()
    );
    fs::write(
        &f.source,
        "## Two renamed\nSource two\n## One\nSource one\n\n",
    )
    .unwrap();
    let refreshed = sessions.refresh(id, revision).unwrap();
    let review_id = refreshed.review.as_ref().unwrap().id;
    let preview = sessions
        .review_source_structure(id, revision, review_id)
        .unwrap();
    assert_eq!(preview.alignment.matches[0].id, opened.chapters[1].id);
    let assignments = vec![
        iriebook::utilities::source_structure::SourceSectionAssignment {
            section_index: 0,
            previous: Some(opened.chapters[1].id),
        },
        iriebook::utilities::source_structure::SourceSectionAssignment {
            section_index: 1,
            previous: Some(opened.chapters[0].id),
        },
    ];
    let plan = sessions
        .plan_source_structure(id, revision, review_id, &assignments)
        .unwrap();
    assert!(plan.correspondence.retained_previous.is_empty());
    let after = sessions.open(&f.edition).unwrap();
    assert_eq!(after.checkpoint, refreshed.checkpoint);
    assert_eq!(after.review, refreshed.review);
    assert_eq!(after.source_matches_at_last_refresh, Some(false));
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        ""
    );
    let edited = sessions
        .edit(id, revision, opened.chapters[0].id, "New wording")
        .unwrap();
    assert!(
        sessions
            .review_source_structure(id, revision, review_id)
            .is_err()
    );
    assert!(
        sessions
            .review_source_structure(id, edited.checkpoint.revision, review_id)
            .is_err()
    );
}

#[test]
fn resumed_checkpoint_can_explicitly_refresh_and_rebuild_source_review() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = sessions.open(&f.edition).unwrap();
    let id = opened.checkpoint.baseline.edition_id;
    fs::write(&f.source, "## Changed\nChanged body\n").unwrap();
    let first = sessions.refresh(id, opened.checkpoint.revision).unwrap();
    let old_review = first.review.unwrap().id;
    drop(sessions);
    let restarted = f.sessions();
    let resumed = restarted.resume(&f.edition, first.checkpoint.id).unwrap();
    assert!(
        restarted
            .review_source_structure(id, resumed.checkpoint.revision, old_review)
            .is_err()
    );
    let refreshed = restarted.refresh(id, resumed.checkpoint.revision).unwrap();
    let preview = restarted
        .review_source_structure(
            id,
            refreshed.checkpoint.revision,
            refreshed.review.unwrap().id,
        )
        .unwrap();
    assert_eq!(preview.alignment.unresolved_previous.len(), 2);
    assert_eq!(preview.previous.len(), 2);
}

struct Fixture {
    root: TempDir,
    source: PathBuf,
    edition: PathBuf,
}

#[test]
fn explicit_source_adoption_is_durable_and_does_not_clear_known_source_staleness() {
    use iriebook::utilities::source_structure::SourceSectionAssignment;
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = sessions.open(&f.edition).unwrap();
    let id = opened.checkpoint.baseline.edition_id;
    let first = opened.chapters[0].id;
    let second = opened.chapters[1].id;
    let edited = sessions
        .edit(id, opened.checkpoint.revision, first, "Accepted wording\n")
        .unwrap();
    let accepted = sessions
        .accept(id, edited.checkpoint.revision, first)
        .unwrap();
    fs::write(
        &f.source,
        "## Two renamed\nSource two changed\n\n## Added\nNew source\n",
    )
    .unwrap();
    let refreshed = sessions.refresh(id, accepted.checkpoint.revision).unwrap();
    let review_id = refreshed.review.as_ref().unwrap().id;
    let choices = [
        SourceSectionAssignment {
            section_index: 0,
            previous: Some(second),
        },
        SourceSectionAssignment {
            section_index: 1,
            previous: None,
        },
    ];
    assert!(
        sessions
            .adopt_source_structure(id, opened.checkpoint.revision, review_id, &choices)
            .is_err()
    );
    let adopted = sessions
        .adopt_source_structure(id, refreshed.checkpoint.revision, review_id, &choices)
        .unwrap();
    assert_eq!(adopted.source_matches_at_last_refresh, Some(false));
    assert!(adopted.review.is_none());
    assert_eq!(adopted.chapters[0].id, second);
    assert_eq!(adopted.chapters[2].id, first);
    assert_eq!(adopted.chapters[2].text, "Accepted wording\n");
    assert_eq!(
        adopted.checkpoint.baseline.chapters[2].acceptances,
        accepted.checkpoint.baseline.chapters[0].acceptances
    );
    assert!(
        sessions
            .adopt_source_structure(id, adopted.checkpoint.revision, review_id, &choices)
            .is_err()
    );
    drop(sessions);
    let reopened = f.sessions().open(&f.edition).unwrap();
    assert_eq!(reopened.checkpoint.baseline, adopted.checkpoint.baseline);
    assert_eq!(reopened.chapters[1].id, adopted.chapters[1].id);
    assert!(reopened.chapters[1].text.is_empty());
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let book = root.path().join("novel");
        fs::create_dir(&book).unwrap();
        let source = book.join("original.md");
        fs::write(&source, "## One\nSource one\n\n## Two\nSource two\n").unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = book.join("translations/english");
        fs::create_dir_all(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        Self {
            root,
            source,
            edition,
        }
    }

    fn sessions(&self) -> EditorialSessions {
        EditorialSessions::new(
            self.root.path().into(),
            Arc::new(ChapterGenerationLocks::new()),
        )
    }

    fn settled_wording(&self, accept: bool) -> EditorialSessionView {
        let sessions = self.sessions();
        let opened = sessions.open(&self.edition).unwrap();
        let id = opened.checkpoint.baseline.edition_id;
        let chapter = opened.chapters[0].id;
        let edited = sessions
            .edit(id, opened.checkpoint.revision, chapter, "Settled wording\n")
            .unwrap();
        let saved = sessions.flush(id, edited.checkpoint.revision).unwrap();
        if accept {
            sessions
                .accept(id, saved.checkpoint.revision, chapter)
                .unwrap()
        } else {
            saved
        }
    }
}

#[test]
fn clean_saved_or_accepted_restart_opens_without_explicit_checkpoint_selection() {
    for accept in [false, true] {
        let f = Fixture::new();
        // This helper drops the previous session owner, not just its view.
        let settled = f.settled_wording(accept);
        assert!(!settled.checkpoint.is_dirty());
        let restarted = f.sessions();
        assert!(
            restarted
                .available_checkpoints(&f.edition)
                .unwrap()
                .iter()
                .all(|c| !c.is_dirty())
        );
        // No resume call: a clean checkpoint must not force recovery selection.
        let reopened = restarted.open(&f.edition).unwrap();
        assert_eq!(reopened.checkpoint.baseline, settled.checkpoint.baseline);
        assert_eq!(reopened.chapters[0].text, "Settled wording\n");
        assert_eq!(
            reopened.checkpoint.baseline.chapters[0].acceptances.len(),
            usize::from(accept)
        );
        assert!(!reopened.checkpoint.is_dirty());
        assert!(reopened.review.is_none());
        // Reopen starts new ordinary work, not automatic selection of a branch.
        assert_ne!(reopened.checkpoint.id, settled.checkpoint.id);
        assert_eq!(
            fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
            "Settled wording\n"
        );
    }
}

#[test]
fn clean_saved_or_accepted_git_clone_opens_without_explicit_checkpoint_selection() {
    use std::process::Command;
    for accept in [false, true] {
        let f = Fixture::new();
        let settled = f.settled_wording(accept);
        let git = |directory: &std::path::Path, args: &[&str]| {
            let result = Command::new("git")
                .current_dir(directory)
                .args(args)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
        };
        let root = f.root.path();
        git(root, &["init", "--quiet"]);
        git(root, &["config", "user.name", "Clean session test"]);
        git(root, &["config", "user.email", "session@example.com"]);
        git(root, &["add", "."]);
        git(
            root,
            &[
                "commit",
                "--quiet",
                "-m",
                "test: share settled editorial work",
            ],
        );
        let destination = TempDir::new().unwrap();
        let clone = destination.path().join("clone");
        git(
            destination.path(),
            &[
                "clone",
                "--quiet",
                root.to_str().unwrap(),
                clone.to_str().unwrap(),
            ],
        );
        let edition = clone.join("novel/translations/english");
        let cloned = EditorialSessions::new(clone, Arc::new(ChapterGenerationLocks::new()));
        assert!(
            cloned
                .available_checkpoints(&edition)
                .unwrap()
                .iter()
                .all(|c| !c.is_dirty())
        );
        let opened = cloned.open(&edition).unwrap();
        assert_eq!(opened.checkpoint.baseline, settled.checkpoint.baseline);
        assert_eq!(opened.chapters[0].text, "Settled wording\n");
        assert_eq!(
            opened.checkpoint.baseline.chapters[0].acceptances.len(),
            usize::from(accept)
        );
        assert!(!opened.checkpoint.is_dirty());
        assert!(opened.review.is_none());
        assert_ne!(opened.checkpoint.id, settled.checkpoint.id);
        assert_eq!(
            fs::read_to_string(edition.join("manuscript.md")).unwrap(),
            "Settled wording\n"
        );
    }
}

#[test]
fn cached_session_survives_navigation_and_never_replaces_current_local_edits() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = sessions.open(&f.edition).unwrap();
    let edition_id = opened.checkpoint.baseline.edition_id;
    let edited = sessions
        .edit(
            edition_id,
            opened.checkpoint.revision,
            opened.chapters[0].id,
            "Pending local",
        )
        .unwrap();
    let reopened = sessions.open(&f.edition).unwrap();
    assert_eq!(reopened.checkpoint, edited.checkpoint);
    assert_eq!(reopened.chapters[0].text, "Pending local");
    assert!(
        sessions
            .edit(
                edition_id,
                opened.checkpoint.revision,
                opened.chapters[0].id,
                "Stale row action"
            )
            .is_err()
    );
}

#[test]
fn app_state_caches_one_library_bound_editorial_session_owner() {
    let f = Fixture::new();
    let state = AppState::new(f.root.path().into());
    assert!(Arc::ptr_eq(
        &state.editorial_sessions(),
        &state.editorial_sessions()
    ));
    let opened = state.editorial_sessions().open(&f.edition).unwrap();
    assert_eq!(
        state
            .editorial_sessions()
            .open(&f.edition)
            .unwrap()
            .checkpoint,
        opened.checkpoint
    );
}

#[test]
fn restart_requires_explicit_resume_of_pending_checkpoint_instead_of_discarding_it() {
    let f = Fixture::new();
    let before = f.sessions();
    let opened = before.open(&f.edition).unwrap();
    let edited = before
        .edit(
            opened.checkpoint.baseline.edition_id,
            opened.checkpoint.revision,
            opened.chapters[0].id,
            "Restart-safe pending text",
        )
        .unwrap();
    drop(before);
    let after = f.sessions();
    assert!(after.open(&f.edition).is_err());
    let resumed = after.resume(&f.edition, edited.checkpoint.id).unwrap();
    assert_eq!(resumed.checkpoint, edited.checkpoint);
    assert_eq!(resumed.chapters[0].text, "Restart-safe pending text");
}

#[test]
fn autosave_failure_refresh_and_resolution_preserve_both_sides_and_acceptance() {
    let f = Fixture::new();
    EditorialManager::default()
        .initialize(&f.source, &f.edition)
        .unwrap();
    let state = EditorialManager::default().open(&f.edition).unwrap().state;
    let saved = EditorialManager::default()
        .save_chapter(&f.edition, &state, state.chapters[0].id, "Accepted wording")
        .unwrap();
    let accepted = EditorialManager::default()
        .accept_chapter(&f.edition, &saved.state, state.chapters[0].id)
        .unwrap();
    let sessions = f.sessions();
    let opened = sessions.open(&f.edition).unwrap();
    let edition_id = opened.checkpoint.baseline.edition_id;
    fs::write(f.edition.join("manuscript.md"), "External wording").unwrap();
    let edited = sessions
        .edit(
            edition_id,
            opened.checkpoint.revision,
            opened.chapters[0].id,
            "Pending local wording",
        )
        .unwrap();
    assert!(
        sessions
            .flush(edition_id, edited.checkpoint.revision)
            .is_err()
    );
    let refreshed = sessions
        .refresh(edition_id, edited.checkpoint.revision)
        .unwrap();
    assert_eq!(refreshed.chapters[0].text, "Pending local wording");
    let review = refreshed.review.unwrap();
    let resolved = sessions
        .resolve(
            edition_id,
            refreshed.checkpoint.revision,
            review.id,
            &[
                ChapterEdit {
                    id: opened.chapters[0].id,
                    text: "Explicitly merged wording".into(),
                },
                ChapterEdit {
                    id: opened.chapters[1].id,
                    text: "".into(),
                },
            ],
        )
        .unwrap();
    assert!(!resolved.checkpoint.is_dirty());
    let reopened = EditorialManager::default().open(&f.edition).unwrap();
    assert_eq!(
        reopened.state.chapters[0].acceptances,
        accepted.state.chapters[0].acceptances
    );
    assert!(reopened.chapters[0].edited_since_acceptance);
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "Explicitly merged wording"
    );
}

#[test]
fn source_refresh_signals_staleness_but_does_not_replace_captured_source() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = sessions.open(&f.edition).unwrap();
    fs::write(&f.source, "## New source\nNew wording\n").unwrap();
    let refreshed = sessions
        .refresh(
            opened.checkpoint.baseline.edition_id,
            opened.checkpoint.revision,
        )
        .unwrap();
    assert!(refreshed.review.unwrap().source_changed());
    assert_eq!(refreshed.source_matches_at_last_refresh, Some(false));
    assert_eq!(
        refreshed.checkpoint.baseline.source,
        opened.checkpoint.baseline.source
    );
}

#[test]
fn resolving_translation_never_hides_known_source_staleness() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = sessions.open(&f.edition).unwrap();
    assert_eq!(opened.source_matches_at_last_refresh, None);
    fs::write(&f.source, "## Changed\nNew body\n").unwrap();
    let refreshed = sessions
        .refresh(
            opened.checkpoint.baseline.edition_id,
            opened.checkpoint.revision,
        )
        .unwrap();
    let review = refreshed.review.as_ref().unwrap();
    let resolved = sessions
        .resolve(
            opened.checkpoint.baseline.edition_id,
            refreshed.checkpoint.revision,
            review.id,
            &refreshed.chapters,
        )
        .unwrap();
    assert_eq!(resolved.source_matches_at_last_refresh, Some(false));
    assert_eq!(
        resolved.checkpoint.baseline.source,
        opened.checkpoint.baseline.source
    );
}

#[test]
fn shared_session_can_save_and_accept_whole_pending_chapter() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = sessions.open(&f.edition).unwrap();
    let id = opened.checkpoint.baseline.edition_id;
    let chapter = opened.chapters[0].id;
    let staged = sessions
        .edit(
            id,
            opened.checkpoint.revision,
            chapter,
            "Entire pending chapter",
        )
        .unwrap();
    let accepted = sessions
        .accept(id, staged.checkpoint.revision, chapter)
        .unwrap();
    assert!(!accepted.checkpoint.is_dirty());
    assert_eq!(
        accepted.checkpoint.baseline.chapters[0].acceptances.len(),
        1
    );
    assert!(
        accepted.checkpoint.baseline.chapters[1]
            .acceptances
            .is_empty()
    );
    let revised = sessions
        .edit(
            id,
            accepted.checkpoint.revision,
            chapter,
            "Revised after acceptance",
        )
        .unwrap();
    let saved = sessions.flush(id, revised.checkpoint.revision).unwrap();
    assert_eq!(
        saved.checkpoint.baseline.chapters[0].acceptances,
        accepted.checkpoint.baseline.chapters[0].acceptances
    );
    assert!(
        EditorialManager::default()
            .open(&f.edition)
            .unwrap()
            .chapters[0]
            .edited_since_acceptance
    );
}

#[test]
fn sessions_refuse_editions_outside_their_library() {
    let first = Fixture::new();
    let outside = Fixture::new();
    assert!(first.sessions().open(&outside.edition).is_err());
    assert!(
        !outside
            .edition
            .join(".iriebook/translation/chapters.json")
            .exists()
    );
}

#[test]
fn duplicate_edition_identity_does_not_create_arbitrary_editor_ownership() {
    let f = Fixture::new();
    let duplicate = f.edition.parent().unwrap().join("duplicate");
    fs::create_dir_all(duplicate.join(".iriebook/translation")).unwrap();
    fs::copy(
        f.edition.join(".iriebook/translation/edition.json"),
        duplicate.join(".iriebook/translation/edition.json"),
    )
    .unwrap();
    fs::write(duplicate.join("manuscript.md"), "").unwrap();
    assert!(f.sessions().open(&f.edition).is_err());
    assert!(
        !f.edition
            .join(".iriebook/translation/chapters.json")
            .exists()
    );
}
