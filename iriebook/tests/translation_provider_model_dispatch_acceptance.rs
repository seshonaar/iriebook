//! Acceptance: every translation provider dispatch sends the model configured on
//! the active provider, while the plan-time model stored on historical operation
//! records remains informational provenance only.
//!
//! Covers the three managers that build provider requests: chapter translation,
//! chapter assessment, and source update.

use iriebook::{
    engines::{
        traits::SourceEvolutionEngine,
        translation::{context_budget::ContextBudget, contracts::SourceChanges},
    },
    managers::{
        editorial_drafts::EditorialDraftManager,
        editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks,
        translation_assessment::{
            AssessmentOutcome, AssessmentPreview, AssessmentRequest, TranslationAssessmentManager,
        },
        translation_generation::{
            GenerationPreview, GenerationRequest, TranslationGenerationManager,
        },
        translation_source_update::{
            SourceUpdateOutcome, SourceUpdatePreview, SourceUpdateRequest,
            TranslationSourceUpdateManager,
        },
    },
    resource_access::{chapter_operations::OperationStore, translation_store::TranslationStore},
    utilities::{
        chapter_operations::{ModelProvenance, ReasoningEffort},
        translation::{EditionManifest, LanguageTag},
        translation_chapters::ChapterId,
    },
};
use iriebook_test_support::ScriptedProvider;
use std::{fs, sync::Arc};
use tempfile::TempDir;

fn budget() -> ContextBudget {
    ContextBudget {
        context_window: 8192,
        reserved_output: 400,
        reserved_reasoning: 20,
        safety_headroom: 200,
        protocol_overhead: 50,
    }
}

fn stale_provenance() -> ModelProvenance {
    ModelProvenance::new("stale_provider", "stale/provenance-model").unwrap()
}

fn assert_dispatched_with_configured_model(
    calls: &[iriebook::resource_access::translation_provider::TranslationRequest],
    configured_model: &str,
) {
    assert!(!calls.is_empty(), "the provider must be called");
    assert!(
        calls
            .iter()
            .all(|request| request.model == configured_model),
        "every provider request must send the configured model, not stored provenance: {calls:?}"
    );
}

fn assert_stored_provenance(operation: &iriebook::utilities::chapter_operations::ChapterOperation) {
    assert_eq!(operation.model.provider, "stale_provider");
    assert_eq!(operation.model.model, "stale/provenance-model");
}

#[tokio::test]
async fn chapter_generation_dispatch_uses_configured_provider_model_not_plan_provenance() {
    let root = TempDir::new().unwrap();
    let source = root.path().join("source.md");
    fs::write(
        &source,
        "## One\nA paragraph long enough to be planned as one batch.\n\n## Two\nSecond.\n",
    )
    .unwrap();
    let project = TranslationStore::initialize_source(&source).unwrap();
    let edition = root.path().join("english");
    fs::create_dir(&edition).unwrap();
    fs::write(edition.join("manuscript.md"), "").unwrap();
    TranslationStore::create_edition(
        &edition,
        &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
    )
    .unwrap();
    let editorial = Arc::new(EditorialManager::default());
    editorial.initialize(&source, &edition).unwrap();
    let locks = Arc::new(ChapterGenerationLocks::new());
    let manager = TranslationGenerationManager::new(
        editorial.clone(),
        Arc::new(iriebook::engines::translation::context_budget::ContextBudgetEngine),
        Arc::new(iriebook::engines::translation::prompt_assembly::PromptAssembler),
        Arc::new(iriebook::engines::translation::generation_validation::StructuralValidator),
        locks,
    );
    let chapter = editorial.open(&edition).unwrap().state.chapters[0].id;
    let operation = match manager
        .preview(
            &edition,
            GenerationRequest {
                chapter,
                model: stale_provenance(),
                budget: budget(),
                effort: ReasoningEffort::None,
                source: source.parent().unwrap().to_path_buf(),
            },
        )
        .unwrap()
    {
        GenerationPreview::Planned { operation, .. } => operation,
        other => panic!("unexpected preview: {other:?}"),
    };

    let provider = ScriptedProvider::new().with_model("configured/generation-model");
    let _ = manager
        .run(&edition, operation.id, &provider)
        .await
        .unwrap();
    let calls = provider.calls();
    assert_eq!(calls.len(), operation.batches.len());
    assert_dispatched_with_configured_model(&calls, "configured/generation-model");

    let stored = OperationStore::new(&edition)
        .lease()
        .unwrap()
        .load(operation.id)
        .unwrap();
    assert_stored_provenance(&stored);
}

