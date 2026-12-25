//! M5.2: chapter source coverage and the explicit resolution ledger.

use iriebook::{
    engines::{
        traits::{EditorialTransitionEngine, SourceCoverageEngine, SourceEvolutionEngine},
        translation::contracts::{SourceChanges, SourceCoverages},
    },
    managers::{
        editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager,
        source_coverage::SourceCoverageManager, source_structure::SourceStructureManager,
    },
    resource_access::{editorial_store::EditorialStore, translation_store::TranslationStore},
    utilities::{
        chapter_operations::OperationId,
        cover_field_config::CoverFieldConfig,
        editorial::{ChapterAcceptance, EditorialChapter, SnapshotContents, SnapshotId},
        source_coverage::SourceCoverageStatus,
        source_evolution::SourceResolution,
        source_structure::ObservedSourceChapter,
        translation::EditionManifest,
        translation_chapters::{ChapterId, SectionKind},
    },
};
use std::fs;

const ORIGINAL: &str = "## One\nFirst\n\n## Two\nSecond\n";

fn chapter(source: SnapshotId, working: SnapshotId) -> EditorialChapter {
    EditorialChapter {
        id: ChapterId::new(),
        kind: SectionKind::Chapter,
        heading: Some("One".into()),
        source,
        captured_manuscript: None,
        working,
        acceptances: Vec::new(),
        source_resolutions: Vec::new(),
        retired: false,
    }
}

fn observed(source: SnapshotId, manuscript: SnapshotId) -> ObservedSourceChapter {
    ObservedSourceChapter {
        id: ChapterId::new(),
        kind: SectionKind::Chapter,
        heading: Some("One".into()),
        source,
        manuscript,
    }
}

#[test]
fn no_explicit_observation_is_unknown_not_current() {
    let covered = "## One\nFirst\n\n";
    let source = SnapshotId::for_text(covered);
    let working = SnapshotId::for_text("Translation\n");
    let chapter = chapter(source.clone(), working.clone());
    let mut contents = SnapshotContents::new();
    contents.insert(source.clone(), covered.to_owned());
    contents.insert(working, "Translation\n".to_owned());
    let projected = SourceCoverages
        .project_chapter(&chapter, None, false, None, &contents)
        .unwrap();
    assert_eq!(projected.status, SourceCoverageStatus::Unknown);
    assert_eq!(projected.covered_source, source);
    assert!(projected.observed_source.is_none());
    assert!(projected.changes.is_empty());
}

#[test]
fn an_unchanged_observed_chapter_is_current() {
    let covered = "## One\nFirst\n\n";
    let source = SnapshotId::for_text(covered);
    let working = SnapshotId::for_text("Translation\n");
    let chapter = chapter(source.clone(), working.clone());
    let descriptor = observed(source.clone(), source.clone());
    let mut contents = SnapshotContents::new();
    contents.insert(source.clone(), covered.to_owned());
    contents.insert(working, "Translation\n".to_owned());
    let change_set = SourceChanges.diff(covered, covered).unwrap();
    let projected = SourceCoverages
        .project_chapter(
            &chapter,
            Some(&descriptor),
            false,
            Some(&change_set),
            &contents,
        )
        .unwrap();
    assert_eq!(projected.status, SourceCoverageStatus::Current);
    assert_eq!(projected.unresolved_count(), 0);
}

