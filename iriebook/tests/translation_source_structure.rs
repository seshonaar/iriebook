use iriebook::{
    managers::{
        editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager,
        source_structure::SourceStructureManager,
    },
    resource_access::{
        editorial_drafts::EditorialDraftStore, editorial_store::EditorialStore,
        translation_store::TranslationStore,
    },
    utilities::{
        editorial_drafts::DraftCheckpoint, source_structure::SourceSectionAssignment,
        translation::EditionManifest,
    },
};
use std::{fs, path::PathBuf};
use tempfile::TempDir;

const ORIGINAL: &str = "## One\nFirst body\n\n## Two\nSecond body\n\n";

struct Fixture {
    _root: TempDir,
    source: PathBuf,
    edition: PathBuf,
    draft: DraftCheckpoint,
}

impl Fixture {
    fn new() -> Self {
        Self::with_source(ORIGINAL)
    }

    fn with_source(text: &str) -> Self {
        let root = TempDir::new().unwrap();
        let source = root.path().join("source.md");
        fs::write(&source, text).unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = root.path().join("english");
        fs::create_dir(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        let opened = EditorialManager::default()
            .initialize(&source, &edition)
            .unwrap();
        let id = opened.state.chapters[0].id;
        let saved = EditorialManager::default()
            .save_chapter(&edition, &opened.state, id, "Accepted first wording\n")
            .unwrap();
        EditorialManager::default()
            .accept_chapter(&edition, &saved.state, id)
            .unwrap();
        let draft = EditorialDraftManager::default().start(&edition).unwrap();
        Self {
            _root: root,
            source,
            edition,
            draft,
        }
    }

    fn refresh(&mut self, text: &str) -> uuid::Uuid {
        fs::write(&self.source, text).unwrap();
        let result = EditorialDraftManager::default()
            .refresh(&self.source, &self.edition, &self.draft)
            .unwrap();
        self.draft = result.checkpoint;
        result.review.unwrap().id
    }
}

#[test]
fn persisted_ids_survive_heading_rename_and_reorder_without_changing_coverage() {
    let mut f = Fixture::new();
    let review_id = f.refresh("## Two renamed\nSecond body\n\n## One renamed\nFirst body\n\n");
    let before = fs::read(f.edition.join(".iriebook/translation/chapters.json")).unwrap();
    let preview = SourceStructureManager::default()
        .preview(&f.edition, &f.draft, review_id)
        .unwrap();
    assert_eq!(preview.alignment.matches[0].id, f.draft.chapters[1].id);
    assert_eq!(preview.alignment.matches[1].id, f.draft.chapters[0].id);
    assert!(preview.alignment.unresolved_previous.is_empty());
    assert_eq!(
        preview.previous[0].chapter.acceptances,
        f.draft.baseline.chapters[0].acceptances
    );
    assert_eq!(preview.previous[0].saved, "Accepted first wording\n");
    assert_eq!(
        before,
        fs::read(f.edition.join(".iriebook/translation/chapters.json")).unwrap()
    );
    assert_eq!(
        EditorialManager::default()
            .open(&f.edition)
            .unwrap()
            .state
            .source,
        f.draft.baseline.source
    );
    assert_eq!(
        preview,
        SourceStructureManager::default()
            .preview(&f.edition, &f.draft, review_id)
            .unwrap()
    );
}

#[test]
fn insertion_is_proposed_as_new_without_allocating_unstable_ids_or_copying_source() {
    let mut f = Fixture::new();
    let review_id = f.refresh(&format!("{ORIGINAL}## Three\nThird body\n"));
    let preview = SourceStructureManager::default()
        .preview(&f.edition, &f.draft, review_id)
        .unwrap();
    assert_eq!(preview.alignment.new_sections, vec![2]);
    assert_eq!(preview.alignment.matches.len(), 2);
    assert_eq!(
        preview,
        SourceStructureManager::default()
            .preview(&f.edition, &f.draft, review_id)
            .unwrap()
    );
    let assignments = vec![
        SourceSectionAssignment {
            section_index: 0,
            previous: Some(f.draft.chapters[0].id),
        },
        SourceSectionAssignment {
            section_index: 1,
            previous: Some(f.draft.chapters[1].id),
        },
        SourceSectionAssignment {
            section_index: 2,
            previous: None,
        },
    ];
    let plan = SourceStructureManager::default()
        .plan(&f.edition, &f.draft, review_id, &assignments)
        .unwrap();
    assert!(plan.correspondence.retained_previous.is_empty());
    assert_eq!(plan.correspondence.assignments, assignments);
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "Accepted first wording\n"
    );
}

