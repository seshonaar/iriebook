use iriebook::{
    managers::{editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager},
    resource_access::{
        editorial_drafts::EditorialDraftStore, editorial_store::EditorialStore,
        translation_store::TranslationStore,
    },
    utilities::{
        editorial::SnapshotId, editorial_drafts::ChapterEdit, translation::EditionManifest,
    },
};
use std::{fs, path::PathBuf};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    source: PathBuf,
    edition: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let source = root.path().join("source.md");
        fs::write(&source, "## One\nSource one\n\n## Two\nSource two\n").unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = root.path().join("english");
        fs::create_dir(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        EditorialManager::default()
            .initialize(&source, &edition)
            .unwrap();
        Self {
            _root: root,
            source,
            edition,
        }
    }

    fn manuscript(&self) -> String {
        fs::read_to_string(self.edition.join("manuscript.md")).unwrap()
    }
}

#[test]
fn local_checkpoint_survives_restart_without_replacing_canonical_text() {
    let f = Fixture::new();
    let draft = EditorialDraftManager::default().start(&f.edition).unwrap();
    let staged = EditorialDraftManager::default()
        .edit(
            &f.edition,
            &draft,
            draft.chapters[0].id,
            "Pending local wording\n",
        )
        .unwrap();
    assert_eq!(f.manuscript(), "");
    assert_eq!(
        EditorialDraftStore::load(&f.edition, staged.id).unwrap(),
        staged
    );
    assert_eq!(
        EditorialDraftManager::default()
            .texts(&f.edition, &staged)
            .unwrap()[0]
            .text,
        "Pending local wording\n"
    );
    assert_eq!(EditorialDraftStore::list(&f.edition).unwrap(), vec![staged]);
}

#[test]
fn successful_flush_saves_all_chapters_and_marks_checkpoint_clean() {
    let f = Fixture::new();
    let draft = EditorialDraftManager::default().start(&f.edition).unwrap();
    let second = EditorialDraftManager::default()
        .edit(&f.edition, &draft, draft.chapters[1].id, "Second\n")
        .unwrap();
    let first = EditorialDraftManager::default()
        .edit(&f.edition, &second, second.chapters[0].id, "First\n\n")
        .unwrap();
    let saved = EditorialDraftManager::default()
        .flush(&f.edition, &first)
        .unwrap();
    assert_eq!(f.manuscript(), "First\n\nSecond\n");
    assert!(!saved.is_dirty());
    assert_eq!(
        EditorialDraftStore::load(&f.edition, saved.id).unwrap(),
        saved
    );
}

#[test]
fn stale_checkpoint_edits_cannot_replace_newer_pending_work() {
    let f = Fixture::new();
    let draft = EditorialDraftManager::default().start(&f.edition).unwrap();
    let staged = EditorialDraftManager::default()
        .edit(&f.edition, &draft, draft.chapters[0].id, "Newer edit")
        .unwrap();
    assert!(
        EditorialDraftManager::default()
            .edit(&f.edition, &draft, draft.chapters[0].id, "Stale edit")
            .is_err()
    );
    assert!(
        EditorialDraftManager::default()
            .flush(&f.edition, &draft)
            .is_err()
    );
    assert_eq!(
        EditorialDraftStore::load(&f.edition, staged.id).unwrap(),
        staged
    );
    assert_eq!(f.manuscript(), "");
}

#[test]
fn edit_remains_durable_when_autosave_detects_an_external_change() {
    let f = Fixture::new();
    let draft = EditorialDraftManager::default().start(&f.edition).unwrap();
    fs::write(f.edition.join("manuscript.md"), "External wording").unwrap();
    let staged = EditorialDraftManager::default()
        .edit(
            &f.edition,
            &draft,
            draft.chapters[0].id,
            "Unsaved local wording",
        )
        .unwrap();
    assert!(
        EditorialDraftManager::default()
            .flush(&f.edition, &staged)
            .is_err()
    );
    assert_eq!(f.manuscript(), "External wording");
    assert_eq!(
        EditorialDraftManager::default()
            .texts(
                &f.edition,
                &EditorialDraftStore::load(&f.edition, staged.id).unwrap()
            )
            .unwrap()[0]
            .text,
        "Unsaved local wording"
    );
}