#[tokio::test]
async fn assessment_dispatch_uses_configured_provider_model_not_plan_provenance() {
    const SOURCE: &str = "Prima propoziție stă pe masă.\n\nA doua propoziție arde lin.\n";
    const TRANSLATION: &str = "One quiet sentence.\n\nThe lantern burned low.\n";
    let root = TempDir::new().unwrap();
    let source = root.path().join("source.md");
    fs::write(&source, SOURCE).unwrap();
    let project = TranslationStore::initialize_source(&source).unwrap();
    let edition = root.path().join("english");
    fs::create_dir(&edition).unwrap();
    fs::write(edition.join("manuscript.md"), "").unwrap();
    TranslationStore::create_edition(
        &edition,
        &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
    )
    .unwrap();
    let editorial = Arc::new(EditorialManager::default());
    editorial.initialize(&source, &edition).unwrap();
    let chapter = editorial.open(&edition).unwrap().state.chapters[0].id;
    let drafts = EditorialDraftManager::new(editorial.clone());
    let checkpoint = drafts.start(&edition).unwrap();
    let checkpoint = drafts
        .edit(&edition, &checkpoint, chapter, TRANSLATION)
        .unwrap();
    drafts.flush(&edition, &checkpoint).unwrap();

    let locks = Arc::new(ChapterGenerationLocks::new());
    let manager = TranslationAssessmentManager::new(
        editorial.clone(),
        Arc::new(iriebook::engines::translation::context_budget::ContextBudgetEngine),
        locks,
    );
    let operation = match manager
        .preview(
            &edition,
            AssessmentRequest {
                chapter,
                model: stale_provenance(),
                budget: budget(),
                effort: ReasoningEffort::None,
                review_language: "en".into(),
                source: source.parent().unwrap().to_path_buf(),
            },
        )
        .unwrap()
    {
        AssessmentPreview::Planned { operation, .. } => operation,
        other => panic!("unexpected preview: {other:?}"),
    };

    let provider = ScriptedProvider::new()
        .with_model("configured/assessment-model")
        .succeed(r#"{"findings":[]}"#);
    let outcome = manager
        .run(&edition, operation.id, &provider)
        .await
        .unwrap();
    assert!(
        matches!(outcome, AssessmentOutcome::Completed { .. }),
        "{outcome:?}"
    );
    let calls = provider.calls();
    assert!(!calls.is_empty());
    assert_dispatched_with_configured_model(&calls, "configured/assessment-model");

    let stored = OperationStore::new(&edition)
        .lease()
        .unwrap()
        .load(operation.id)
        .unwrap();
    assert_stored_provenance(&stored);
}

#[tokio::test]
async fn source_update_dispatch_uses_configured_provider_model_not_plan_provenance() {
    const ORIGINAL: &str = "## One\nFirst\n\n## Two\nSecond\n";
    const CHANGED: &str = "## One\nFirst changed\n\n## Two\nSecond\n";
    let root = TempDir::new().unwrap();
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
    let chapter: ChapterId = initialized.state.chapters[0].id;
    let second = initialized.state.chapters[1].id;
    let saved = manager
        .save_chapter(&edition, &initialized.state, chapter, "Old translation.\n")
        .unwrap();
    let saved = manager
        .save_chapter(&edition, &saved.state, second, "Second translation.\n")
        .unwrap();
    let accepted = manager
        .accept_chapter(&edition, &saved.state, chapter)
        .unwrap();
    manager
        .accept_chapter(&edition, &accepted.state, second)
        .unwrap();

    let draft = EditorialDraftManager::default().start(&edition).unwrap();
    fs::write(&source, CHANGED).unwrap();
    let refreshed = EditorialDraftManager::default()
        .refresh(&source, &edition, &draft)
        .unwrap();
    let review = refreshed.review.unwrap();
    let adopted = iriebook::managers::source_structure::SourceStructureManager::default()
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
                    previous: Some(second),
                },
            ],
        )
        .unwrap();
    assert_eq!(adopted.baseline.chapters[0].id, chapter);
    let changes = SourceChanges
        .diff("## One\nFirst\n\n", "## One\nFirst changed\n\n")
        .unwrap();

    let update_manager = TranslationSourceUpdateManager::default();
    let operation = match update_manager
        .preview(
            &edition,
            SourceUpdateRequest {
                chapter,
                model: stale_provenance(),
                budget: ContextBudget {
                    context_window: 10_000,
                    reserved_output: 1_000,
                    reserved_reasoning: 50,
                    safety_headroom: 100,
                    protocol_overhead: 512,
                },
                effort: ReasoningEffort::None,
                review_language: LanguageTag::parse("en").unwrap().as_str().to_owned(),
                source: source.parent().unwrap().to_path_buf(),
            },
        )
        .unwrap()
    {
        SourceUpdatePreview::Planned { operation, .. } => operation,
        other => panic!("unexpected preview: {other:?}"),
    };
    let response = format!(
        r#"{{"edits":[{{"change":"{}","action":"replace","target":"Old translation.","replacement":"Updated translation.","rationale":"The source changed."}}]}}"#,
        changes.changes[0].id
    );
    let provider = ScriptedProvider::new()
        .with_model("configured/source-update-model")
        .succeed(response);
    let outcome = update_manager
        .run(&edition, operation.id, &provider)
        .await
        .unwrap();
    assert!(
        matches!(outcome, SourceUpdateOutcome::Completed { .. }),
        "{outcome:?}"
    );
    let calls = provider.calls();
    assert!(!calls.is_empty());
    assert_dispatched_with_configured_model(&calls, "configured/source-update-model");

    let stored = OperationStore::new(&edition)
        .lease()
        .unwrap()
        .load(operation.id)
        .unwrap();
    assert_stored_provenance(&stored);
}
