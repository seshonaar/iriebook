use iriebook::{
    engines::translation::editorial_state::{plan_chapter_edits, validate_transition},
    utilities::{
        cover_field_config::CoverFieldConfig,
        editorial::{ChapterAcceptance, EditorialChapter, EditorialState, SnapshotId},
        editorial_drafts::ChapterEdit,
        translation::{EditionId, SourceId},
        translation_chapters::{ChapterId, SectionKind},
    },
};
use uuid::Uuid;

#[test]
fn captured_structure_and_acceptance_rules_run_without_a_store() {
    use iriebook::engines::{
        traits::EditorialTransitionEngine,
        translation::contracts::{EditorialTransitions, TranslationChapters},
    };
    let state = baseline();
    let contents = [
        "## One\nSource\n\n## Two\nOther\n",
        "## One\nSource\n\n",
        "## Two\nOther\n",
        "Old wording\n",
        "",
    ]
    .into_iter()
    .map(|text| (SnapshotId::for_text(text), text.to_owned()))
    .collect();
    let validate = |state: &EditorialState| {
        EditorialTransitions.validate_state(
            state,
            &contents,
            &TranslationChapters,
            &CoverFieldConfig::new(),
        )
    };
    validate(&state).unwrap();
    let mut wrong = state.clone();
    wrong.chapters[0].heading = Some("Different".into());
    assert!(validate(&wrong).is_err());
    wrong = state.clone();
    wrong.chapters[0].source = wrong.source.clone();
    assert!(validate(&wrong).is_err());
    wrong = state.clone();
    wrong.manuscript = SnapshotId::for_text("");
    assert!(validate(&wrong).is_err());
    wrong = state.clone();
    wrong.chapters[0].acceptances[0].source = wrong.source.clone();
    assert!(validate(&wrong).is_err());
    wrong = state.clone();
    wrong.chapters[0].acceptances[0].translation = SnapshotId::for_text("");
    assert!(validate(&wrong).is_err());
}

#[test]
fn acceptance_construction_uses_explicit_identity_time_and_current_captured_wording() {
    use iriebook::engines::{
        traits::EditorialTransitionEngine, translation::contracts::EditorialTransitions,
    };
    let previous = baseline();
    let id = previous.chapters[0].id;
    let acceptance_id = Uuid::new_v4();
    let time = chrono::DateTime::from_timestamp(1234, 0).unwrap();
    let mut first = previous.clone();
    let mut second = previous.clone();
    EditorialTransitions
        .append_acceptance(&mut first, id, acceptance_id, time)
        .unwrap();
    EditorialTransitions
        .append_acceptance(&mut second, id, acceptance_id, time)
        .unwrap();
    assert_eq!(first, second);
    assert_eq!(
        first.chapters[0].acceptances[..1],
        previous.chapters[0].acceptances
    );
    let accepted = first.chapters[0].acceptances.last().unwrap();
    assert_eq!(accepted.acceptance_id, acceptance_id);
    assert_eq!(accepted.accepted_at, time);
    assert_eq!(accepted.source_manuscript, first.source);
    assert_eq!(accepted.source, first.chapters[0].source);
    assert_eq!(accepted.translation, first.chapters[0].working);
    assert!(
        EditorialTransitions
            .append_acceptance(&mut first, ChapterId::new(), Uuid::new_v4(), time)
            .is_err()
    );
}

#[test]
fn checkpoint_publication_rules_are_pure_and_reject_implicit_source_adoption() {
    use iriebook::{
        engines::{
            traits::EditorialTransitionEngine, translation::contracts::EditorialTransitions,
        },
        utilities::editorial_drafts::{DraftChapter, DraftCheckpoint},
    };
    let baseline = baseline();
    let previous = DraftCheckpoint {
        format_version: 1,
        id: Uuid::new_v4(),
        revision: Uuid::new_v4(),
        chapters: baseline
            .chapters
            .iter()
            .map(|chapter| DraftChapter {
                id: chapter.id,
                text: chapter.working.clone(),
            })
            .collect(),
        metadata: None,
        baseline,
    };
    EditorialTransitions.validate_checkpoint(&previous).unwrap();
    let mut updated = previous.clone();
    updated.revision = Uuid::new_v4();
    updated.baseline.revision = Uuid::new_v4();
    EditorialTransitions
        .validate_successor(&previous, &updated)
        .unwrap();
    updated.baseline.source = SnapshotId::for_text("Changed source");
    assert!(
        EditorialTransitions
            .validate_successor(&previous, &updated)
            .is_err()
    );
    updated = previous.clone();
    updated.chapters.reverse();
    assert!(EditorialTransitions.validate_checkpoint(&updated).is_err());
    updated = previous.clone();
    updated.chapters[0].text = SnapshotId::for_text("Still pending");
    assert!(
        EditorialTransitions
            .validate_successor(&previous, &updated)
            .is_err()
    );
}