#[test]
fn a_changed_observed_chapter_is_stale_until_resolved_and_accepted_against_the_observation() {
    let covered = "## One\nFirst\n\n";
    let observed_text = "## One\nFirst changed\n\n";
    let covered_id = SnapshotId::for_text(covered);
    let observed_id = SnapshotId::for_text(observed_text);
    let working_id = SnapshotId::for_text("Translation\n");
    let mut chapter = chapter(covered_id.clone(), working_id.clone());
    let descriptor = observed(observed_id.clone(), observed_id.clone());
    let mut contents = SnapshotContents::new();
    contents.insert(covered_id.clone(), covered.to_owned());
    contents.insert(observed_id, observed_text.to_owned());
    contents.insert(working_id.clone(), "Translation\n".to_owned());
    let change_set = SourceChanges.diff(covered, observed_text).unwrap();
    assert_eq!(change_set.changes.len(), 1);

    let stale = SourceCoverages
        .project_chapter(
            &chapter,
            Some(&descriptor),
            false,
            Some(&change_set),
            &contents,
        )
        .unwrap();
    assert_eq!(stale.status, SourceCoverageStatus::Stale);
    assert_eq!(stale.changes.len(), 1);
    assert_eq!(stale.unresolved_count(), 1);

    chapter.source_resolutions.push(SourceResolution::Manual {
        change: change_set.changes[0].id.clone(),
        working: working_id.clone(),
        resolved_at: chrono::Utc::now(),
        rationale: "Updated by hand".into(),
    });
    let pending_acceptance = SourceCoverages
        .project_chapter(
            &chapter,
            Some(&descriptor),
            false,
            Some(&change_set),
            &contents,
        )
        .unwrap();
    assert_eq!(pending_acceptance.status, SourceCoverageStatus::Stale);
    assert_eq!(pending_acceptance.unresolved_count(), 0);

    chapter.acceptances.push(ChapterAcceptance {
        acceptance_id: uuid::Uuid::new_v4(),
        accepted_at: chrono::Utc::now(),
        source_manuscript: descriptor.manuscript.clone(),
        source: descriptor.source.clone(),
        translation: working_id,
    });
    let current = SourceCoverages
        .project_chapter(
            &chapter,
            Some(&descriptor),
            false,
            Some(&SourceChanges.diff(observed_text, observed_text).unwrap()),
            &contents,
        )
        .unwrap();
    assert_eq!(current.status, SourceCoverageStatus::Current);
    assert_eq!(current.unresolved_count(), 0);
    assert_eq!(current.covered_source, descriptor.source);
}

#[test]
fn a_change_set_from_other_sources_is_refused_at_the_coverage_boundary() {
    let covered = "## One\nFirst\n\n";
    let covered_id = SnapshotId::for_text(covered);
    let working_id = SnapshotId::for_text("Translation\n");
    let chapter = chapter(covered_id.clone(), working_id.clone());
    let descriptor = observed(covered_id.clone(), covered_id.clone());
    let mut contents = SnapshotContents::new();
    contents.insert(covered_id, covered.to_owned());
    contents.insert(working_id, "Translation\n".to_owned());
    let unrelated = SourceChanges
        .diff("Completely different.\n", "Still different.\n")
        .unwrap();
    assert!(
        SourceCoverages
            .project_chapter(
                &chapter,
                Some(&descriptor),
                false,
                Some(&unrelated),
                &contents
            )
            .is_err()
    );
}

#[test]
fn a_resolution_round_trips_and_validates_its_kind() {
    let change = SourceChanges.diff("A.\n", "B.\n").unwrap().changes[0]
        .id
        .clone();
    let applied = SourceResolution::Applied {
        change: change.clone(),
        working: SnapshotId::for_text("Translation\n"),
        resolved_at: chrono::Utc::now(),
        operation: OperationId::new(),
    };
    applied.validate().unwrap();
    let encoded = serde_json::to_string(&applied).unwrap();
    let decoded: SourceResolution = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, applied);

    let empty_rationale = SourceResolution::Manual {
        change,
        working: SnapshotId::for_text("Translation\n"),
        resolved_at: chrono::Utc::now(),
        rationale: "   ".into(),
    };
    assert!(empty_rationale.validate().is_err());
}

#[test]
fn an_old_chapter_record_without_a_ledger_still_reads() {
    let covered = "## One\nFirst\n\n";
    let chapter = chapter(
        SnapshotId::for_text(covered),
        SnapshotId::for_text("Translation\n"),
    );
    let mut encoded = serde_json::to_value(&chapter).unwrap();
    encoded
        .as_object_mut()
        .unwrap()
        .remove("source_resolutions");
    let decoded: EditorialChapter = serde_json::from_value(encoded).unwrap();
    assert!(decoded.source_resolutions.is_empty());
}