#[test]
fn removed_chapters_and_their_accepted_wording_remain_explicitly_retained() {
    let mut f = Fixture::new();
    let review_id = f.refresh("## Two\nSecond body\n\n");
    let preview = SourceStructureManager::default()
        .preview(&f.edition, &f.draft, review_id)
        .unwrap();
    assert_eq!(
        preview.alignment.unresolved_previous,
        vec![f.draft.chapters[0].id]
    );
    let plan = SourceStructureManager::default()
        .plan(
            &f.edition,
            &f.draft,
            review_id,
            &[SourceSectionAssignment {
                section_index: 0,
                previous: Some(f.draft.chapters[1].id),
            }],
        )
        .unwrap();
    assert_eq!(
        plan.correspondence.retained_previous,
        vec![f.draft.chapters[0].id]
    );
    assert_eq!(preview.previous[0].chapter.acceptances.len(), 1);
    assert_eq!(
        EditorialDraftStore::load(&f.edition, f.draft.id).unwrap(),
        f.draft
    );
}

#[test]
fn body_edits_and_splits_require_explicit_correspondence_without_heading_guessing() {
    let mut f = Fixture::new();
    let review_id =
        f.refresh("## One\nFirst body changed\n\n## Split\nRemainder\n\n## Two\nSecond body\n\n");
    let preview = SourceStructureManager::default()
        .preview(&f.edition, &f.draft, review_id)
        .unwrap();
    assert_eq!(
        preview.alignment.unresolved_previous,
        vec![f.draft.chapters[0].id]
    );
    assert_eq!(preview.alignment.unresolved_sections, vec![0, 1]);
    assert!(preview.alignment.new_sections.is_empty());
    let assignments = vec![
        SourceSectionAssignment {
            section_index: 0,
            previous: Some(f.draft.chapters[0].id),
        },
        SourceSectionAssignment {
            section_index: 1,
            previous: None,
        },
        SourceSectionAssignment {
            section_index: 2,
            previous: Some(f.draft.chapters[1].id),
        },
    ];
    let plan = SourceStructureManager::default()
        .plan(&f.edition, &f.draft, review_id, &assignments)
        .unwrap();
    assert_eq!(plan.review_id, review_id);
    assert_eq!(plan.checkpoint_revision, f.draft.revision);
    assert!(plan.correspondence.retained_previous.is_empty());
}

#[test]
fn one_old_identity_cannot_silently_supply_two_split_sections() {
    let mut f = Fixture::new();
    let review_id = f.refresh("## One\nChanged\n\n## Split\nRemainder\n");
    let assignments = vec![
        SourceSectionAssignment {
            section_index: 0,
            previous: Some(f.draft.chapters[0].id),
        },
        SourceSectionAssignment {
            section_index: 1,
            previous: Some(f.draft.chapters[0].id),
        },
    ];
    assert!(
        SourceStructureManager::default()
            .plan(&f.edition, &f.draft, review_id, &assignments)
            .is_err()
    );
}

#[test]
fn incomplete_reordered_and_unknown_assignments_are_rejected() {
    let mut f = Fixture::new();
    let review_id = f.refresh("## One\nChanged\n\n## Two\nChanged too\n");
    assert!(
        SourceStructureManager::default()
            .plan(&f.edition, &f.draft, review_id, &[])
            .is_err()
    );
    let mut assignments = vec![
        SourceSectionAssignment {
            section_index: 1,
            previous: None,
        },
        SourceSectionAssignment {
            section_index: 0,
            previous: None,
        },
    ];
    assert!(
        SourceStructureManager::default()
            .plan(&f.edition, &f.draft, review_id, &assignments)
            .is_err()
    );
    assignments[0].section_index = 0;
    assignments[1].section_index = 1;
    assignments[0].previous = Some(iriebook::utilities::translation_chapters::ChapterId::new());
    assert!(
        SourceStructureManager::default()
            .plan(&f.edition, &f.draft, review_id, &assignments)
            .is_err()
    );
}