#[test]
fn adoption_state_plan_is_deterministic_and_does_not_accept_or_rebase_old_wording() {
    use iriebook::{
        engines::{
            traits::{EditorialTransitionEngine, SourceStructureEngine},
            translation::contracts::{EditorialTransitions, SourceStructures, TranslationChapters},
        },
        utilities::source_structure::{SourceAdoptionInput, SourceSectionAssignment},
    };
    let previous = baseline();
    let contents = [
        "## One\nSource\n\n## Two\nOther\n",
        "## One\nSource\n\n",
        "## Two\nOther\n",
        "Old wording\n",
        "",
    ]
    .into_iter()
    .map(|text| (SnapshotId::for_text(text), text.to_owned()))
    .collect();
    let choices = [
        SourceSectionAssignment {
            section_index: 0,
            previous: Some(previous.chapters[1].id),
        },
        SourceSectionAssignment {
            section_index: 1,
            previous: None,
        },
    ];
    let ids: Vec<_> = previous.chapters.iter().map(|chapter| chapter.id).collect();
    let correspondence = SourceStructures.plan(&ids, 2, &choices).unwrap();
    let review_id = Uuid::new_v4();
    let revision = Uuid::new_v4();
    let new_ids = [ChapterId::new()];
    let plan = |new_ids| {
        EditorialTransitions.adopt_structure(
            SourceAdoptionInput {
                baseline: &previous,
                review_id,
                revision,
                source: "## Two renamed\nOther changed\n\n## New\nNew\n",
                correspondence: &correspondence,
                new_ids,
                contents: &contents,
            },
            &TranslationChapters,
        )
    };
    let (first, snapshots) = plan(&new_ids).unwrap();
    let (second, other) = plan(&new_ids).unwrap();
    assert_eq!(first, second);
    assert_eq!(
        snapshots
            .iter()
            .map(|s| (&s.id, &s.text))
            .collect::<Vec<_>>(),
        other.iter().map(|s| (&s.id, &s.text)).collect::<Vec<_>>()
    );
    assert_eq!(first.chapters[0], previous.chapters[1]);
    assert_eq!(first.chapters[2], previous.chapters[0]);
    assert!(first.chapters[1].acceptances.is_empty());
    assert_eq!(first.source, previous.source);
    assert!(plan(&ids[..1]).is_err());
    assert!(plan(&[]).is_err());
    let mut forged = correspondence.clone();
    forged.retained_previous.clear();
    assert!(
        EditorialTransitions
            .adopt_structure(
                SourceAdoptionInput {
                    baseline: &previous,
                    review_id,
                    revision,
                    source: "## Two\nOther\n\n## New\nNew\n",
                    correspondence: &forged,
                    new_ids: &new_ids,
                    contents: &contents,
                },
                &TranslationChapters
            )
            .is_err()
    );
}

fn baseline() -> EditorialState {
    let mut state = EditorialState {
        format_version: 1,
        edition_id: EditionId::new(),
        source_id: SourceId::new(),
        revision: Uuid::new_v4(),
        source: SnapshotId::for_text("## One\nSource\n\n## Two\nOther\n"),
        source_structure: None,
        manuscript: SnapshotId::for_text("Old wording\n"),
        metadata: None,
        chapters: vec![
            EditorialChapter {
                id: ChapterId::new(),
                kind: SectionKind::Chapter,
                heading: Some("One".into()),
                source: SnapshotId::for_text("## One\nSource\n\n"),
                captured_manuscript: None,
                working: SnapshotId::for_text("Old wording\n"),
                acceptances: Vec::new(),
                source_resolutions: Vec::new(),
                retired: false,
            },
            EditorialChapter {
                id: ChapterId::new(),
                kind: SectionKind::Chapter,
                heading: Some("Two".into()),
                source: SnapshotId::for_text("## Two\nOther\n"),
                captured_manuscript: None,
                working: SnapshotId::for_text(""),
                acceptances: Vec::new(),
                source_resolutions: Vec::new(),
                retired: false,
            },
        ],
    };
    let acceptance = ChapterAcceptance {
        acceptance_id: Uuid::new_v4(),
        accepted_at: chrono::Utc::now(),
        source_manuscript: state.source.clone(),
        source: state.chapters[0].source.clone(),
        translation: state.chapters[0].working.clone(),
    };
    state.chapters[0].acceptances.push(acceptance);
    state
}

