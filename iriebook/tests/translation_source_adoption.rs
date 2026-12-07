use iriebook::{
    managers::{
        editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager,
        source_coverage::SourceCoverageManager, source_structure::SourceStructureManager,
        translation_source_update::TranslationSourceUpdateManager,
    },
    resource_access::{editorial_drafts::EditorialDraftStore, translation_store::TranslationStore},
    utilities::{
        editorial_drafts::DraftCheckpoint, source_structure::SourceSectionAssignment,
        translation::EditionManifest,
    },
};
use std::{fs, path::PathBuf};

const ORIGINAL: &str = "## One\nFirst\n\n## Two\nSecond\n";

struct Fixture {
    _root: tempfile::TempDir,
    source: PathBuf,
    edition: PathBuf,
    draft: DraftCheckpoint,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source.md");
        fs::write(&source, ORIGINAL).unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = root.path().join("edition");
        fs::create_dir(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        let manager = EditorialManager::default();
        let initial = manager.initialize(&source, &edition).unwrap();
        let first = manager
            .save_chapter(
                &edition,
                &initial.state,
                initial.state.chapters[0].id,
                "First wording\r\n\r\n",
            )
            .unwrap();
        let second = manager
            .save_chapter(
                &edition,
                &first.state,
                first.state.chapters[1].id,
                "Second wording 🦇\n",
            )
            .unwrap();
        manager
            .accept_chapter(&edition, &second.state, first.state.chapters[0].id)
            .unwrap();
        let draft = EditorialDraftManager::default().start(&edition).unwrap();
        Self {
            _root: root,
            source,
            edition,
            draft,
        }
    }

    fn refresh(&mut self, source: &str) -> uuid::Uuid {
        fs::write(&self.source, source).unwrap();
        let result = EditorialDraftManager::default()
            .refresh(&self.source, &self.edition, &self.draft)
            .unwrap();
        self.draft = result.checkpoint;
        result.review.unwrap().id
    }
}

#[test]
fn explicit_adoption_reorders_ids_and_adds_empty_chapters_without_advancing_coverage() {
    let mut f = Fixture::new();
    let baseline = f.draft.baseline.clone();
    let first = baseline.chapters[0].id;
    let second = baseline.chapters[1].id;
    let review =
        f.refresh("## Two renamed\nSecond changed\n\n## New\nNou\n\n## One renamed\nFirst\n\n");
    let assignments = vec![
        choice(0, Some(second)),
        choice(1, None),
        choice(2, Some(first)),
    ];
    let adopted = SourceStructureManager::default()
        .adopt(&f.edition, &f.draft, review, &assignments)
        .unwrap();
    assert_eq!(adopted.baseline.source, baseline.source);
    assert_eq!(adopted.chapters[0].id, second);
    assert_eq!(adopted.chapters[2].id, first);
    assert_eq!(adopted.baseline.chapters[2], baseline.chapters[0]);
    assert_eq!(adopted.baseline.chapters[0], baseline.chapters[1]);
    assert!(adopted.baseline.chapters[1].acceptances.is_empty());
    let observed = adopted.baseline.source_structure.as_ref().unwrap();
    assert_eq!(observed.review_id, review);
    assert_eq!(observed.chapters.len(), 3);
    assert!(observed.retained.is_empty());
    assert!(!adopted.is_dirty());
    let reopened = EditorialManager::default().open(&f.edition).unwrap();
    assert_eq!(reopened.state, adopted.baseline);
    assert_eq!(reopened.chapters[1].working, "");
    assert_eq!(
        reopened.chapters[0].source,
        "## Two renamed\nSecond changed\n\n"
    );
    assert!(reopened.chapters[0].observed_source_differs);
    assert!(!reopened.chapters[1].observed_source_differs);
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "Second wording 🦇\nFirst wording\r\n\r\n"
    );
    // Accepting the old wording does not claim the newly observed source covered.
    let accepted = EditorialManager::default()
        .accept_chapter(&f.edition, &reopened.state, second)
        .unwrap();
    let evidence = accepted.state.chapters[0].acceptances.last().unwrap();
    assert_eq!(evidence.source_manuscript, baseline.source);
    assert_eq!(evidence.source, baseline.chapters[1].source);
    assert!(accepted.chapters[0].observed_source_differs);
    assert!(
        EditorialDraftStore::load_review(&f.edition, review)
            .unwrap()
            .source_changed()
    );
}

