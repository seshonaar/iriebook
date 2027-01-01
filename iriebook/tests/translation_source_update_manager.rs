//! M5.5: source-update preview, run, retry, and proposal publication.

use iriebook::{
    engines::{
        traits::SourceEvolutionEngine,
        translation::{context_budget::ContextBudget, contracts::SourceChanges},
    },
    managers::{
        editorial_drafts::EditorialDraftManager,
        editorial_manager::EditorialManager,
        source_structure::SourceStructureManager,
        translation_source_update::{
            ApplyEditResult, ManualResolutionKind, SourceUpdateOutcome, SourceUpdatePreview,
            SourceUpdateRequest, TranslationSourceUpdateManager,
        },
    },
    resource_access::{
        source_update_proposal_store::SourceUpdateProposalStore,
        translation_provider::{ProviderError, ProviderErrorKind},
        translation_store::TranslationStore,
    },
    utilities::{
        chapter_operations::{ModelProvenance, OperationKind, ReasoningEffort},
        source_evolution::SourceChangeSet,
        translation::{EditionManifest, LanguageTag},
    },
};
use iriebook_test_support::ScriptedProvider;
use std::{fs, path::PathBuf};

const ORIGINAL: &str = "## One\nFirst\n\n## Two\nSecond\n";
const CHANGED: &str = "## One\nFirst changed\n\n## Two\nSecond\n";

struct Fixture {
    _root: tempfile::TempDir,
    source_folder: PathBuf,
    edition: PathBuf,
    chapter: iriebook::utilities::translation_chapters::ChapterId,
    changes: SourceChangeSet,
}

impl Fixture {
    fn new(changed: bool) -> Self {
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
        let initialized = manager.initialize(&source, &edition).unwrap();
        let chapter = initialized.state.chapters[0].id;
        let first = manager
            .save_chapter(&edition, &initialized.state, chapter, "Old translation.\n")
            .unwrap();
        let second = manager
            .save_chapter(
                &edition,
                &first.state,
                initialized.state.chapters[1].id,
                "Second translation.\n",
            )
            .unwrap();
        let first = manager
            .accept_chapter(&edition, &second.state, chapter)
            .unwrap();
        manager
            .accept_chapter(&edition, &first.state, initialized.state.chapters[1].id)
            .unwrap();
        let mut changes = SourceChanges.diff(ORIGINAL, ORIGINAL).unwrap();
        if changed {
            let draft = EditorialDraftManager::default().start(&edition).unwrap();
            fs::write(&source, CHANGED).unwrap();
            let refreshed = EditorialDraftManager::default()
                .refresh(&source, &edition, &draft)
                .unwrap();
            let review = refreshed.review.unwrap();
            let adopted = SourceStructureManager::default()
                .adopt(
                    &edition,
                    &refreshed.checkpoint,
                    review.id,
                    &[
                        iriebook::utilities::source_structure::SourceSectionAssignment {
                            section_index: 0,
                            previous: Some(chapter),
                        },
                        iriebook::utilities::source_structure::SourceSectionAssignment {
                            section_index: 1,
                            previous: Some(initialized.state.chapters[1].id),
                        },
                    ],
                )
                .unwrap();
            assert_eq!(adopted.baseline.chapters[0].id, chapter);
            changes = SourceChanges
                .diff("## One\nFirst\n\n", "## One\nFirst changed\n\n")
                .unwrap();
        }
        let source_folder = root.path().to_path_buf();
        Self {
            _root: root,
            source_folder,
            edition,
            chapter,
            changes,
        }
    }

    fn request(&self) -> SourceUpdateRequest {
        SourceUpdateRequest {
            chapter: self.chapter,
            model: ModelProvenance::new("test", "test-model").unwrap(),
            budget: ContextBudget {
                context_window: 10_000,
                reserved_output: 1_000,
                reserved_reasoning: 50,
                safety_headroom: 100,
                protocol_overhead: 512,
            },
            effort: ReasoningEffort::None,
            review_language: LanguageTag::parse("en").unwrap().as_str().to_owned(),
            source: self.source_folder.clone(),
        }
    }