#[test]
fn source_resolution_working_snapshots_are_part_of_state_references() {
    let covered = "## One\nFirst\n\n";
    let source = SnapshotId::for_text(covered);
    let working = SnapshotId::for_text("Translation\n");
    let mut chapter = chapter(source.clone(), working.clone());
    let accepted = ChapterAcceptance {
        acceptance_id: uuid::Uuid::new_v4(),
        accepted_at: chrono::Utc::now(),
        source_manuscript: source.clone(),
        source: source.clone(),
        translation: working.clone(),
    };
    chapter.acceptances.push(accepted);
    chapter.source_resolutions.push(SourceResolution::Manual {
        change: SourceChanges
            .diff(covered, "## One\nChanged\n\n")
            .unwrap()
            .changes[0]
            .id
            .clone(),
        working: working.clone(),
        resolved_at: chrono::Utc::now(),
        rationale: "Updated by hand".into(),
    });
    let state = iriebook::utilities::editorial::EditorialState {
        format_version: 1,
        edition_id: iriebook::utilities::translation::EditionId::new(),
        source_id: iriebook::utilities::translation::SourceId::new(),
        revision: uuid::Uuid::new_v4(),
        source: source.clone(),
        source_structure: None,
        manuscript: working.clone(),
        chapters: vec![chapter],
        metadata: None,
    };
    let references = state.snapshot_references();
    assert!(references.iter().any(|reference| **reference == working));
}

struct Fixture {
    _root: tempfile::TempDir,
    source: std::path::PathBuf,
    edition: std::path::PathBuf,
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
        Self {
            _root: root,
            source,
            edition,
        }
    }

    fn accept_both(&self) -> iriebook::utilities::editorial::EditorialState {
        let manager = EditorialManager::default();
        let initialized = manager.initialize(&self.source, &self.edition).unwrap();
        let first = manager
            .save_chapter(
                &self.edition,
                &initialized.state,
                initialized.state.chapters[0].id,
                "First translation\n",
            )
            .unwrap();
        let second = manager
            .save_chapter(
                &self.edition,
                &first.state,
                initialized.state.chapters[1].id,
                "Second translation\n",
            )
            .unwrap();
        let first = manager
            .accept_chapter(
                &self.edition,
                &second.state,
                initialized.state.chapters[0].id,
            )
            .unwrap();
        manager
            .accept_chapter(
                &self.edition,
                &first.state,
                initialized.state.chapters[1].id,
            )
            .unwrap()
            .state
    }
}

#[test]
fn manager_projects_unknown_then_current_and_stale_from_explicit_refresh() {
    let fixture = Fixture::new();
    let manager = SourceCoverageManager::default();
    let initial = EditorialManager::default()
        .initialize(&fixture.source, &fixture.edition)
        .unwrap();
    let unknown = manager.project(&fixture.edition).unwrap();
    assert_eq!(unknown.chapters.len(), 2);
    assert!(
        unknown
            .chapters
            .iter()
            .all(|chapter| chapter.status == SourceCoverageStatus::Unknown)
    );

    fixture.accept_both();
    let draft = EditorialDraftManager::default()
        .start(&fixture.edition)
        .unwrap();
    fs::write(&fixture.source, "## One\nFirst changed\n\n## Two\nSecond\n").unwrap();
    let refreshed = EditorialDraftManager::default()
        .refresh(&fixture.source, &fixture.edition, &draft)
        .unwrap();
    let review = refreshed.review.unwrap();
    let adopted = SourceStructureManager::default()
        .adopt(
            &fixture.edition,
            &refreshed.checkpoint,
            review.id,
            &[
                iriebook::utilities::source_structure::SourceSectionAssignment {
                    section_index: 0,
                    previous: Some(initial.state.chapters[0].id),
                },
                iriebook::utilities::source_structure::SourceSectionAssignment {
                    section_index: 1,
                    previous: Some(initial.state.chapters[1].id),
                },
            ],
        )
        .unwrap();
    assert_eq!(
        adopted.baseline.chapters[0].id,
        initial.state.chapters[0].id
    );

    let projected = manager.project(&fixture.edition).unwrap();
    assert_eq!(projected.chapters[0].status, SourceCoverageStatus::Stale);
    assert_eq!(projected.chapters[0].unresolved_count(), 1);
    assert_eq!(projected.chapters[1].status, SourceCoverageStatus::Current);
    assert_eq!(projected.chapters[1].unresolved_count(), 0);
    assert_eq!(projected.stale_count(), 1);
    assert_eq!(projected.affected().count(), 1);
    assert_eq!(projected.current_count(), 1);
    assert_eq!(projected.unknown_count(), 0);
}