#[test]
fn competing_checkpoint_and_saved_wording_are_available_without_canonical_replacement() {
    let mut f = Fixture::new();
    f.draft = EditorialDraftManager::default()
        .edit(
            &f.edition,
            &f.draft,
            f.draft.chapters[0].id,
            "Pending local",
        )
        .unwrap();
    fs::write(f.edition.join("manuscript.md"), "External alternative").unwrap();
    let review_id = f.refresh("## One\nChanged source\n");
    let preview = SourceStructureManager::default()
        .preview(&f.edition, &f.draft, review_id)
        .unwrap();
    assert_eq!(preview.previous[0].pending, "Pending local");
    assert_eq!(preview.previous[0].saved, "Accepted first wording\n");
    assert_eq!(preview.previous[0].source, "## One\nFirst body\n\n");
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        "External alternative"
    );
}

#[test]
fn local_edit_or_external_manuscript_change_invalidates_structure_review() {
    let mut f = Fixture::new();
    let review_id = f.refresh("## One\nChanged source\n");
    let newer = EditorialDraftManager::default()
        .edit(&f.edition, &f.draft, f.draft.chapters[0].id, "Newer local")
        .unwrap();
    assert!(
        SourceStructureManager::default()
            .preview(&f.edition, &f.draft, review_id)
            .is_err()
    );
    assert!(
        SourceStructureManager::default()
            .preview(&f.edition, &newer, review_id)
            .is_err()
    );
    f.draft = newer;
    let review_id = f.refresh("## One\nChanged source again\n");
    fs::write(f.edition.join("manuscript.md"), "New external text").unwrap();
    assert!(
        SourceStructureManager::default()
            .preview(&f.edition, &f.draft, review_id)
            .is_err()
    );
}

#[test]
fn source_observations_are_pinned_to_explicit_refresh_not_live_disk_reads() {
    let mut f = Fixture::new();
    let review_id = f.refresh("## Observed\nObserved body\n");
    fs::write(&f.source, "## Not refreshed\nNewer body\n").unwrap();
    let preview = SourceStructureManager::default()
        .preview(&f.edition, &f.draft, review_id)
        .unwrap();
    assert_eq!(preview.source, "## Observed\nObserved body\n");
}

#[test]
fn conflicted_source_is_preserved_as_evidence_but_cannot_be_planned() {
    let mut f = Fixture::new();
    let review_id = f.refresh("## One\n<<<<<<< ours\nText\n=======\nOther\n>>>>>>> theirs\n");
    assert!(
        SourceStructureManager::default()
            .preview(&f.edition, &f.draft, review_id)
            .is_err()
    );
    assert_eq!(
        EditorialDraftStore::load_review(&f.edition, review_id)
            .unwrap()
            .id,
        review_id
    );
    assert_eq!(
        EditorialManager::default().open(&f.edition).unwrap().state,
        f.draft.baseline
    );
}

