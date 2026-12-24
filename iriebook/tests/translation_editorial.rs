use iriebook::managers::editorial_manager::EditorialManager;
use iriebook::resource_access::{
    editorial_store::EditorialStore, translation_store::TranslationStore,
};
use iriebook::utilities::{
    editorial::{EditorialState, Snapshot},
    translation::EditionManifest,
};
use std::{fs, path::PathBuf};
use tempfile::TempDir;

struct Fixture {
    root: TempDir,
    source: PathBuf,
    edition: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let source = root.path().join("original.md");
        fs::write(
            &source,
            "Dedication\n\n## First\nAlpha\n\n## Second\nBeta\n",
        )
        .unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = root.path().join("translations/english");
        fs::create_dir_all(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        let manifest = EditionManifest::new(project.source_id, "English", "ro", "en").unwrap();
        TranslationStore::create_edition(&edition, &manifest).unwrap();
        Self {
            root,
            source,
            edition,
        }
    }

    fn initialize(&self) -> EditorialState {
        EditorialManager::default()
            .initialize(&self.source, &self.edition)
            .unwrap()
            .state
    }

    fn manuscript(&self) -> String {
        fs::read_to_string(self.edition.join("manuscript.md")).unwrap()
    }

    fn state_path(&self) -> PathBuf {
        self.edition.join(".iriebook/translation/chapters.json")
    }
}

#[test]
fn initialize_captures_dirty_source_without_filling_the_translation() {
    let f = Fixture::new();
    let state = f.initialize();
    assert_eq!(state.chapters.len(), 3);
    assert_eq!(f.manuscript(), "");
    let reopened = EditorialManager::default().open(&f.edition).unwrap();
    assert_eq!(reopened.state, state);
    assert_eq!(reopened.chapters[1].source, "## First\nAlpha\n\n");
    assert!(reopened.chapters.iter().all(|c| c.working.is_empty()));
    assert_eq!(
        EditorialManager::default()
            .initialize(&f.source, &f.edition)
            .unwrap()
            .state,
        state
    );
}

#[test]
fn readonly_open_does_not_take_the_writer_lease_while_reading_snapshots() {
    let f = Fixture::new();
    let state = f.initialize();
    let _writer = EditorialStore::lease(&f.edition).unwrap();
    let opened = EditorialManager::default()
        .open_readonly(&f.edition)
        .unwrap();
    assert_eq!(opened.state, state);
}

#[test]
fn save_chapter_updates_publishable_manuscript_and_survives_restart() {
    let f = Fixture::new();
    let state = f.initialize();
    let original = fs::read(&f.source).unwrap();
    let edited = EditorialManager::default()
        .save_chapter(
            &f.edition,
            &state,
            state.chapters[1].id,
            "## Chapter One\nA translated paragraph.\n\n",
        )
        .unwrap();
    assert_eq!(
        f.manuscript(),
        "## Chapter One\nA translated paragraph.\n\n"
    );
    assert_eq!(edited.chapters[0].working, "");
    assert_eq!(edited.chapters[2].working, "");
    assert_eq!(
        EditorialManager::default().open(&f.edition).unwrap().state,
        edited.state
    );
    assert_eq!(fs::read(&f.source).unwrap(), original);
    assert_ne!(state.revision, edited.state.revision);
}