    fn response(&self) -> String {
        format!(
            r#"{{"edits":[{{"change":"{}","action":"replace","target":"Old translation.","replacement":"Updated translation.","rationale":"The source changed."}}]}}"#,
            self.changes.changes[0].id
        )
    }
}

#[test]
fn an_unchanged_source_previews_as_no_changes() {
    let fixture = Fixture::new(false);
    let manager = TranslationSourceUpdateManager::default();
    assert!(matches!(
        manager
            .preview(&fixture.edition, fixture.request())
            .unwrap(),
        SourceUpdatePreview::NoChanges
    ));
}

#[test]
fn a_cluster_plan_is_refused_when_essential_context_cannot_fit() {
    let fixture = Fixture::new(true);
    let manager = TranslationSourceUpdateManager::default();
    let mut request = fixture.request();
    request.budget = ContextBudget {
        context_window: 120,
        reserved_output: 100,
        reserved_reasoning: 5,
        safety_headroom: 10,
        protocol_overhead: 5,
    };
    assert!(matches!(
        manager.preview(&fixture.edition, request).unwrap(),
        SourceUpdatePreview::Refused(_)
    ));
}

#[tokio::test]
async fn preview_and_run_publish_one_proposal_and_release_the_chapter() {
    let fixture = Fixture::new(true);
    let manager = TranslationSourceUpdateManager::default();
    let preview = manager
        .preview(&fixture.edition, fixture.request())
        .unwrap();
    let SourceUpdatePreview::Planned { operation, summary } = preview else {
        panic!("expected a planned source update");
    };
    assert_eq!(summary.change_count, 1);
    assert_eq!(summary.batches.len(), 1);
    assert_eq!(operation.kind(), OperationKind::SourceUpdate);

    let provider = ScriptedProvider::new().succeed(fixture.response());
    let outcome = manager
        .run(&fixture.edition, operation.id, &provider)
        .await
        .unwrap();
    let SourceUpdateOutcome::Completed {
        operation,
        proposal,
    } = outcome
    else {
        panic!("expected completion");
    };
    assert_eq!(
        operation.status,
        iriebook::utilities::chapter_operations::OperationStatus::Completed
    );
    assert_eq!(provider.calls().len(), 1);
    assert_eq!(proposal.edits.len(), 1);
    assert!(proposal.unaddressed().is_empty());
    let stored = SourceUpdateProposalStore::new(&fixture.edition)
        .read(operation.id)
        .unwrap()
        .unwrap();
    assert_eq!(stored, proposal);
    assert!(manager.locks().generating(operation.edition_id).is_empty());
}

#[tokio::test]
async fn a_failed_batch_is_retained_then_resumed_without_redoing_work() {
    let fixture = Fixture::new(true);
    let manager = TranslationSourceUpdateManager::default();
    let SourceUpdatePreview::Planned { operation, .. } = manager
        .preview(&fixture.edition, fixture.request())
        .unwrap()
    else {
        panic!("expected a planned source update");
    };
    let failing = ScriptedProvider::new().then(Err(ProviderError::new(
        ProviderErrorKind::Transport,
        "first attempt failed",
    )));
    let outcome = manager
        .run(&fixture.edition, operation.id, &failing)
        .await
        .unwrap();
    assert!(matches!(outcome, SourceUpdateOutcome::Incomplete(_)));
    assert_eq!(failing.calls().len(), 1);

    let retry = ScriptedProvider::new().succeed(fixture.response());
    let outcome = manager
        .run(&fixture.edition, operation.id, &retry)
        .await
        .unwrap();
    let SourceUpdateOutcome::Completed { proposal, .. } = outcome else {
        panic!("expected completion after retry");
    };
    assert_eq!(retry.calls().len(), 1);
    assert_eq!(proposal.edits.len(), 1);
}