#[test]
fn explicit_refresh_flushes_cleanly_when_no_external_revision_competes() {
    let f = Fixture::new();
    let draft = EditorialDraftManager::default().start(&f.edition).unwrap();
    let staged = EditorialDraftManager::default()
        .edit(&f.edition, &draft, draft.chapters[0].id, "Local wording")
        .unwrap();
    let refreshed = EditorialDraftManager::default()
        .refresh(&f.source, &f.edition, &staged)
        .unwrap();
    assert!(refreshed.review.is_none());
    assert!(!refreshed.checkpoint.is_dirty());
    assert_eq!(f.manuscript(), "Local wording");
}

#[test]
fn refresh_captures_competing_local_external_and_source_snapshots_without_overwriting() {
    let f = Fixture::new();
    let draft = EditorialDraftManager::default().start(&f.edition).unwrap();
    let staged = EditorialDraftManager::default()
        .edit(&f.edition, &draft, draft.chapters[0].id, "Local wording")
        .unwrap();
    fs::write(f.edition.join("manuscript.md"), "External wording").unwrap();
    fs::write(&f.source, "## One\nChanged source\n").unwrap();
    let refreshed = EditorialDraftManager::default()
        .refresh(&f.source, &f.edition, &staged)
        .unwrap();
    let review = refreshed.review.unwrap();
    assert_eq!(review.checkpoint, staged);
    assert!(review.source_changed());
    assert_eq!(
        review.external_manuscript,
        SnapshotId::for_text("External wording")
    );
    assert_eq!(f.manuscript(), "External wording");
    assert_eq!(
        EditorialDraftStore::load_review(&f.edition, review.id).unwrap(),
        review
    );
    assert_eq!(
        EditorialDraftStore::list_reviews(&f.edition).unwrap(),
        vec![review]
    );
}

#[test]
fn external_text_requires_explicit_chapter_assignment_and_never_auto_accepts() {
    let f = Fixture::new();
    let draft = EditorialDraftManager::default().start(&f.edition).unwrap();
    fs::write(
        f.edition.join("manuscript.md"),
        "Renamed heading and text without reliable boundaries",
    )
    .unwrap();
    let refreshed = EditorialDraftManager::default()
        .refresh(&f.source, &f.edition, &draft)
        .unwrap();
    let review = refreshed.review.unwrap();
    assert!(EditorialManager::default().open(&f.edition).is_err());
    let assignments = vec![
        ChapterEdit {
            id: draft.chapters[0].id,
            text: "Renamed heading and text without reliable boundaries".into(),
        },
        ChapterEdit {
            id: draft.chapters[1].id,
            text: "".into(),
        },
    ];
    let resolved = EditorialDraftManager::default()
        .resolve(&f.edition, &draft, review.id, &assignments)
        .unwrap();
    assert!(!resolved.is_dirty());
    let reopened = EditorialManager::default().open(&f.edition).unwrap();
    assert_eq!(reopened.chapters[0].working, assignments[0].text);
    assert!(
        reopened
            .state
            .chapters
            .iter()
            .all(|c| c.acceptances.is_empty())
    );
    assert_eq!(
        EditorialDraftStore::load_review(&f.edition, review.id).unwrap(),
        review
    );
}