#[test]
fn separator_only_delta_is_stale_but_not_affected() {
    let covered = "## Two\nSecond\n\n";
    let observed_text = "## Two\nSecond\n";
    let covered_source = SnapshotId::for_text(covered);
    let observed_source = SnapshotId::for_text(observed_text);
    let working = SnapshotId::for_text("Translation\n");
    let chapter = chapter(covered_source.clone(), working.clone());
    let descriptor = observed(observed_source.clone(), observed_source.clone());
    let mut contents = SnapshotContents::new();
    contents.insert(covered_source, covered.to_owned());
    contents.insert(observed_source, observed_text.to_owned());
    contents.insert(working, "Translation\n".to_owned());
    let change_set = SourceChanges.diff(covered, observed_text).unwrap();
    assert!(change_set.is_empty());
    let projected = SourceCoverages
        .project_chapter(
            &chapter,
            Some(&descriptor),
            false,
            Some(&change_set),
            &contents,
        )
        .unwrap();
    assert_eq!(projected.status, SourceCoverageStatus::Stale);
    assert!(projected.changes.is_empty());
    assert_eq!(projected.unresolved_count(), 0);
    assert!(!projected.is_affected());
}

#[test]
fn manager_projection_reads_without_taking_the_writer_lease() {
    let fixture = Fixture::new();
    EditorialManager::default()
        .initialize(&fixture.source, &fixture.edition)
        .unwrap();
    let _writer = EditorialStore::lease(&fixture.edition).unwrap();
    assert!(
        SourceCoverageManager::default()
            .project(&fixture.edition)
            .is_ok()
    );
}

#[test]
fn state_validation_rejects_duplicate_or_missing_resolution_evidence() {
    let fixture = Fixture::new();
    let initialized = EditorialManager::default()
        .initialize(&fixture.source, &fixture.edition)
        .unwrap();
    let state = initialized.state.clone();
    let contents: SnapshotContents =
        EditorialStore::read_state_snapshots(&fixture.edition, &state).unwrap();
    let change = SourceChanges.diff("A.\n", "B.\n").unwrap().changes[0]
        .id
        .clone();
    let chapter = state.chapters[0].id;
    let mut duplicate = state.clone();
    let resolution = SourceResolution::Manual {
        change: change.clone(),
        working: duplicate.chapters[0].working.clone(),
        resolved_at: chrono::Utc::now(),
        rationale: "Resolved".into(),
    };
    duplicate.chapters[0]
        .source_resolutions
        .extend([resolution.clone(), resolution]);
    assert!(
        iriebook::engines::translation::contracts::EditorialTransitions
            .validate_state(
                &duplicate,
                &contents,
                &iriebook::engines::translation::contracts::TranslationChapters,
                &CoverFieldConfig::new()
            )
            .is_err()
    );

    let mut missing = state;
    missing
        .chapters
        .iter_mut()
        .find(|candidate| candidate.id == chapter)
        .unwrap()
        .source_resolutions
        .push(SourceResolution::Manual {
            change,
            working: SnapshotId::for_text("not stored\n"),
            resolved_at: chrono::Utc::now(),
            rationale: "Resolved".into(),
        });
    assert!(
        iriebook::engines::translation::contracts::EditorialTransitions
            .validate_state(
                &missing,
                &contents,
                &iriebook::engines::translation::contracts::TranslationChapters,
                &CoverFieldConfig::new()
            )
            .is_err()
    );
}

#[test]
fn a_retained_chapter_keeps_its_last_observation_and_is_marked_retained() {
    let covered = "## One\nFirst\n\n";
    let source = SnapshotId::for_text(covered);
    let working = SnapshotId::for_text("Translation\n");
    let chapter = chapter(source.clone(), working.clone());
    let descriptor = observed(source.clone(), source.clone());
    let mut contents = SnapshotContents::new();
    contents.insert(source.clone(), covered.to_owned());
    contents.insert(working, "Translation\n".to_owned());
    let projected = SourceCoverages
        .project_chapter(
            &chapter,
            Some(&descriptor),
            true,
            Some(&SourceChanges.diff(covered, covered).unwrap()),
            &contents,
        )
        .unwrap();
    assert!(projected.retained);
    assert_eq!(projected.status, SourceCoverageStatus::Current);
}