fn choice(
    section_index: usize,
    previous: Option<iriebook::utilities::translation_chapters::ChapterId>,
) -> SourceSectionAssignment {
    SourceSectionAssignment {
        section_index,
        previous,
    }
}

#[test]
fn deleted_chapters_remain_retained_with_wording_and_acceptance_and_in_publication() {
    let mut f = Fixture::new();
    let baseline = f.draft.baseline.clone();
    let review = f.refresh("## Two\nSecond\n");
    let adopted = SourceStructureManager::default()
        .adopt(
            &f.edition,
            &f.draft,
            review,
            &[choice(0, Some(baseline.chapters[1].id))],
        )
        .unwrap();
    let structure = adopted.baseline.source_structure.as_ref().unwrap();
    assert_eq!(structure.retained[0].id, baseline.chapters[0].id);
    assert_eq!(adopted.baseline.chapters[1], baseline.chapters[0]);
    let reopened = EditorialManager::default().open(&f.edition).unwrap();
    assert!(reopened.chapters[1].retained);
    assert!(!reopened.chapters[0].retained);
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "Second wording 🦇\nFirst wording\r\n\r\n"
    );
}

#[test]
fn adoption_refuses_changed_checkpoint_or_external_translation_without_writing() {
    let mut f = Fixture::new();
    let review = f.refresh("## One\nChanged\n\n## Two\nSecond\n");
    let assignments = vec![
        choice(0, Some(f.draft.chapters[0].id)),
        choice(1, Some(f.draft.chapters[1].id)),
    ];
    let before = fs::read(f.edition.join(".iriebook/translation/chapters.json")).unwrap();
    fs::write(f.edition.join("manuscript.md"), "External translation").unwrap();
    assert!(
        SourceStructureManager::default()
            .adopt(&f.edition, &f.draft, review, &assignments)
            .is_err()
    );
    assert_eq!(
        fs::read(f.edition.join(".iriebook/translation/chapters.json")).unwrap(),
        before
    );
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "External translation"
    );
}

#[test]
fn stale_local_edits_and_incomplete_duplicate_unknown_choices_cannot_adopt() {
    let mut f = Fixture::new();
    let review = f.refresh("## One\nChanged\n\n## Two\nSecond\n");
    let first = f.draft.chapters[0].id;
    let second = f.draft.chapters[1].id;
    let unknown = iriebook::utilities::translation_chapters::ChapterId::new();
    let before = fs::read(f.edition.join(".iriebook/translation/chapters.json")).unwrap();
    for invalid in [
        vec![],
        vec![choice(0, Some(first))],
        vec![choice(0, Some(first)), choice(1, Some(first))],
        vec![choice(0, Some(unknown)), choice(1, Some(second))],
    ] {
        assert!(
            SourceStructureManager::default()
                .adopt(&f.edition, &f.draft, review, &invalid)
                .is_err()
        );
    }
    let edited = EditorialDraftManager::default()
        .edit(&f.edition, &f.draft, first, "Pending input")
        .unwrap();
    let choices = [choice(0, Some(first)), choice(1, Some(second))];
    assert!(
        SourceStructureManager::default()
            .adopt(&f.edition, &f.draft, review, &choices)
            .is_err()
    );
    assert!(
        SourceStructureManager::default()
            .adopt(&f.edition, &edited, review, &choices)
            .is_err()
    );
    assert_eq!(
        fs::read(f.edition.join(".iriebook/translation/chapters.json")).unwrap(),
        before
    );
    assert_eq!(
        EditorialDraftStore::load(&f.edition, edited.id).unwrap(),
        edited
    );
}

#[test]
fn subsequent_refresh_uses_adopted_source_evidence_and_keeps_new_identity_on_rename() {
    let mut f = Fixture::new();
    let first = f.draft.chapters[0].id;
    let second = f.draft.chapters[1].id;
    let review = f.refresh("## Two\nSecond\n\n## New\nNou\n\n## One\nFirst\n\n");
    f.draft = SourceStructureManager::default()
        .adopt(
            &f.edition,
            &f.draft,
            review,
            &[
                choice(0, Some(second)),
                choice(1, None),
                choice(2, Some(first)),
            ],
        )
        .unwrap();
    let added = f.draft.chapters[1].id;
    let captured = f
        .draft
        .baseline
        .source_structure
        .as_ref()
        .unwrap()
        .source
        .clone();
    let review = f.refresh("## New renamed\nNou\n\n## One\nFirst\n\n## Two\nSecond\n\n");
    let preview = SourceStructureManager::default()
        .preview(&f.edition, &f.draft, review)
        .unwrap();
    assert_eq!(preview.captured_source, captured);
    assert_eq!(preview.alignment.matches[0].id, added);
    assert_eq!(preview.alignment.matches[1].id, first);
    assert_eq!(preview.alignment.matches[2].id, second);
    let adopted = SourceStructureManager::default()
        .adopt(
            &f.edition,
            &f.draft,
            review,
            &[
                choice(0, Some(added)),
                choice(1, Some(first)),
                choice(2, Some(second)),
            ],
        )
        .unwrap();
    assert_eq!(adopted.chapters[0].id, added);
    assert_eq!(
        adopted.baseline.chapters[0].captured_manuscript,
        f.draft.baseline.chapters[1].captured_manuscript
    );
}