#[test]
fn future_review_format_is_rejected_without_rewriting_its_evidence() {
    let mut f = Fixture::new();
    let review_id = f.refresh("## One\nChanged source\n");
    let path = f.edition.join(format!(
        ".iriebook/translation/refresh-reviews/{review_id}.json"
    ));
    let mut review = EditorialDraftStore::load_review(&f.edition, review_id).unwrap();
    review.format_version = 999;
    let bytes = serde_json::to_vec_pretty(&review).unwrap();
    fs::write(&path, &bytes).unwrap();
    assert!(
        SourceStructureManager::default()
            .preview(&f.edition, &f.draft, review_id)
            .is_err()
    );
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn merged_chapters_require_confirmation_and_do_not_discard_the_other_identity() {
    let mut f = Fixture::new();
    let review_id = f.refresh("## One and Two\nFirst body\n\nSecond body\n\n");
    let preview = SourceStructureManager::default()
        .preview(&f.edition, &f.draft, review_id)
        .unwrap();
    assert!(preview.alignment.matches.is_empty());
    assert_eq!(preview.alignment.unresolved_previous.len(), 2);
    assert_eq!(preview.alignment.unresolved_sections, vec![0]);
    let plan = SourceStructureManager::default()
        .plan(
            &f.edition,
            &f.draft,
            review_id,
            &[SourceSectionAssignment {
                section_index: 0,
                previous: Some(f.draft.chapters[0].id),
            }],
        )
        .unwrap();
    assert_eq!(
        plan.correspondence.retained_previous,
        vec![f.draft.chapters[1].id]
    );
}

#[test]
fn saved_revision_change_and_missing_snapshot_block_structure_review() {
    let mut f = Fixture::new();
    let review_id = f.refresh("## Changed\nNew body\n");
    let state_path = f.edition.join(".iriebook/translation/chapters.json");
    let bytes = fs::read(&state_path).unwrap();
    let mut newer = f.draft.baseline.clone();
    newer.revision = uuid::Uuid::new_v4();
    fs::write(&state_path, serde_json::to_vec_pretty(&newer).unwrap()).unwrap();
    assert!(
        SourceStructureManager::default()
            .preview(&f.edition, &f.draft, review_id)
            .is_err()
    );
    fs::write(&state_path, bytes).unwrap();
    let source_id = EditorialDraftStore::load_review(&f.edition, review_id)
        .unwrap()
        .external_source;
    fs::remove_file(f.edition.join(format!(
        ".iriebook/translation/snapshots/{}.md",
        source_id.as_str()
    )))
    .unwrap();
    assert!(
        SourceStructureManager::default()
            .preview(&f.edition, &f.draft, review_id)
            .is_err()
    );
}

#[test]
fn indistinguishable_duplicate_sections_keep_both_old_identities_unresolved() {
    let mut f = Fixture::with_source("## Same\nSame body\n\n## Same\nSame body\n\n");
    let review_id = f.refresh("## Same\nSame body\n\n## Same\nSame body\n\n## Added\nNew\n");
    let preview = SourceStructureManager::default()
        .preview(&f.edition, &f.draft, review_id)
        .unwrap();
    assert!(preview.alignment.matches.is_empty());
    assert_eq!(preview.alignment.unresolved_previous.len(), 2);
    assert_eq!(preview.alignment.unresolved_sections, vec![0, 1, 2]);
    assert!(preview.alignment.new_sections.is_empty());
}

#[test]
fn opening_unicode_and_crlf_use_full_source_byte_ranges_not_reparsed_fragments() {
    let opening = "Dedicație 🦇\r\n\r\n";
    let first = "## Unu\r\nPrimul corp\r\n\r\n";
    let second = "## Doi\r\nAl doilea corp\r\n\r\n";
    let mut f = Fixture::with_source(&format!("{opening}{first}{second}"));
    let changed = format!("{opening}{second}{first}");
    let review_id = f.refresh(&changed);
    let preview = SourceStructureManager::default()
        .preview(&f.edition, &f.draft, review_id)
        .unwrap();
    assert_eq!(preview.previous[0].source, opening);
    assert_eq!(
        preview
            .alignment
            .matches
            .iter()
            .map(|m| m.id)
            .collect::<Vec<_>>(),
        vec![
            f.draft.chapters[0].id,
            f.draft.chapters[2].id,
            f.draft.chapters[1].id
        ]
    );
    let reconstructed: String = preview
        .alignment
        .sections
        .iter()
        .map(|s| &preview.source[s.range.clone()])
        .collect();
    assert_eq!(reconstructed, changed);
}

#[test]
fn no_heading_source_stays_one_explicitly_changed_section() {
    let mut f = Fixture::with_source("Original prose without headings.\n");
    let review_id = f.refresh("Changed prose without headings.\n");
    let preview = SourceStructureManager::default()
        .preview(&f.edition, &f.draft, review_id)
        .unwrap();
    assert_eq!(preview.alignment.sections.len(), 1);
    assert_eq!(
        preview.alignment.unresolved_previous,
        vec![f.draft.chapters[0].id]
    );
    assert_eq!(preview.alignment.unresolved_sections, vec![0]);
    assert!(preview.alignment.matches.is_empty());
}

#[test]
fn structure_correspondence_rebuilds_after_real_git_clone_without_local_heads() {
    use std::process::Command;
    let mut f = Fixture::new();
    let saved_manuscript = fs::read_to_string(f.edition.join("manuscript.md")).unwrap();
    fs::write(
        f.edition.join("manuscript.md"),
        "Competing external wording",
    )
    .unwrap();
    f.draft = EditorialDraftManager::default()
        .edit(
            &f.edition,
            &f.draft,
            f.draft.chapters[0].id,
            "Pending local wording",
        )
        .unwrap();
    let review_id =
        f.refresh("## Two renamed\nSecond body\n\n## One\nFirst body\n\n## Added\nNew body\n");
    let before = SourceStructureManager::default()
        .preview(&f.edition, &f.draft, review_id)
        .unwrap();
    // The review preserves the competing revision as immutable evidence. Settle the
    // working manuscript before the Git save, as a clean library is what clones.
    fs::write(f.edition.join("manuscript.md"), &saved_manuscript).unwrap();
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
    let root = f._root.path();
    git(root, &["init", "--quiet"]);
    git(root, &["config", "user.name", "Structure test"]);
    git(root, &["config", "user.email", "structure@example.com"]);
    git(root, &["add", "."]);
    git(
        root,
        &["commit", "--quiet", "-m", "test: preserve source review"],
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
    let edition = clone.join("english");
    // The capture is immutable evidence and travels; the local pending head does not.
    let stored_review = EditorialDraftStore::load_review(&edition, review_id).unwrap();
    assert_eq!(stored_review.checkpoint, f.draft);
    assert_eq!(
        EditorialStore::read_snapshot(&edition, &stored_review.external_manuscript).unwrap(),
        "Competing external wording"
    );
    assert!(
        !edition
            .join(format!(".iriebook/translation/drafts/{}.json", f.draft.id))
            .exists()
    );
    assert!(EditorialDraftStore::load(&edition, f.draft.id).is_err());
    assert_eq!(before.previous[0].pending, "Pending local wording");
    let opened = EditorialManager::default().open(&edition).unwrap();
    assert_eq!(opened.state, f.draft.baseline);
    assert_eq!(opened.chapters[0].working, "Accepted first wording\n");
    assert_eq!(
        fs::read_to_string(edition.join("manuscript.md")).unwrap(),
        saved_manuscript
    );
    // A fresh head starts from the saved state, so its pending text is the saved
    // wording rather than the retired local edit. Correspondence still rebuilds.
    let reconstructed = EditorialDraftManager::default().start(&edition).unwrap();
    assert_eq!(reconstructed.baseline, f.draft.baseline);
    assert_ne!(reconstructed.id, f.draft.id);
    let refreshed = EditorialDraftManager::default()
        .refresh(&clone.join("source.md"), &edition, &reconstructed)
        .unwrap();
    let checkpoint = refreshed.checkpoint;
    let resumed_review = refreshed.review.unwrap();
    let after = SourceStructureManager::default()
        .preview(&edition, &checkpoint, resumed_review.id)
        .unwrap();
    assert_ne!(after.review_id, before.review_id);
    assert_eq!(after.captured_source, before.captured_source);
    assert_eq!(after.external_source, before.external_source);
    assert_eq!(after.source, before.source);
    assert_eq!(after.alignment, before.alignment);
    assert_eq!(after.previous.len(), before.previous.len());
    for (after, before) in after.previous.iter().zip(&before.previous) {
        assert_eq!(after.chapter, before.chapter);
        assert_eq!(after.source, before.source);
        assert_eq!(after.saved, before.saved);
        assert_eq!(after.pending, before.saved);
    }
    assert_eq!(after.previous[0].chapter.acceptances.len(), 1);
}