#[test]
fn whole_chapter_acceptance_is_optional_ai_independent_and_retained_after_edits() {
    let f = Fixture::new();
    let state = f.initialize();
    let chapter = state.chapters[1].id;
    let first = EditorialManager::default()
        .save_chapter(&f.edition, &state, chapter, "First wording\n")
        .unwrap();
    let accepted = EditorialManager::default()
        .accept_chapter(&f.edition, &first.state, chapter)
        .unwrap();
    assert_eq!(accepted.state.chapters[1].acceptances.len(), 1);
    assert!(!accepted.chapters[1].edited_since_acceptance);
    let evidence = accepted.state.chapters[1].acceptances[0].clone();
    let revised = EditorialManager::default()
        .save_chapter(&f.edition, &accepted.state, chapter, "Revised wording\n")
        .unwrap();
    assert!(revised.chapters[1].edited_since_acceptance);
    assert_eq!(revised.state.chapters[1].acceptances[0], evidence);
    assert_eq!(
        EditorialStore::read_snapshot(&f.edition, &evidence.translation).unwrap(),
        "First wording\n"
    );
    assert_eq!(
        EditorialStore::read_snapshot(&f.edition, &evidence.source).unwrap(),
        "## First\nAlpha\n\n"
    );
    let accepted_again = EditorialManager::default()
        .accept_chapter(&f.edition, &revised.state, chapter)
        .unwrap();
    assert_eq!(accepted_again.state.chapters[1].acceptances.len(), 2);
    assert_eq!(accepted_again.state.chapters[1].acceptances[0], evidence);
    assert!(!accepted_again.chapters[1].edited_since_acceptance);
}

#[test]
fn empty_untranslated_chapter_cannot_be_accepted() {
    let f = Fixture::new();
    let state = f.initialize();
    assert!(
        EditorialManager::default()
            .accept_chapter(&f.edition, &state, state.chapters[1].id)
            .is_err()
    );
    assert_eq!(
        EditorialManager::default().open(&f.edition).unwrap().state,
        state
    );
}

#[test]
fn stale_editor_cannot_overwrite_newer_text_or_acceptance() {
    let f = Fixture::new();
    let baseline = f.initialize();
    let chapter = baseline.chapters[1].id;
    let winner = EditorialManager::default()
        .save_chapter(&f.edition, &baseline, chapter, "Newer local edit")
        .unwrap();
    assert!(
        EditorialManager::default()
            .save_chapter(&f.edition, &baseline, chapter, "Stale edit")
            .is_err()
    );
    assert!(
        EditorialManager::default()
            .accept_chapter(&f.edition, &baseline, chapter)
            .is_err()
    );
    assert_eq!(
        EditorialManager::default().open(&f.edition).unwrap().state,
        winner.state
    );
    assert_eq!(f.manuscript(), "Newer local edit");
}

#[test]
fn external_manuscript_edit_blocks_save_and_accept_without_overwriting_either_side() {
    let f = Fixture::new();
    let baseline = f.initialize();
    let chapter = baseline.chapters[1].id;
    let saved = EditorialManager::default()
        .save_chapter(&f.edition, &baseline, chapter, "Local baseline")
        .unwrap();
    let manifest = fs::read(f.state_path()).unwrap();
    fs::write(f.edition.join("manuscript.md"), "Externally edited").unwrap();
    assert!(
        EditorialManager::default()
            .save_chapter(&f.edition, &saved.state, chapter, "Pending local edit")
            .is_err()
    );
    assert!(
        EditorialManager::default()
            .accept_chapter(&f.edition, &saved.state, chapter)
            .is_err()
    );
    assert_eq!(f.manuscript(), "Externally edited");
    assert_eq!(fs::read(f.state_path()).unwrap(), manifest);
    assert_eq!(
        EditorialStore::read_snapshot(&f.edition, &saved.state.chapters[1].working).unwrap(),
        "Local baseline"
    );
}

fn prepare_interrupted(f: &Fixture, previous: &EditorialState, wording: &str) -> EditorialState {
    let snapshot = Snapshot::new(wording.into());
    let mut next = previous.clone();
    next.revision = uuid::Uuid::new_v4();
    next.chapters[1].working = snapshot.id.clone();
    next.manuscript = snapshot.id.clone();
    EditorialManager::default()
        .prepare_save(&f.edition, Some(previous), &next, &[snapshot])
        .unwrap();
    next
}

#[test]
fn storage_lease_holds_the_writer_lock_until_validation_and_publication_are_done() {
    let f = Fixture::new();
    let state = f.initialize();
    let lease = EditorialStore::lease(&f.edition).unwrap();
    assert_eq!(lease.load().unwrap().unwrap(), state);
    assert!(EditorialManager::default().open(&f.edition).is_err());
    assert!(
        EditorialManager::default()
            .save_chapter(&f.edition, &state, state.chapters[1].id, "Competing writer")
            .is_err()
    );
    drop(lease);
    assert_eq!(
        EditorialManager::default().open(&f.edition).unwrap().state,
        state
    );
    assert_eq!(f.manuscript(), "");
}