#[tokio::test]
async fn a_completed_operation_reopens_to_the_same_proposal_without_redispatch() {
    let fixture = Fixture::new(true);
    let manager = TranslationSourceUpdateManager::default();
    let SourceUpdatePreview::Planned { operation, .. } = manager
        .preview(&fixture.edition, fixture.request())
        .unwrap()
    else {
        panic!("expected a planned source update");
    };
    let first = ScriptedProvider::new().succeed(fixture.response());
    let SourceUpdateOutcome::Completed { proposal, .. } = manager
        .run(&fixture.edition, operation.id, &first)
        .await
        .unwrap()
    else {
        panic!("expected completion");
    };

    let second = ScriptedProvider::new();
    let SourceUpdateOutcome::AlreadyFinished {
        proposal: reopened, ..
    } = manager
        .run(&fixture.edition, operation.id, &second)
        .await
        .unwrap()
    else {
        panic!("expected an already-finished operation");
    };
    assert_eq!(reopened, proposal);
    assert!(second.calls().is_empty());
}

#[tokio::test]
async fn an_invalid_response_is_retained_and_publishes_no_proposal() {
    let fixture = Fixture::new(true);
    let manager = TranslationSourceUpdateManager::default();
    let SourceUpdatePreview::Planned { operation, .. } = manager
        .preview(&fixture.edition, fixture.request())
        .unwrap()
    else {
        panic!("expected a planned source update");
    };
    let provider = ScriptedProvider::new().succeed("not json");
    let outcome = manager
        .run(&fixture.edition, operation.id, &provider)
        .await
        .unwrap();
    let SourceUpdateOutcome::Incomplete(operation) = outcome else {
        panic!("expected an incomplete operation");
    };
    let (output, detail) = match &operation.batches[0].outcome {
        iriebook::utilities::chapter_operations::BatchOutcome::Failed {
            output: Some(output),
            detail,
        } => (output, detail),
        other => panic!("expected a retained rejected output, got {other:?}"),
    };
    assert!(detail.contains("Malformed response"));
    assert_eq!(
        iriebook::resource_access::editorial_store::EditorialStore::read_snapshot(
            &fixture.edition,
            output
        )
        .unwrap(),
        "not json"
    );
    assert!(
        SourceUpdateProposalStore::new(&fixture.edition)
            .read(operation.id)
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn an_applied_edit_advances_coverage_and_appends_acceptance() {
    let fixture = Fixture::new(true);
    let manager = TranslationSourceUpdateManager::default();
    let SourceUpdatePreview::Planned { operation, .. } = manager
        .preview(&fixture.edition, fixture.request())
        .unwrap()
    else {
        panic!("expected a planned source update");
    };
    let provider = ScriptedProvider::new().succeed(fixture.response());
    let SourceUpdateOutcome::Completed { proposal, .. } = manager
        .run(&fixture.edition, operation.id, &provider)
        .await
        .unwrap()
    else {
        panic!("expected completion");
    };

    let before = EditorialManager::default().open(&fixture.edition).unwrap();
    let result = manager
        .apply_edit(
            &fixture.edition,
            &before.state,
            operation.id,
            proposal.edits[0].id,
        )
        .unwrap();
    let ApplyEditResult::Applied(applied) = result else {
        panic!("expected the edit to apply");
    };
    let chapter = applied
        .state
        .chapters
        .iter()
        .find(|chapter| chapter.id == fixture.chapter)
        .unwrap();
    assert_eq!(chapter.source_resolutions.len(), 1);
    assert_eq!(
        applied
            .chapters
            .iter()
            .find(|chapter| chapter.id == fixture.chapter)
            .unwrap()
            .working,
        "Updated translation.\n"
    );

    let advanced = manager
        .advance_coverage(&fixture.edition, &applied.state, fixture.chapter)
        .unwrap();
    let chapter = advanced
        .state
        .chapters
        .iter()
        .find(|chapter| chapter.id == fixture.chapter)
        .unwrap();
    assert!(chapter.source_resolutions.is_empty());
    assert_eq!(chapter.acceptances.len(), 2);
    let observed = advanced
        .state
        .observed_descriptor(fixture.chapter)
        .unwrap()
        .0;
    assert_eq!(chapter.source, observed.source);
    assert_eq!(
        chapter.captured_manuscript,
        Some(observed.manuscript.clone())
    );
}

#[tokio::test]
async fn a_manual_no_change_resolution_can_advance_coverage() {
    let fixture = Fixture::new(true);
    let manager = TranslationSourceUpdateManager::default();
    let before = EditorialManager::default().open(&fixture.edition).unwrap();
    let after = manager
        .resolve_manually(
            &fixture.edition,
            &before.state,
            fixture.chapter,
            fixture.changes.changes[0].id.clone(),
            ManualResolutionKind::NoChangeNeeded,
            "Typo-only source change".into(),
        )
        .unwrap();
    let readiness = manager
        .readiness(&fixture.edition, fixture.chapter)
        .unwrap()
        .unwrap();
    assert!(readiness.can_advance);
    assert!(readiness.changes.iter().all(|change| change.resolved));
    let advanced = manager
        .advance_coverage(&fixture.edition, &after.state, fixture.chapter)
        .unwrap();
    let chapter = advanced
        .state
        .chapters
        .iter()
        .find(|chapter| chapter.id == fixture.chapter)
        .unwrap();
    assert!(chapter.source_resolutions.is_empty());
    assert_eq!(chapter.acceptances.len(), 2);
}

#[tokio::test]
async fn coverage_cannot_advance_with_an_unresolved_change() {
    let fixture = Fixture::new(true);
    let manager = TranslationSourceUpdateManager::default();
    let before = EditorialManager::default().open(&fixture.edition).unwrap();
    let readiness = manager
        .readiness(&fixture.edition, fixture.chapter)
        .unwrap()
        .unwrap();
    assert!(!readiness.can_advance);
    assert!(readiness.changes.iter().all(|change| !change.resolved));
    assert!(
        manager
            .advance_coverage(&fixture.edition, &before.state, fixture.chapter)
            .is_err()
    );
}

#[tokio::test]
async fn a_stale_workspace_cannot_apply_or_advance() {
    let fixture = Fixture::new(true);
    let manager = TranslationSourceUpdateManager::default();
    let SourceUpdatePreview::Planned { operation, .. } = manager
        .preview(&fixture.edition, fixture.request())
        .unwrap()
    else {
        panic!("expected a planned source update");
    };
    let provider = ScriptedProvider::new().succeed(fixture.response());
    let SourceUpdateOutcome::Completed { proposal, .. } = manager
        .run(&fixture.edition, operation.id, &provider)
        .await
        .unwrap()
    else {
        panic!("expected completion");
    };
    let before = EditorialManager::default().open(&fixture.edition).unwrap();
    // Make a newer canonical edit so the expected state is stale.
    EditorialManager::default()
        .save_chapter(
            &fixture.edition,
            &before.state,
            fixture.chapter,
            "Newer working text.\n",
        )
        .unwrap();
    assert!(
        manager
            .apply_edit(
                &fixture.edition,
                &before.state,
                operation.id,
                proposal.edits[0].id,
            )
            .is_err()
    );
}

#[tokio::test]
async fn the_current_offer_is_the_newest_proposal_matching_the_source_diff() {
    let fixture = Fixture::new(true);
    let manager = TranslationSourceUpdateManager::default();
    assert!(
        manager
            .current_proposal(&fixture.edition, fixture.chapter)
            .unwrap()
            .is_none()
    );

    let SourceUpdatePreview::Planned { operation, .. } = manager
        .preview(&fixture.edition, fixture.request())
        .unwrap()
    else {
        panic!("expected a planned source update");
    };
    let provider = ScriptedProvider::new().succeed(fixture.response());
    let SourceUpdateOutcome::Completed { proposal, .. } = manager
        .run(&fixture.edition, operation.id, &provider)
        .await
        .unwrap()
    else {
        panic!("expected completion");
    };
    assert_eq!(
        manager
            .current_proposal(&fixture.edition, fixture.chapter)
            .unwrap(),
        Some(proposal)
    );
}

#[tokio::test]
async fn a_later_working_edit_invalidates_an_applied_resolution() {
    let fixture = Fixture::new(true);
    let manager = TranslationSourceUpdateManager::default();
    let SourceUpdatePreview::Planned { operation, .. } = manager
        .preview(&fixture.edition, fixture.request())
        .unwrap()
    else {
        panic!("expected a planned source update");
    };
    let provider = ScriptedProvider::new().succeed(fixture.response());
    let SourceUpdateOutcome::Completed { proposal, .. } = manager
        .run(&fixture.edition, operation.id, &provider)
        .await
        .unwrap()
    else {
        panic!("expected completion");
    };
    let before = EditorialManager::default().open(&fixture.edition).unwrap();
    let ApplyEditResult::Applied(applied) = manager
        .apply_edit(
            &fixture.edition,
            &before.state,
            operation.id,
            proposal.edits[0].id,
        )
        .unwrap()
    else {
        panic!("expected the edit to apply");
    };
    let changed = EditorialManager::default()
        .save_chapter(
            &fixture.edition,
            &applied.state,
            fixture.chapter,
            "Unrelated later edit.\n",
        )
        .unwrap();
    assert!(
        manager
            .advance_coverage(&fixture.edition, &changed.state, fixture.chapter)
            .is_err()
    );
    let recovered = manager
        .resolve_manually(
            &fixture.edition,
            &changed.state,
            fixture.chapter,
            fixture.changes.changes[0].id.clone(),
            ManualResolutionKind::Manual,
            "Re-resolved after later edit".into(),
        )
        .unwrap();
    manager
        .advance_coverage(&fixture.edition, &recovered.state, fixture.chapter)
        .unwrap();
}

#[tokio::test]
async fn a_later_working_edit_invalidates_a_manual_resolution() {
    let fixture = Fixture::new(true);
    let manager = TranslationSourceUpdateManager::default();
    let before = EditorialManager::default().open(&fixture.edition).unwrap();
    let resolved = manager
        .resolve_manually(
            &fixture.edition,
            &before.state,
            fixture.chapter,
            fixture.changes.changes[0].id.clone(),
            ManualResolutionKind::Manual,
            "Handled manually".into(),
        )
        .unwrap();
    let changed = EditorialManager::default()
        .save_chapter(
            &fixture.edition,
            &resolved.state,
            fixture.chapter,
            "Later manual edit.\n",
        )
        .unwrap();
    assert!(
        manager
            .advance_coverage(&fixture.edition, &changed.state, fixture.chapter)
            .is_err()
    );
    let recovered = manager
        .resolve_manually(
            &fixture.edition,
            &changed.state,
            fixture.chapter,
            fixture.changes.changes[0].id.clone(),
            ManualResolutionKind::Manual,
            "Re-resolved after later edit".into(),
        )
        .unwrap();
    manager
        .advance_coverage(&fixture.edition, &recovered.state, fixture.chapter)
        .unwrap();
}

#[tokio::test]
async fn a_manual_resolution_can_be_replaced_by_an_applied_edit() {
    let fixture = Fixture::new(true);
    let manager = TranslationSourceUpdateManager::default();
    let before = EditorialManager::default().open(&fixture.edition).unwrap();
    let manually_resolved = manager
        .resolve_manually(
            &fixture.edition,
            &before.state,
            fixture.chapter,
            fixture.changes.changes[0].id.clone(),
            ManualResolutionKind::Manual,
            "First manual decision".into(),
        )
        .unwrap();
    let SourceUpdatePreview::Planned { operation, .. } = manager
        .preview(&fixture.edition, fixture.request())
        .unwrap()
    else {
        panic!("expected a planned source update");
    };
    let provider = ScriptedProvider::new().succeed(fixture.response());
    let SourceUpdateOutcome::Completed { proposal, .. } = manager
        .run(&fixture.edition, operation.id, &provider)
        .await
        .unwrap()
    else {
        panic!("expected completion");
    };
    let ApplyEditResult::Applied(applied) = manager
        .apply_edit(
            &fixture.edition,
            &manually_resolved.state,
            operation.id,
            proposal.edits[0].id,
        )
        .unwrap()
    else {
        panic!("expected the edit to apply");
    };
    let chapter = applied
        .state
        .chapters
        .iter()
        .find(|chapter| chapter.id == fixture.chapter)
        .unwrap();
    assert_eq!(chapter.source_resolutions.len(), 1);
    manager
        .advance_coverage(&fixture.edition, &applied.state, fixture.chapter)
        .unwrap();
}

const TWO_ORIGINAL: &str = "## One\nFirst\n\nKeep.\n\nSecond\n\n## Two\nOther\n";
const TWO_CHANGED: &str = "## One\nFirst changed\n\nKeep.\n\nSecond changed\n\n## Two\nOther\n";

struct TwoChangeFixture {
    _root: tempfile::TempDir,
    source_folder: PathBuf,
    edition: PathBuf,
    chapter: iriebook::utilities::translation_chapters::ChapterId,
    changes: SourceChangeSet,
}

impl TwoChangeFixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source.md");
        fs::write(&source, TWO_ORIGINAL).unwrap();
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
        let initialized = manager.initialize(&source, &edition).unwrap();
        let chapter = initialized.state.chapters[0].id;
        let first = manager
            .save_chapter(
                &edition,
                &initialized.state,
                chapter,
                "First translation.\n\nKeep translation.\n\nSecond translation.\n",
            )
            .unwrap();
        let second = manager
            .save_chapter(
                &edition,
                &first.state,
                initialized.state.chapters[1].id,
                "Other translation.\n",
            )
            .unwrap();
        let first = manager
            .accept_chapter(&edition, &second.state, chapter)
            .unwrap();
        manager
            .accept_chapter(&edition, &first.state, initialized.state.chapters[1].id)
            .unwrap();
        let draft = EditorialDraftManager::default().start(&edition).unwrap();
        fs::write(&source, TWO_CHANGED).unwrap();
        let refreshed = EditorialDraftManager::default()
            .refresh(&source, &edition, &draft)
            .unwrap();
        let review = refreshed.review.unwrap();
        SourceStructureManager::default()
            .adopt(
                &edition,
                &refreshed.checkpoint,
                review.id,
                &[
                    iriebook::utilities::source_structure::SourceSectionAssignment {
                        section_index: 0,
                        previous: Some(chapter),
                    },
                    iriebook::utilities::source_structure::SourceSectionAssignment {
                        section_index: 1,
                        previous: Some(initialized.state.chapters[1].id),
                    },
                ],
            )
            .unwrap();
        let changes = SourceChanges
            .diff(
                "## One\nFirst\n\nKeep.\n\nSecond\n\n",
                "## One\nFirst changed\n\nKeep.\n\nSecond changed\n\n",
            )
            .unwrap();
        assert_eq!(changes.changes.len(), 2);
        let source_folder = root.path().to_path_buf();
        Self {
            _root: root,
            source_folder,
            edition,
            chapter,
            changes,
        }
    }

    fn request(&self) -> SourceUpdateRequest {
        SourceUpdateRequest {
            chapter: self.chapter,
            model: ModelProvenance::new("test", "test-model").unwrap(),
            budget: ContextBudget {
                context_window: 10_000,
                reserved_output: 1_000,
                reserved_reasoning: 50,
                safety_headroom: 100,
                protocol_overhead: 512,
            },
            effort: ReasoningEffort::None,
            review_language: "en".into(),
            source: self.source_folder.clone(),
        }
    }

    fn response(&self) -> String {
        let first = self
            .changes
            .changes
            .iter()
            .find(|change| change.old.text.contains("First"))
            .unwrap();
        let second = self
            .changes
            .changes
            .iter()
            .find(|change| change.old.text.contains("Second"))
            .unwrap();
        format!(
            r#"{{"edits":[
              {{"change":"{}","action":"replace","target":"First translation.","replacement":"Updated first translation.","rationale":"First source change."}},
              {{"change":"{}","action":"replace","target":"Second translation.","replacement":"Updated second translation.","rationale":"Second source change."}}
            ]}}"#,
            first.id, second.id
        )
    }
}