#[test]
fn a_resolution_for_a_different_change_does_not_clear_the_current_one() {
    let covered = "## One\nFirst\n\n";
    let observed_text = "## One\nFirst changed\n\n";
    let covered_id = SnapshotId::for_text(covered);
    let observed_id = SnapshotId::for_text(observed_text);
    let working_id = SnapshotId::for_text("Translation\n");
    let mut chapter = chapter(covered_id.clone(), working_id.clone());
    let descriptor = observed(observed_id.clone(), observed_id.clone());
    let mut contents = SnapshotContents::new();
    contents.insert(covered_id.clone(), covered.to_owned());
    contents.insert(observed_id, observed_text.to_owned());
    contents.insert(working_id.clone(), "Translation\n".to_owned());
    let change_set = SourceChanges.diff(covered, observed_text).unwrap();
    chapter.source_resolutions.push(SourceResolution::Manual {
        change: SourceChanges.diff("A.\n", "B.\n").unwrap().changes[0]
            .id
            .clone(),
        working: working_id,
        resolved_at: chrono::Utc::now(),
        rationale: "Different change".into(),
    });
    let projected = SourceCoverages
        .project_chapter(
            &chapter,
            Some(&descriptor),
            false,
            Some(&change_set),
            &contents,
        )
        .unwrap();
    assert_eq!(projected.unresolved_count(), 1);
    assert_eq!(projected.status, SourceCoverageStatus::Stale);
}

#[test]
fn transition_keeps_resolutions_unless_the_accepted_covered_source_advances() {
    let fixture = Fixture::new();
    let mut old = fixture.accept_both();
    let change = SourceChanges.diff("A.\n", "B.\n").unwrap().changes[0]
        .id
        .clone();
    let working = old.chapters[0].working.clone();
    old.chapters[0]
        .source_resolutions
        .push(SourceResolution::Manual {
            change,
            working,
            resolved_at: chrono::Utc::now(),
            rationale: "Resolved".into(),
        });
    assert_eq!(
        old.chapters[0].covered_source(),
        &old.chapters[0].acceptances.last().unwrap().source
    );

    let new_source = SnapshotId::for_text("new chapter source\n");
    let mut dropped = old.clone();
    dropped.revision = uuid::Uuid::new_v4();
    dropped.chapters[0].source = new_source.clone();
    dropped.chapters[0].source_resolutions.clear();
    assert!(
        iriebook::engines::translation::contracts::EditorialTransitions
            .validate_transition(Some(&old), &dropped)
            .is_err(),
        "changing the captured source alone must not drop the ledger"
    );

    let mut advanced = dropped.clone();
    advanced.source = SnapshotId::for_text("new manuscript\n");
    let working = advanced.chapters[0].working.clone();
    advanced.chapters[0].acceptances.push(ChapterAcceptance {
        acceptance_id: uuid::Uuid::new_v4(),
        accepted_at: chrono::Utc::now(),
        source_manuscript: advanced.source.clone(),
        source: new_source,
        translation: working,
    });
    let result = iriebook::engines::translation::contracts::EditorialTransitions
        .validate_transition(Some(&old), &advanced);
    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn a_change_set_is_present_exactly_when_a_source_is_observed() {
    let covered = "## One\nFirst\n\n";
    let source = SnapshotId::for_text(covered);
    let working = SnapshotId::for_text("Translation\n");
    let chapter = chapter(source.clone(), working.clone());
    let descriptor = observed(source.clone(), source.clone());
    let mut contents = SnapshotContents::new();
    contents.insert(source.clone(), covered.to_owned());
    contents.insert(working, "Translation\n".to_owned());
    let change_set = SourceChanges.diff(covered, covered).unwrap();

    assert!(
        SourceCoverages
            .project_chapter(&chapter, None, false, Some(&change_set), &contents)
            .is_err()
    );
    assert!(
        SourceCoverages
            .project_chapter(&chapter, Some(&descriptor), false, None, &contents)
            .is_err()
    );
}