#[test]
fn resolution_can_keep_local_text_and_preserves_external_snapshot() {
    let f = Fixture::new();
    let draft = EditorialDraftManager::default().start(&f.edition).unwrap();
    let local = EditorialDraftManager::default()
        .edit(
            &f.edition,
            &draft,
            draft.chapters[0].id,
            "Local chosen wording",
        )
        .unwrap();
    fs::write(f.edition.join("manuscript.md"), "External alternative").unwrap();
    let review = EditorialDraftManager::default()
        .refresh(&f.source, &f.edition, &local)
        .unwrap()
        .review
        .unwrap();
    let edits = EditorialDraftManager::default()
        .texts(&f.edition, &local)
        .unwrap();
    let resolved = EditorialDraftManager::default()
        .resolve(&f.edition, &local, review.id, &edits)
        .unwrap();
    assert_eq!(f.manuscript(), "Local chosen wording");
    assert!(!resolved.is_dirty());
    assert_eq!(
        iriebook::resource_access::editorial_store::EditorialStore::read_snapshot(
            &f.edition,
            &review.external_manuscript
        )
        .unwrap(),
        "External alternative"
    );
}

#[test]
fn newer_local_edits_invalidate_an_existing_refresh_review() {
    let f = Fixture::new();
    let draft = EditorialDraftManager::default().start(&f.edition).unwrap();
    fs::write(f.edition.join("manuscript.md"), "External").unwrap();
    let review = EditorialDraftManager::default()
        .refresh(&f.source, &f.edition, &draft)
        .unwrap()
        .review
        .unwrap();
    let newer = EditorialDraftManager::default()
        .edit(&f.edition, &draft, draft.chapters[0].id, "Newer local")
        .unwrap();
    let edits = EditorialDraftManager::default()
        .texts(&f.edition, &newer)
        .unwrap();
    assert!(
        EditorialDraftManager::default()
            .resolve(&f.edition, &newer, review.id, &edits)
            .is_err()
    );
    assert!(
        EditorialDraftManager::default()
            .resolve(&f.edition, &draft, review.id, &edits)
            .is_err()
    );
    assert_eq!(f.manuscript(), "External");
}

#[test]
fn newer_external_text_invalidates_review_and_preserves_pending_local_draft() {
    let f = Fixture::new();
    let draft = EditorialDraftManager::default().start(&f.edition).unwrap();
    fs::write(f.edition.join("manuscript.md"), "External first").unwrap();
    let review = EditorialDraftManager::default()
        .refresh(&f.source, &f.edition, &draft)
        .unwrap()
        .review
        .unwrap();
    fs::write(f.edition.join("manuscript.md"), "External second").unwrap();
    let edits = EditorialDraftManager::default()
        .texts(&f.edition, &draft)
        .unwrap();
    assert!(
        EditorialDraftManager::default()
            .resolve(&f.edition, &draft, review.id, &edits)
            .is_err()
    );
    assert_eq!(f.manuscript(), "External second");
    assert_eq!(
        EditorialDraftStore::load(&f.edition, draft.id).unwrap(),
        draft
    );
}

#[test]
fn resolution_requires_every_chapter_once_in_source_order() {
    let f = Fixture::new();
    let draft = EditorialDraftManager::default().start(&f.edition).unwrap();
    fs::write(f.edition.join("manuscript.md"), "External").unwrap();
    let review = EditorialDraftManager::default()
        .refresh(&f.source, &f.edition, &draft)
        .unwrap()
        .review
        .unwrap();
    let mut edits = EditorialDraftManager::default()
        .texts(&f.edition, &draft)
        .unwrap();
    edits.reverse();
    assert!(
        EditorialDraftManager::default()
            .resolve(&f.edition, &draft, review.id, &edits)
            .is_err()
    );
    edits.pop();
    assert!(
        EditorialDraftManager::default()
            .resolve(&f.edition, &draft, review.id, &edits)
            .is_err()
    );
    assert_eq!(f.manuscript(), "External");
}

#[test]
fn source_only_refresh_records_staleness_without_adopting_or_accepting_new_source() {
    let f = Fixture::new();
    let draft = EditorialDraftManager::default().start(&f.edition).unwrap();
    fs::write(&f.source, "## One renamed\nNew source body\n").unwrap();
    let refreshed = EditorialDraftManager::default()
        .refresh(&f.source, &f.edition, &draft)
        .unwrap();
    assert!(refreshed.review.unwrap().source_changed());
    assert_eq!(refreshed.checkpoint.baseline.source, draft.baseline.source);
    assert_eq!(f.manuscript(), "");
}