#[test]
fn newly_inserted_chapter_is_editable_and_acceptance_uses_its_own_capture() {
    let mut f = Fixture::new();
    let first = f.draft.chapters[0].id;
    let second = f.draft.chapters[1].id;
    let review = f.refresh(&format!("{ORIGINAL}\n## New\nNew source\n"));
    let adopted = SourceStructureManager::default()
        .adopt(
            &f.edition,
            &f.draft,
            review,
            &[
                choice(0, Some(first)),
                choice(1, Some(second)),
                choice(2, None),
            ],
        )
        .unwrap();
    let added = adopted.chapters[2].id;
    assert!(
        EditorialDraftManager::default()
            .accept(&f.edition, &adopted, added)
            .is_err()
    );
    let edited = EditorialDraftManager::default()
        .edit(&f.edition, &adopted, added, "New translation\n")
        .unwrap();
    let accepted = EditorialDraftManager::default()
        .accept(&f.edition, &edited, added)
        .unwrap();
    let chapter = &accepted.baseline.chapters[2];
    assert_eq!(
        chapter.acceptances[0].source_manuscript,
        chapter.captured_manuscript.clone().unwrap()
    );
    assert_ne!(
        chapter.acceptances[0].source_manuscript,
        accepted.baseline.source
    );
    assert_eq!(chapter.acceptances[0].source, chapter.source);
    assert_eq!(
        accepted.baseline.chapters[0].acceptances,
        adopted.baseline.chapters[0].acceptances
    );
    assert_eq!(
        EditorialManager::default().open(&f.edition).unwrap().state,
        accepted.baseline
    );
}

#[test]
fn retained_identity_can_be_explicitly_restored_without_losing_old_evidence() {
    let mut f = Fixture::new();
    let original = f.draft.baseline.clone();
    let first = original.chapters[0].id;
    let second = original.chapters[1].id;
    let review = f.refresh("## Two\nSecond\n");
    f.draft = SourceStructureManager::default()
        .adopt(&f.edition, &f.draft, review, &[choice(0, Some(second))])
        .unwrap();
    let review = f.refresh("## One renamed\nFirst\n\n## Two\nSecond\n");
    let restored = SourceStructureManager::default()
        .adopt(
            &f.edition,
            &f.draft,
            review,
            &[choice(0, Some(first)), choice(1, Some(second))],
        )
        .unwrap();
    assert!(
        restored
            .baseline
            .source_structure
            .as_ref()
            .unwrap()
            .retained
            .is_empty()
    );
    assert_eq!(restored.baseline.chapters, original.chapters);
}

#[test]
fn adoption_is_pinned_to_explicit_refresh_not_a_later_unobserved_source_edit() {
    let mut f = Fixture::new();
    let review = f.refresh("## Reviewed\nOne section\n");
    let reviewed_source = EditorialDraftStore::load_review(&f.edition, review)
        .unwrap()
        .external_source;
    fs::write(&f.source, "## Unobserved\nMust wait for Refresh\n").unwrap();
    let adopted = SourceStructureManager::default()
        .adopt(
            &f.edition,
            &f.draft,
            review,
            &[choice(0, Some(f.draft.chapters[0].id))],
        )
        .unwrap();
    assert_eq!(
        adopted.baseline.source_structure.as_ref().unwrap().source,
        reviewed_source
    );
    assert_eq!(
        fs::read_to_string(&f.source).unwrap(),
        "## Unobserved\nMust wait for Refresh\n"
    );
}