fn edits(state: &EditorialState, first: &str, second: &str) -> Vec<ChapterEdit> {
    vec![
        ChapterEdit {
            id: state.chapters[0].id,
            text: first.into(),
        },
        ChapterEdit {
            id: state.chapters[1].id,
            text: second.into(),
        },
    ]
}

#[test]
fn one_pure_plan_composes_exact_bytes_and_retains_source_identity_and_acceptances() {
    let previous = baseline();
    let revision = Uuid::new_v4();
    let (next, snapshots) = plan_chapter_edits(
        &previous,
        &edits(&previous, "Édité 🦇\r\n\r\n", "Second without newline"),
        revision,
    )
    .unwrap();
    assert_eq!(next.revision, revision);
    assert_eq!(next.source, previous.source);
    assert_eq!(next.source_id, previous.source_id);
    assert_eq!(next.edition_id, previous.edition_id);
    for (old, new) in previous.chapters.iter().zip(&next.chapters) {
        assert_eq!(old.id, new.id);
        assert_eq!(old.kind, new.kind);
        assert_eq!(old.heading, new.heading);
        assert_eq!(old.source, new.source);
        assert_eq!(old.acceptances, new.acceptances);
    }
    assert_eq!(
        snapshots.last().unwrap().text,
        "Édité 🦇\r\n\r\nSecond without newline"
    );
    assert_eq!(next.manuscript, snapshots.last().unwrap().id);
    for snapshot in &snapshots {
        assert_eq!(snapshot.id, SnapshotId::for_text(&snapshot.text));
    }
    validate_transition(Some(&previous), &next).unwrap();
}

#[test]
fn empty_chapters_add_no_source_fallback_or_separator() {
    let previous = baseline();
    let (next, snapshots) =
        plan_chapter_edits(&previous, &edits(&previous, "", ""), Uuid::new_v4()).unwrap();
    assert_eq!(next.manuscript, SnapshotId::for_text(""));
    assert!(snapshots.iter().all(|snapshot| snapshot.text.is_empty()));
    assert_eq!(
        next.chapters[0].acceptances,
        previous.chapters[0].acceptances
    );
}

#[test]
fn missing_reordered_duplicate_and_unknown_chapter_edits_are_rejected() {
    let previous = baseline();
    let complete = edits(&previous, "First", "Second");
    assert!(plan_chapter_edits(&previous, &complete[..1], Uuid::new_v4()).is_err());
    let mut invalid = complete.clone();
    invalid.reverse();
    assert!(plan_chapter_edits(&previous, &invalid, Uuid::new_v4()).is_err());
    invalid[0].id = invalid[1].id;
    assert!(plan_chapter_edits(&previous, &invalid, Uuid::new_v4()).is_err());
    invalid[0].id = ChapterId::new();
    assert!(plan_chapter_edits(&previous, &invalid, Uuid::new_v4()).is_err());
}

#[test]
fn plan_requires_an_explicit_non_nil_new_revision() {
    let previous = baseline();
    let edits = edits(&previous, "First", "Second");
    assert!(plan_chapter_edits(&previous, &edits, Uuid::nil()).is_err());
    assert!(plan_chapter_edits(&previous, &edits, previous.revision).is_err());
}

#[test]
fn same_inputs_and_explicit_revision_produce_identical_transition_outputs() {
    let previous = baseline();
    let edits = edits(&previous, "First", "Second");
    let revision = Uuid::new_v4();
    let (one, first) = plan_chapter_edits(&previous, &edits, revision).unwrap();
    let (two, second) = plan_chapter_edits(&previous, &edits, revision).unwrap();
    assert_eq!(one, two);
    assert_eq!(
        first.iter().map(|s| (&s.id, &s.text)).collect::<Vec<_>>(),
        second.iter().map(|s| (&s.id, &s.text)).collect::<Vec<_>>()
    );
}