#[test]
fn newer_saved_state_invalidates_review_even_when_external_text_is_unchanged() {
    let f = Fixture::new();
    let draft = EditorialDraftManager::default().start(&f.edition).unwrap();
    fs::write(f.edition.join("manuscript.md"), "External").unwrap();
    let review = EditorialDraftManager::default()
        .refresh(&f.source, &f.edition, &draft)
        .unwrap()
        .review
        .unwrap();
    let state_path = f.edition.join(".iriebook/translation/chapters.json");
    let mut newer = review.observed.clone();
    newer.revision = uuid::Uuid::new_v4();
    fs::write(&state_path, serde_json::to_vec_pretty(&newer).unwrap()).unwrap();
    assert!(
        EditorialDraftManager::default()
            .resolve(
                &f.edition,
                &draft,
                review.id,
                &EditorialDraftManager::default()
                    .texts(&f.edition, &draft)
                    .unwrap()
            )
            .is_err()
    );
    assert_eq!(f.manuscript(), "External");
}

#[test]
fn interrupted_review_resolution_recovers_against_its_external_not_saved_baseline() {
    for manuscript_published in [false, true] {
        let f = Fixture::new();
        let draft = EditorialDraftManager::default().start(&f.edition).unwrap();
        let local = EditorialDraftManager::default()
            .edit(&f.edition, &draft, draft.chapters[0].id, "Chosen local")
            .unwrap();
        fs::write(f.edition.join("manuscript.md"), "Reviewed external").unwrap();
        let review = EditorialDraftManager::default()
            .refresh(&f.source, &f.edition, &local)
            .unwrap()
            .review
            .unwrap();
        let resolved = EditorialDraftManager::default()
            .resolve(
                &f.edition,
                &local,
                review.id,
                &EditorialDraftManager::default()
                    .texts(&f.edition, &local)
                    .unwrap(),
            )
            .unwrap();
        // Recreate the actual crash boundary using the real published outputs.
        let intent = iriebook::utilities::editorial::PendingEditorialWrite {
            format_version: 1,
            previous: Some(review.observed.clone()),
            next: resolved.baseline.clone(),
            observed_manuscript: Some(review.external_manuscript.clone()),
        };
        let folder = f.edition.join(".iriebook/translation");
        fs::write(
            folder.join("chapters.json"),
            serde_json::to_vec_pretty(&review.observed).unwrap(),
        )
        .unwrap();
        fs::write(
            folder.join("pending-editorial.json"),
            serde_json::to_vec_pretty(&intent).unwrap(),
        )
        .unwrap();
        fs::write(
            f.edition.join("manuscript.md"),
            if manuscript_published {
                "Chosen local"
            } else {
                "Reviewed external"
            },
        )
        .unwrap();
        let recovered = EditorialManager::default()
            .recover_interrupted_save(&f.edition)
            .unwrap();
        assert_eq!(recovered.state, resolved.baseline);
        assert_eq!(f.manuscript(), "Chosen local");
    }
}

#[test]
fn malformed_checkpoint_is_not_overwritten_by_a_later_edit() {
    let f = Fixture::new();
    let draft = EditorialDraftManager::default().start(&f.edition).unwrap();
    let path = f
        .edition
        .join(format!(".iriebook/translation/drafts/{}.json", draft.id));
    let content = "{\"format_version\":999}";
    fs::write(&path, content).unwrap();
    assert!(
        EditorialDraftManager::default()
            .edit(&f.edition, &draft, draft.chapters[0].id, "New local")
            .is_err()
    );
    assert_eq!(fs::read_to_string(path).unwrap(), content);
}