#[test]
fn corrupt_observed_partition_blocks_open_and_preserves_manifest() {
    let mut f = Fixture::new();
    let review = f.refresh("## One changed\nFirst\n\n## Two\nSecond\n");
    let adopted = SourceStructureManager::default()
        .adopt(
            &f.edition,
            &f.draft,
            review,
            &[
                choice(0, Some(f.draft.chapters[0].id)),
                choice(1, Some(f.draft.chapters[1].id)),
            ],
        )
        .unwrap();
    let mut corrupt = adopted.baseline;
    corrupt.source_structure.as_mut().unwrap().chapters[0].source = corrupt.source.clone();
    let path = f.edition.join(".iriebook/translation/chapters.json");
    fs::write(&path, serde_json::to_vec_pretty(&corrupt).unwrap()).unwrap();
    let before = fs::read(&path).unwrap();
    assert!(EditorialManager::default().open(&f.edition).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn all_three_interrupted_adoption_windows_recover_without_replaying_old_checkpoint() {
    for window in 0..3 {
        let mut f = Fixture::new();
        let review = f.refresh("## Two\nSecond\n\n## New\nAdded\n");
        let previous = f.draft.clone();
        let state_path = f.edition.join(".iriebook/translation/chapters.json");
        let manuscript_path = f.edition.join("manuscript.md");
        let draft_path = f
            .edition
            .join(format!(".iriebook/translation/drafts/{}.json", previous.id));
        let state_before = fs::read(&state_path).unwrap();
        let manuscript_before = fs::read(&manuscript_path).unwrap();
        let draft_before = fs::read(&draft_path).unwrap();
        let adopted = SourceStructureManager::default()
            .adopt(
                &f.edition,
                &previous,
                review,
                &[choice(0, Some(previous.chapters[1].id)), choice(1, None)],
            )
            .unwrap();
        let manuscript_after = fs::read(&manuscript_path).unwrap();
        fs::write(&state_path, state_before).unwrap();
        fs::write(&manuscript_path, manuscript_before).unwrap();
        fs::write(&draft_path, draft_before).unwrap();
        EditorialManager::default()
            .prepare_save(&f.edition, Some(&previous.baseline), &adopted.baseline, &[])
            .unwrap();
        if window >= 1 {
            fs::write(&manuscript_path, &manuscript_after).unwrap();
        }
        if window >= 2 {
            fs::write(
                &state_path,
                serde_json::to_vec_pretty(&adopted.baseline).unwrap(),
            )
            .unwrap();
        }
        let recovered = EditorialManager::default()
            .recover_interrupted_save(&f.edition)
            .unwrap();
        assert_eq!(recovered.state, adopted.baseline);
        assert_eq!(fs::read(&manuscript_path).unwrap(), manuscript_after);
        assert_eq!(
            EditorialDraftStore::load(&f.edition, previous.id).unwrap(),
            previous
        );
        assert!(
            EditorialDraftManager::default()
                .flush(&f.edition, &previous)
                .is_err()
        );
    }
}

#[test]
fn dirty_competing_review_cannot_smuggle_pending_wording_into_adoption() {
    let mut f = Fixture::new();
    f.draft = EditorialDraftManager::default()
        .edit(
            &f.edition,
            &f.draft,
            f.draft.chapters[0].id,
            "Pending input",
        )
        .unwrap();
    fs::write(f.edition.join("manuscript.md"), "Competing translation").unwrap();
    let review = f.refresh("## One renamed\nFirst\n\n## Two\nSecond\n");
    let before = f.draft.clone();
    assert!(
        SourceStructureManager::default()
            .adopt(
                &f.edition,
                &f.draft,
                review,
                &[
                    choice(0, Some(f.draft.chapters[0].id)),
                    choice(1, Some(f.draft.chapters[1].id))
                ]
            )
            .is_err()
    );
    assert_eq!(
        EditorialDraftStore::load(&f.edition, before.id).unwrap(),
        before
    );
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "Competing translation"
    );
}

#[test]
fn opening_and_no_heading_adoptions_preserve_exact_source_and_retained_text() {
    for source in [
        "Opening é 🦇\r\n\r\n## New\r\nSource\r\n",
        "No headings 🦇\r\n",
    ] {
        let mut f = Fixture::new();
        let review = f.refresh(source);
        let count = if source.contains("##") { 2 } else { 1 };
        let choices: Vec<_> = (0..count).map(|index| choice(index, None)).collect();
        let adopted = SourceStructureManager::default()
            .adopt(&f.edition, &f.draft, review, &choices)
            .unwrap();
        let opened = EditorialManager::default().open(&f.edition).unwrap();
        assert_eq!(
            opened.chapters[..count]
                .iter()
                .map(|chapter| chapter.source.as_str())
                .collect::<String>(),
            source
        );
        assert!(
            opened.chapters[..count]
                .iter()
                .all(|chapter| chapter.working.is_empty())
        );
        assert!(
            opened.chapters[count..]
                .iter()
                .all(|chapter| chapter.retained)
        );
        assert_eq!(
            adopted
                .baseline
                .source_structure
                .as_ref()
                .unwrap()
                .retained
                .len(),
            2
        );
        assert_eq!(
            fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
            "First wording\r\n\r\nSecond wording 🦇\n"
        );
    }
}

#[test]
fn adopted_state_and_next_correspondence_rebuild_after_real_git_clone_without_local_heads() {
    let mut f = Fixture::new();
    let review = f.refresh("## Two\nSecond\n\n## Added\nNew source\n");
    let adopted = SourceStructureManager::default()
        .adopt(
            &f.edition,
            &f.draft,
            review,
            &[choice(0, Some(f.draft.chapters[1].id)), choice(1, None)],
        )
        .unwrap();
    f.draft = adopted.clone();
    let next_review = f.refresh("## Added renamed\nNew source\n\n## Two\nSecond\n");
    let preview = SourceStructureManager::default()
        .preview(&f.edition, &f.draft, next_review)
        .unwrap();
    let git = |directory: &std::path::Path, args: &[&str]| {
        let result = std::process::Command::new("git")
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
    git(root, &["init", "--quiet"]);
    git(root, &["config", "user.name", "Adoption test"]);
    git(root, &["config", "user.email", "adoption@example.com"]);
    git(root, &["add", "."]);
    git(
        root,
        &["commit", "--quiet", "-m", "test: preserve source adoption"],
    );
    let destination = tempfile::tempdir().unwrap();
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
    let edition = clone.join("edition");
    // Adopted source structure and immutable Refresh evidence travel; the adopted
    // branch head itself does not.
    let stored_review = EditorialDraftStore::load_review(&edition, next_review).unwrap();
    assert_eq!(stored_review.checkpoint, adopted);
    assert!(
        !edition
            .join(format!(".iriebook/translation/drafts/{}.json", adopted.id))
            .exists()
    );
    assert!(EditorialDraftStore::load(&edition, adopted.id).is_err());
    let opened = EditorialManager::default().open(&edition).unwrap();
    assert_eq!(opened.state, adopted.baseline);
    assert_eq!(opened.chapters[0].working, "Second wording 🦇\n");
    assert_eq!(opened.chapters[1].working, "");
    // A fresh head starts from the committed adopted state. Re-observing the
    // cloned source gives a new review bound to that head.
    let reconstructed = EditorialDraftManager::default().start(&edition).unwrap();
    assert_eq!(reconstructed.baseline, adopted.baseline);
    assert_ne!(reconstructed.id, adopted.id);
    let refreshed = EditorialDraftManager::default()
        .refresh(&clone.join("source.md"), &edition, &reconstructed)
        .unwrap();
    let checkpoint = refreshed.checkpoint;
    let resumed_review = refreshed.review.unwrap();
    let after = SourceStructureManager::default()
        .preview(&edition, &checkpoint, resumed_review.id)
        .unwrap();
    assert_ne!(after.review_id, preview.review_id);
    assert_eq!(after.captured_source, preview.captured_source);
    assert_eq!(after.external_source, preview.external_source);
    assert_eq!(after.source, preview.source);
    assert_eq!(after.previous, preview.previous);
    assert_eq!(after.alignment, preview.alignment);
}

#[test]
fn retained_reference_heading_keeps_the_full_markdown_context_for_later_alignment() {
    let mut f = Fixture::new();
    let first = f.draft.chapters[0].id;
    let second = f.draft.chapters[1].id;
    let review = f.refresh("## [One][name]\nFirst\n\n## Two\nSecond\n\n[name]: /author\n");
    f.draft = SourceStructureManager::default()
        .adopt(
            &f.edition,
            &f.draft,
            review,
            &[choice(0, Some(first)), choice(1, Some(second))],
        )
        .unwrap();
    let review = f.refresh("## Two\nSecond\n\n[name]: /author\n");
    f.draft = SourceStructureManager::default()
        .adopt(&f.edition, &f.draft, review, &[choice(0, Some(second))])
        .unwrap();
    EditorialManager::default().open(&f.edition).unwrap();
    let review = f.refresh("## [Restored][name]\nFirst\n\n## Two\nSecond\n\n[name]: /author\n");
    let preview = SourceStructureManager::default()
        .preview(&f.edition, &f.draft, review)
        .unwrap();
    assert_eq!(preview.alignment.matches[0].id, first);
}

#[test]
fn a_retained_chapter_can_be_retired_and_restored_without_losing_history() {
    let mut f = Fixture::new();
    let baseline = f.draft.baseline.clone();
    let review = f.refresh("## Two\nSecond\n");
    let adopted = SourceStructureManager::default()
        .adopt(
            &f.edition,
            &f.draft,
            review,
            &[choice(0, Some(baseline.chapters[1].id))],
        )
        .unwrap();
    let retained_id = baseline.chapters[0].id;
    let workspace = EditorialManager::default().open(&f.edition).unwrap();
    assert_eq!(
        workspace
            .state
            .observed_descriptor(retained_id)
            .map(|(_, retained)| retained),
        Some(true)
    );
    let retired = TranslationSourceUpdateManager::default()
        .set_retired(&f.edition, &workspace.state, retained_id, true)
        .unwrap();
    let chapter = retired
        .state
        .chapters
        .iter()
        .find(|chapter| chapter.id == retained_id)
        .unwrap();
    assert!(chapter.retired);
    assert!(!chapter.acceptances.is_empty());
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "Second wording 🦇\n"
    );
    assert!(
        EditorialManager::default()
            .accept_chapter(&f.edition, &retired.state, retained_id)
            .is_err()
    );
    let projection = SourceCoverageManager::default()
        .project(&f.edition)
        .unwrap();
    assert_eq!(projection.retained().count(), 0);
    assert!(
        projection
            .chapters
            .iter()
            .any(|chapter| chapter.chapter == retained_id && chapter.retired)
    );

    let restored = TranslationSourceUpdateManager::default()
        .set_retired(&f.edition, &retired.state, retained_id, false)
        .unwrap();
    assert!(
        !restored
            .state
            .chapters
            .iter()
            .find(|chapter| chapter.id == retained_id)
            .unwrap()
            .retired
    );
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "Second wording 🦇\nFirst wording\r\n\r\n"
    );
    let _ = adopted;
}

