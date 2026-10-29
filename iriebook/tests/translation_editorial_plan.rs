use iriebook::{
    engines::translation::editorial_state::{plan_chapter_edits, validate_transition},
    utilities::{
        editorial::{ChapterAcceptance, EditorialChapter, EditorialState, SnapshotId},
        editorial_drafts::ChapterEdit,
        translation::{EditionId, SourceId},
        translation_chapters::{ChapterId, SectionKind},
    },
};
use uuid::Uuid;

fn baseline() -> EditorialState {
    let mut state = EditorialState {
        format_version: 1,
        edition_id: EditionId::new(),
        source_id: SourceId::new(),
        revision: Uuid::new_v4(),
        source: SnapshotId::for_text("## One\nSource\n\n## Two\nOther\n"),
        manuscript: SnapshotId::for_text("Old wording\n"),
        chapters: vec![
            EditorialChapter {
                id: ChapterId::new(),
                kind: SectionKind::Chapter,
                heading: Some("One".into()),
                source: SnapshotId::for_text("## One\nSource\n\n"),
                working: SnapshotId::for_text("Old wording\n"),
                acceptances: Vec::new(),
            },
            EditorialChapter {
                id: ChapterId::new(),
                kind: SectionKind::Chapter,
                heading: Some("Two".into()),
                source: SnapshotId::for_text("## Two\nOther\n"),
                working: SnapshotId::for_text(""),
                acceptances: Vec::new(),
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