#[test]
fn refresh_evidence_survives_real_git_clone_but_local_draft_heads_do_not() {
    use std::process::Command;
    let f = Fixture::new();
    let run = |directory: &std::path::Path, args: &[&str]| {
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
    let root = f._root.path();
    run(root, &["init", "--quiet"]);
    run(root, &["config", "user.name", "Draft test"]);
    run(root, &["config", "user.email", "draft@example.com"]);
    let draft = EditorialDraftManager::default().start(&f.edition).unwrap();
    let local = EditorialDraftManager::default()
        .edit(
            &f.edition,
            &draft,
            draft.chapters[0].id,
            "Portable pending local",
        )
        .unwrap();
    let saved_manuscript = fs::read_to_string(f.edition.join("manuscript.md")).unwrap();
    fs::write(
        f.edition.join("manuscript.md"),
        "Portable external revision",
    )
    .unwrap();
    let review = EditorialDraftManager::default()
        .refresh(&f.source, &f.edition, &local)
        .unwrap()
        .review
        .unwrap();
    // The review preserves the competing revision as immutable evidence. Settle the
    // working manuscript before the Git save, as a clean library is what clones.
    fs::write(f.edition.join("manuscript.md"), &saved_manuscript).unwrap();
    run(root, &["add", "."]);
    run(
        root,
        &["commit", "--quiet", "-m", "test: preserve competing drafts"],
    );
    let destination = TempDir::new().unwrap();
    let clone = destination.path().join("clone");
    run(
        destination.path(),
        &[
            "clone",
            "--quiet",
            root.to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    );
    let edition = clone.join("english");
    // The immutable Refresh review and the snapshots it names travel through Git;
    // the mutable draft head is local working state and stays behind.
    let stored_review = EditorialDraftStore::load_review(&edition, review.id).unwrap();
    assert_eq!(stored_review, review);
    assert_eq!(stored_review.checkpoint, local);
    assert_eq!(
        EditorialStore::read_snapshot(&edition, &stored_review.external_manuscript).unwrap(),
        "Portable external revision"
    );
    assert!(
        !edition
            .join(format!(".iriebook/translation/drafts/{}.json", local.id))
            .exists()
    );
    assert!(EditorialDraftStore::load(&edition, local.id).is_err());
    let opened = EditorialManager::default().open(&edition).unwrap();
    assert_eq!(opened.state, local.baseline);
    assert_eq!(opened.chapters[0].working, "");
    assert_eq!(
        fs::read_to_string(edition.join("manuscript.md")).unwrap(),
        saved_manuscript
    );
    // A clean open starts a fresh head from the committed baseline. The old review
    // remains bound to the retired head, so a new Refresh is captured for this one.
    let reconstructed = EditorialDraftManager::default().start(&edition).unwrap();
    assert_eq!(reconstructed.baseline, local.baseline);
    assert_ne!(reconstructed.id, local.id);
    let retyped = EditorialDraftManager::default()
        .edit(
            &edition,
            &reconstructed,
            reconstructed.chapters[0].id,
            "Portable pending local",
        )
        .unwrap();
    fs::write(edition.join("manuscript.md"), "Portable external revision").unwrap();
    let resumed = EditorialDraftManager::default()
        .refresh(&clone.join("source.md"), &edition, &retyped)
        .unwrap();
    let checkpoint = resumed.checkpoint;
    let resumed_review = resumed.review.unwrap();
    assert_eq!(resumed_review.checkpoint, checkpoint);
    assert_ne!(resumed_review.id, review.id);
    let edits = EditorialDraftManager::default()
        .texts(&edition, &checkpoint)
        .unwrap();
    assert_eq!(edits[0].text, "Portable pending local");
    let resolved = EditorialDraftManager::default()
        .resolve(&edition, &checkpoint, resumed_review.id, &edits)
        .unwrap();
    assert!(!resolved.is_dirty());
    assert_eq!(
        fs::read_to_string(edition.join("manuscript.md")).unwrap(),
        "Portable pending local"
    );
}

fn checkpoint_path(
    f: &Fixture,
    id: iriebook::utilities::editorial_drafts::EditorialToken,
) -> PathBuf {
    f.edition
        .join(".iriebook/translation/drafts")
        .join(format!("{id}.json"))
}

#[test]
fn identical_acknowledgment_keeps_the_revision_and_rewrites_nothing() {
    let f = Fixture::new();
    let drafts = EditorialDraftManager::default();
    let started = drafts.start(&f.edition).unwrap();
    let saved = drafts
        .edit(
            &f.edition,
            &started,
            started.chapters[0].id,
            "Settled wording\n",
        )
        .unwrap();
    let path = checkpoint_path(&f, saved.id);
    let before = fs::read(&path).unwrap();
    // A mounted editor acknowledges its whole buffer on every settlement, including
    // when it typed nothing. That must not mint a revision or rewrite tracked state.
    let again = drafts
        .edit(
            &f.edition,
            &saved,
            saved.chapters[0].id,
            "Settled wording\n",
        )
        .unwrap();
    assert_eq!(again.revision, saved.revision);
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(f.manuscript(), "");
}

#[test]
fn flushing_a_clean_checkpoint_keeps_its_revision_and_files() {
    let f = Fixture::new();
    let drafts = EditorialDraftManager::default();
    let started = drafts.start(&f.edition).unwrap();
    let path = checkpoint_path(&f, started.id);
    let before = fs::read(&path).unwrap();
    let flushed = drafts.flush(&f.edition, &started).unwrap();
    assert_eq!(flushed.revision, started.revision);
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(f.manuscript(), "");
}

#[test]
fn a_repeated_flush_after_saving_does_not_advance_the_revision() {
    let f = Fixture::new();
    let drafts = EditorialDraftManager::default();
    let started = drafts.start(&f.edition).unwrap();
    let edited = drafts
        .edit(&f.edition, &started, started.chapters[0].id, "Saved\n")
        .unwrap();
    let saved = drafts.flush(&f.edition, &edited).unwrap();
    assert_ne!(saved.revision, edited.revision);
    assert_eq!(f.manuscript(), "Saved\n");
    let path = checkpoint_path(&f, saved.id);
    let before = fs::read(&path).unwrap();
    let repeated = drafts.flush(&f.edition, &saved).unwrap();
    assert_eq!(repeated.revision, saved.revision);
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(f.manuscript(), "Saved\n");
}

#[test]
fn acceptance_always_records_and_advances_even_without_new_wording() {
    let f = Fixture::new();
    let drafts = EditorialDraftManager::default();
    let started = drafts.start(&f.edition).unwrap();
    let chapter = started.chapters[0].id;
    let saved = drafts
        .edit(&f.edition, &started, chapter, "Accepted\n")
        .unwrap();
    let saved = drafts.flush(&f.edition, &saved).unwrap();
    let accepted = drafts.accept(&f.edition, &saved, chapter).unwrap();
    assert_ne!(accepted.revision, saved.revision);
    assert_eq!(accepted.baseline.chapters[0].acceptances.len(), 1);
    // Re-accepting identical wording is still a new editorial record, never a no-op.
    let twice = drafts.accept(&f.edition, &accepted, chapter).unwrap();
    assert_ne!(twice.revision, accepted.revision);
    assert_eq!(twice.baseline.chapters[0].acceptances.len(), 2);
}

#[test]
fn an_external_pull_is_refused_even_when_the_acknowledgment_changes_nothing() {
    let f = Fixture::new();
    let drafts = EditorialDraftManager::default();
    let started = drafts.start(&f.edition).unwrap();
    // A session-free pull replaces the canonical manuscript behind this checkpoint.
    fs::write(f.edition.join("manuscript.md"), "Pulled wording\n").unwrap();
    let error = drafts.flush(&f.edition, &started).unwrap_err();
    assert!(
        format!("{error:#}").contains("Refresh and reconcile"),
        "{error:#}"
    );
    assert_eq!(f.manuscript(), "Pulled wording\n");
}