#[test]
fn a_retired_chapter_that_becomes_active_again_can_be_restored() {
    let mut f = Fixture::new();
    let baseline = f.draft.baseline.clone();
    let retained_id = baseline.chapters[0].id;
    let active_id = baseline.chapters[1].id;
    let review = f.refresh("## Two\nSecond\n");
    let adopted = SourceStructureManager::default()
        .adopt(&f.edition, &f.draft, review, &[choice(0, Some(active_id))])
        .unwrap();
    f.draft = adopted;
    let workspace = EditorialManager::default().open(&f.edition).unwrap();
    TranslationSourceUpdateManager::default()
        .set_retired(&f.edition, &workspace.state, retained_id, true)
        .unwrap();
    f.draft = EditorialDraftManager::default().start(&f.edition).unwrap();
    let review = f.refresh("## One again\nFirst\n\n## Two\nSecond\n");
    let reactivated = SourceStructureManager::default()
        .adopt(
            &f.edition,
            &f.draft,
            review,
            &[choice(0, Some(retained_id)), choice(1, Some(active_id))],
        )
        .unwrap();
    let chapter = reactivated
        .baseline
        .chapters
        .iter()
        .find(|chapter| chapter.id == retained_id)
        .unwrap();
    assert!(chapter.retired);
    assert_eq!(
        reactivated
            .baseline
            .observed_descriptor(retained_id)
            .map(|(_, retained)| retained),
        Some(false)
    );
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "Second wording 🦇\n"
    );
    let projection = SourceCoverageManager::default()
        .project(&f.edition)
        .unwrap();
    assert!(
        projection
            .retired()
            .any(|chapter| chapter.chapter == retained_id)
    );
    assert!(
        !projection
            .affected()
            .any(|chapter| chapter.chapter == retained_id)
    );

    let restored = TranslationSourceUpdateManager::default()
        .set_retired(&f.edition, &reactivated.baseline, retained_id, false)
        .unwrap();
    assert!(
        !restored
            .state
            .chapters
            .iter()
            .find(|chapter| chapter.id == retained_id)
            .unwrap()
            .retired
    );
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "First wording\r\n\r\nSecond wording 🦇\n"
    );
}