#[test]
fn recovery_runs_editorial_rules_on_hash_valid_pending_state_without_publishing_it() {
    let f = Fixture::new();
    let state = f.initialize();
    let next = prepare_interrupted(&f, &state, "Preserved interrupted text");
    let path = f
        .edition
        .join(".iriebook/translation/pending-editorial.json");
    let mut intent: iriebook::utilities::editorial::PendingEditorialWrite =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    intent.next.chapters[1].heading = Some("Not the captured heading".into());
    fs::write(&path, serde_json::to_vec_pretty(&intent).unwrap()).unwrap();
    let before = fs::read(&path).unwrap();
    assert!(
        EditorialManager::default()
            .recover_interrupted_save(&f.edition)
            .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(f.manuscript(), "");
    assert_eq!(
        EditorialStore::read_snapshot(&f.edition, &next.manuscript).unwrap(),
        "Preserved interrupted text"
    );
}

#[test]
fn interrupted_prepared_save_is_blocked_until_explicit_recovery() {
    let f = Fixture::new();
    let state = f.initialize();
    let next = prepare_interrupted(&f, &state, "Durable interrupted draft");
    assert_eq!(f.manuscript(), "");
    assert!(EditorialManager::default().open(&f.edition).is_err());
    assert!(
        EditorialManager::default()
            .save_chapter(&f.edition, &state, state.chapters[1].id, "Other text")
            .is_err()
    );
    let recovered = EditorialManager::default()
        .recover_interrupted_save(&f.edition)
        .unwrap();
    assert_eq!(recovered.state, next);
    assert_eq!(f.manuscript(), "Durable interrupted draft");
    assert_eq!(
        EditorialManager::default().open(&f.edition).unwrap().state,
        next
    );
}

#[test]
fn interruption_after_manuscript_publication_recovers_manifest_without_losing_text() {
    let f = Fixture::new();
    let previous = f.initialize();
    let next = prepare_interrupted(&f, &previous, "Already published manuscript");
    fs::write(
        f.edition.join("manuscript.md"),
        "Already published manuscript",
    )
    .unwrap();
    assert_eq!(
        EditorialManager::default()
            .recover_interrupted_save(&f.edition)
            .unwrap()
            .state,
        next
    );
    assert_eq!(f.manuscript(), "Already published manuscript");
}

#[test]
fn external_changes_during_recovery_are_not_overwritten() {
    let f = Fixture::new();
    let previous = f.initialize();
    prepare_interrupted(&f, &previous, "Prepared draft");
    let manifest = fs::read(f.state_path()).unwrap();
    fs::write(
        f.edition.join("manuscript.md"),
        "External work after interruption",
    )
    .unwrap();
    assert!(
        EditorialManager::default()
            .recover_interrupted_save(&f.edition)
            .is_err()
    );
    assert_eq!(f.manuscript(), "External work after interruption");
    assert_eq!(fs::read(f.state_path()).unwrap(), manifest);
    assert!(
        f.edition
            .join(".iriebook/translation/pending-editorial.json")
            .exists()
    );
}

#[test]
fn missing_or_tampered_snapshots_block_loading_without_repair_or_replacement() {
    for missing in [false, true] {
        let f = Fixture::new();
        let state = f.initialize();
        let snapshot = f.edition.join(format!(
            ".iriebook/translation/snapshots/{}.md",
            state.source.as_str()
        ));
        let manifest = fs::read(f.state_path()).unwrap();
        if missing {
            fs::remove_file(&snapshot).unwrap();
        } else {
            fs::write(&snapshot, "Tampered source").unwrap();
        }
        assert!(EditorialManager::default().open(&f.edition).is_err());
        assert_eq!(fs::read(f.state_path()).unwrap(), manifest);
        if !missing {
            assert_eq!(fs::read_to_string(&snapshot).unwrap(), "Tampered source");
        }
    }
}

#[test]
fn incomplete_snapshots_cannot_be_committed_by_recovery() {
    let f = Fixture::new();
    let previous = f.initialize();
    let next = prepare_interrupted(&f, &previous, "Prepared draft");
    let snapshot = f.edition.join(format!(
        ".iriebook/local/translation/snapshots/{}.md",
        next.manuscript.as_str()
    ));
    fs::remove_file(snapshot).unwrap();
    assert!(
        EditorialManager::default()
            .recover_interrupted_save(&f.edition)
            .is_err()
    );
    assert_eq!(f.manuscript(), "");
    let stored: EditorialState =
        serde_json::from_slice(&fs::read(f.state_path()).unwrap()).unwrap();
    assert_eq!(stored, previous);
}

#[test]
fn initial_nonempty_translation_requires_import_instead_of_silent_assignment() {
    let f = Fixture::new();
    fs::write(
        f.edition.join("manuscript.md"),
        "Existing external translation",
    )
    .unwrap();
    assert!(
        EditorialManager::default()
            .initialize(&f.source, &f.edition)
            .is_err()
    );
    assert_eq!(f.manuscript(), "Existing external translation");
    assert!(!f.state_path().exists());
}

#[test]
fn conflicted_translation_can_be_saved_for_recovery_but_not_accepted() {
    let f = Fixture::new();
    let state = f.initialize();
    let chapter = state.chapters[1].id;
    let text = "<<<<<<< ours\nLocal text\n=======\nRemote text\n>>>>>>> theirs\n";
    let saved = EditorialManager::default()
        .save_chapter(&f.edition, &state, chapter, text)
        .unwrap();
    assert!(
        EditorialManager::default()
            .accept_chapter(&f.edition, &saved.state, chapter)
            .is_err()
    );
    assert_eq!(f.manuscript(), text);
}

#[test]
fn lineage_mismatch_cannot_initialize_editorial_state() {
    let f = Fixture::new();
    let other = f.root.path().join("other");
    fs::create_dir(&other).unwrap();
    let manuscript = other.join("other.md");
    fs::write(&manuscript, "Wrong source").unwrap();
    TranslationStore::initialize_source(&manuscript).unwrap();
    assert!(
        EditorialManager::default()
            .initialize(&manuscript, &f.edition)
            .is_err()
    );
    assert!(!f.state_path().exists());
}

#[test]
fn unsupported_state_and_invalid_snapshot_paths_are_rejected() {
    let f = Fixture::new();
    f.initialize();
    let mut state: serde_json::Value =
        serde_json::from_slice(&fs::read(f.state_path()).unwrap()).unwrap();
    state["format_version"] = 999.into();
    let bytes = serde_json::to_vec_pretty(&state).unwrap();
    fs::write(f.state_path(), &bytes).unwrap();
    assert!(EditorialManager::default().open(&f.edition).is_err());
    assert_eq!(fs::read(f.state_path()).unwrap(), bytes);
    assert!(
        serde_json::from_str::<iriebook::utilities::editorial::SnapshotId>("\"../../outside\"")
            .is_err()
    );
}

#[cfg(unix)]
#[test]
fn symlinked_snapshot_folder_cannot_write_outside_edition() {
    let f = Fixture::new();
    let outside = TempDir::new().unwrap();
    std::os::unix::fs::symlink(
        outside.path(),
        f.edition.join(".iriebook/translation/snapshots"),
    )
    .unwrap();
    assert!(
        EditorialManager::default()
            .initialize(&f.source, &f.edition)
            .is_err()
    );
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    assert_eq!(f.manuscript(), "");
}

#[test]
fn interruption_after_manifest_commit_only_cleans_up_matching_intent() {
    let f = Fixture::new();
    let previous = f.initialize();
    let next = prepare_interrupted(&f, &previous, "Committed draft");
    fs::write(f.edition.join("manuscript.md"), "Committed draft").unwrap();
    fs::write(f.state_path(), serde_json::to_vec_pretty(&next).unwrap()).unwrap();
    assert_eq!(
        EditorialManager::default()
            .recover_interrupted_save(&f.edition)
            .unwrap()
            .state,
        next
    );
    assert!(
        !f.edition
            .join(".iriebook/translation/pending-editorial.json")
            .exists()
    );
}

#[test]
fn committed_intent_never_restores_old_text_over_a_subsequent_external_edit() {
    let f = Fixture::new();
    let previous = f.initialize();
    let next = prepare_interrupted(&f, &previous, "Committed draft");
    fs::write(f.state_path(), serde_json::to_vec_pretty(&next).unwrap()).unwrap();
    // Even the exact OLD text is external work once the new manifest committed.
    assert_eq!(f.manuscript(), "");
    assert!(
        EditorialManager::default()
            .recover_interrupted_save(&f.edition)
            .is_err()
    );
    assert_eq!(f.manuscript(), "");
}

#[test]
fn a_live_book_lock_blocks_editorial_writes() {
    let f = Fixture::new();
    let previous = f.initialize();
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(f.edition.join(".iriebook/.write.lock"))
        .unwrap();
    lock.lock().unwrap();
    assert!(
        EditorialManager::default()
            .save_chapter(
                &f.edition,
                &previous,
                previous.chapters[1].id,
                "Blocked edit"
            )
            .is_err()
    );
    assert_eq!(f.manuscript(), "");
    drop(lock);
    assert_eq!(
        EditorialManager::default().open(&f.edition).unwrap().state,
        previous
    );
}

#[test]
fn competing_editors_cannot_publish_two_changes_from_the_same_baseline() {
    let f = Fixture::new();
    let previous = f.initialize();
    let results = std::thread::scope(|scope| {
        let handles: Vec<_> = ["First editor", "Second editor"]
            .into_iter()
            .map(|text| {
                let previous = &previous;
                let edition = &f.edition;
                scope.spawn(move || {
                    EditorialManager::default().save_chapter(
                        edition,
                        previous,
                        previous.chapters[1].id,
                        text,
                    )
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    let winner = results.into_iter().find_map(Result::ok).unwrap();
    assert_eq!(
        EditorialManager::default().open(&f.edition).unwrap().state,
        winner.state
    );
    assert_eq!(f.manuscript(), winner.chapters[1].working);
}

#[test]
fn old_acceptance_evidence_cannot_be_removed_or_rewritten() {
    let f = Fixture::new();
    let previous = f.initialize();
    let chapter = previous.chapters[1].id;
    let saved = EditorialManager::default()
        .save_chapter(&f.edition, &previous, chapter, "Accepted text")
        .unwrap();
    let accepted = EditorialManager::default()
        .accept_chapter(&f.edition, &saved.state, chapter)
        .unwrap();
    for rewrite in [false, true] {
        let mut next = accepted.state.clone();
        next.revision = uuid::Uuid::new_v4();
        if rewrite {
            next.chapters[1].acceptances[0].acceptance_id = uuid::Uuid::new_v4();
        } else {
            next.chapters[1].acceptances.clear();
        }
        assert!(
            EditorialManager::default()
                .prepare_save(&f.edition, Some(&accepted.state), &next, &[])
                .is_err()
        );
    }
    assert_eq!(
        EditorialManager::default().open(&f.edition).unwrap().state,
        accepted.state
    );
}

#[test]
fn acceptance_does_not_silently_capture_new_external_source_wording() {
    let f = Fixture::new();
    let previous = f.initialize();
    let chapter = previous.chapters[1].id;
    let saved = EditorialManager::default()
        .save_chapter(&f.edition, &previous, chapter, "Accepted text")
        .unwrap();
    fs::write(
        &f.source,
        "## A changed source\nChanged after opening the editor\n",
    )
    .unwrap();
    let accepted = EditorialManager::default()
        .accept_chapter(&f.edition, &saved.state, chapter)
        .unwrap();
    assert_eq!(
        accepted.state.chapters[1].acceptances[0].source_manuscript,
        previous.source
    );
    assert_eq!(accepted.chapters[1].source, "## First\nAlpha\n\n");
}

#[test]
fn appended_acceptance_must_describe_the_current_whole_chapter() {
    let f = Fixture::new();
    let previous = f.initialize();
    let chapter = previous.chapters[1].id;
    let saved = EditorialManager::default()
        .save_chapter(&f.edition, &previous, chapter, "Text to accept")
        .unwrap();
    let mut next = saved.state.clone();
    next.revision = uuid::Uuid::new_v4();
    next.chapters[1]
        .acceptances
        .push(iriebook::utilities::editorial::ChapterAcceptance {
            acceptance_id: uuid::Uuid::new_v4(),
            accepted_at: chrono::Utc::now(),
            source_manuscript: previous.source.clone(),
            source: previous.chapters[2].source.clone(),
            translation: previous.chapters[1].working.clone(),
        });
    assert!(
        EditorialManager::default()
            .prepare_save(&f.edition, Some(&saved.state), &next, &[])
            .is_err()
    );
    assert_eq!(
        EditorialManager::default().open(&f.edition).unwrap().state,
        saved.state
    );
}

#[test]
fn interrupted_initialization_recovers_without_an_existing_chapter_manifest() {
    let f = Fixture::new();
    let initial = f.initialize();
    // Recreate the initial commit's interruption window using its durable outputs.
    fs::remove_file(f.state_path()).unwrap();
    EditorialManager::default()
        .prepare_save(&f.edition, None, &initial, &[])
        .unwrap();
    assert!(!f.state_path().exists());
    let recovered = EditorialManager::default()
        .recover_interrupted_save(&f.edition)
        .unwrap();
    assert_eq!(recovered.state, initial);
    assert_eq!(f.manuscript(), "");
}

#[test]
fn identical_text_snapshots_are_deduplicated_without_pruning_history() {
    let f = Fixture::new();
    let initial = f.initialize();
    let chapter = initial.chapters[1].id;
    let saved = EditorialManager::default()
        .save_chapter(&f.edition, &initial, chapter, "Accepted text")
        .unwrap();
    let snapshots = f.edition.join(".iriebook/translation/snapshots");
    let count_before = fs::read_dir(&snapshots).unwrap().count();
    let accepted = EditorialManager::default()
        .accept_chapter(&f.edition, &saved.state, chapter)
        .unwrap();
    assert_eq!(fs::read_dir(&snapshots).unwrap().count(), count_before);
    let repeated = EditorialManager::default()
        .save_chapter(&f.edition, &accepted.state, chapter, "Accepted text")
        .unwrap();
    assert_eq!(fs::read_dir(&snapshots).unwrap().count(), count_before);
    assert_eq!(
        repeated.state.chapters[1].acceptances,
        accepted.state.chapters[1].acceptances
    );
    let revised = EditorialManager::default()
        .save_chapter(&f.edition, &repeated.state, chapter, "Later edit")
        .unwrap();
    assert!(fs::read_dir(&snapshots).unwrap().count() > count_before);
    assert!(revised.chapters[1].edited_since_acceptance);
    assert_eq!(
        EditorialStore::read_snapshot(&f.edition, &saved.state.chapters[1].working).unwrap(),
        "Accepted text"
    );
}

#[test]
fn a_new_save_cannot_silently_repair_invalid_preexisting_snapshot_state() {
    let f = Fixture::new();
    let initial = f.initialize();
    let chapter = initial.chapters[1].id;
    let saved = EditorialManager::default()
        .save_chapter(&f.edition, &initial, chapter, "Prior working draft")
        .unwrap();
    let path = f.edition.join(format!(
        ".iriebook/translation/snapshots/{}.md",
        saved.state.chapters[1].working.as_str()
    ));
    fs::write(&path, "Corrupted immutable content").unwrap();
    assert!(
        EditorialManager::default()
            .save_chapter(&f.edition, &saved.state, chapter, "New draft")
            .is_err()
    );
    assert_eq!(f.manuscript(), "Prior working draft");
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        "Corrupted immutable content"
    );
    let state: EditorialState = serde_json::from_slice(&fs::read(f.state_path()).unwrap()).unwrap();
    assert_eq!(state, saved.state);
}