#[tokio::test]
async fn a_cross_change_mixed_ledger_recovers_after_re_resolution() {
    let fixture = TwoChangeFixture::new();
    let manager = TranslationSourceUpdateManager::default();
    let SourceUpdatePreview::Planned { operation, .. } = manager
        .preview(&fixture.edition, fixture.request())
        .unwrap()
    else {
        panic!("expected a planned source update");
    };
    let provider = ScriptedProvider::new().succeed(fixture.response());
    let SourceUpdateOutcome::Completed { proposal, .. } = manager
        .run(&fixture.edition, operation.id, &provider)
        .await
        .unwrap()
    else {
        panic!("expected completion");
    };
    assert_eq!(proposal.edits.len(), 2);

    let first_change = fixture
        .changes
        .changes
        .iter()
        .find(|change| change.old.text.contains("First"))
        .unwrap()
        .id
        .clone();
    let second_change = fixture
        .changes
        .changes
        .iter()
        .find(|change| change.old.text.contains("Second"))
        .unwrap()
        .id
        .clone();
    let before = EditorialManager::default().open(&fixture.edition).unwrap();
    let manually_resolved = manager
        .resolve_manually(
            &fixture.edition,
            &before.state,
            fixture.chapter,
            first_change.clone(),
            ManualResolutionKind::Manual,
            "First handled manually".into(),
        )
        .unwrap();
    let second_edit = proposal
        .edits
        .iter()
        .find(|edit| edit.change == second_change)
        .unwrap();
    let ApplyEditResult::Applied(applied) = manager
        .apply_edit(
            &fixture.edition,
            &manually_resolved.state,
            operation.id,
            second_edit.id,
        )
        .unwrap()
    else {
        panic!("expected the second edit to apply");
    };
    assert!(
        manager
            .advance_coverage(&fixture.edition, &applied.state, fixture.chapter)
            .is_err()
    );
    let recovered = manager
        .resolve_manually(
            &fixture.edition,
            &applied.state,
            fixture.chapter,
            first_change,
            ManualResolutionKind::Manual,
            "First re-resolved at the new snapshot".into(),
        )
        .unwrap();
    let advanced = manager
        .advance_coverage(&fixture.edition, &recovered.state, fixture.chapter)
        .unwrap();
    let chapter = advanced
        .state
        .chapters
        .iter()
        .find(|chapter| chapter.id == fixture.chapter)
        .unwrap();
    assert!(chapter.source_resolutions.is_empty());
    assert_eq!(chapter.acceptances.len(), 2);
}

#[test]
fn adopting_a_published_checkpoint_refuses_chapter_structure_changes() {
    let fixture = Fixture::new(true);
    let editorial = EditorialManager::default();
    let opened = editorial.open(&fixture.edition).unwrap();
    let drafts = EditorialDraftManager::default();
    let checkpoint = drafts.start(&fixture.edition).unwrap();
    let mut changed = opened.state;
    changed.chapters.pop();
    assert!(
        drafts
            .adopt_published(&fixture.edition, &checkpoint, changed)
            .is_err()
    );
}
