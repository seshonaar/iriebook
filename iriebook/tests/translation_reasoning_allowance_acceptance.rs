//! Independent acceptance for translation planning reasoning allowance.
//!
//! Pins the documented policy independently of implementation unit tests:
//! reasoning effort is added on top of the useful answer reservation, the
//! source allowance no longer shrinks with effort, the planned total
//! completion reservation reaches the provider as `max_tokens`, source-update
//! batches add the allowance on top, and old durable budgets load unchanged.

use iriebook::{
    engines::{
        traits::{SourceEvolutionEngine, SourceUpdatePlanningEngine, TranslationContextEngine},
        translation::{
            context_budget::{
                Assembly, ContextBudget, ContextBudgetEngine, ContextRequest, RefusalReason,
                estimate_tokens,
            },
            contracts::{SourceChanges, SourceUpdatePlanner},
            generation_validation::StructuralValidator,
            prompt_assembly::PromptAssembler,
            source_update_planning::{SourceUpdatePlanOutcome, SourceUpdatePlanningRequest},
        },
    },
    managers::{
        editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks,
        translation_generation::{
            GenerationPreview, GenerationRequest, TranslationGenerationManager,
        },
    },
    resource_access::{chapter_operations::OperationStore, translation_store::TranslationStore},
    utilities::{
        chapter_operations::{ChapterOperation, ModelProvenance, OperationBudget, ReasoningEffort},
        translation::EditionManifest,
        translation_chapters::ChapterId,
    },
};
use iriebook_test_support::ScriptedProvider;
use std::{fs, path::PathBuf, sync::Arc};
use tempfile::TempDir;

const EFFORTS: [(ReasoningEffort, u32); 5] = [
    (ReasoningEffort::None, 5),
    (ReasoningEffort::Minimal, 15),
    (ReasoningEffort::Low, 50),
    (ReasoningEffort::Medium, 65),
    (ReasoningEffort::High, 75),
];

fn request<'a>(budget: ContextBudget, source: &'a str) -> ContextRequest<'a> {
    ContextRequest {
        budget,
        preferred_input_tokens: None,
        instructions: "",
        chapter_source: source,
        previous_accepted: None,
        neighbours: &[],
    }
}

#[test]
fn reasoning_allowance_is_added_on_top_for_all_efforts_and_windows() {
    let windows = [
        Some(4_096),
        Some(32_000),
        Some(128_000),
        Some(1_000_000),
        None,
    ];
    for window in windows {
        let declared = window.unwrap_or(ContextBudget::FALLBACK_CONTEXT_WINDOW);
        for (effort, percent) in EFFORTS {
            let useful = (declared / 4).clamp(1_024, 32_768);
            let reasoning = useful * percent / 100;
            let total = useful + reasoning;
            let headroom = (declared / 16).clamp(256, 8_192);
            let protocol = ContextBudget::PROTOCOL_OVERHEAD;

            let generation = ContextBudget::for_generation_window(window, effort);
            assert_eq!(generation.context_window, declared, "{effort:?} window");
            assert_eq!(generation.useful_output(), useful, "{effort:?} useful");
            assert_eq!(
                generation.reserved_reasoning, reasoning,
                "{effort:?} allowance"
            );
            assert_eq!(
                generation.reserved_output, total,
                "{effort:?} total reservation"
            );
            assert_eq!(generation.safety_headroom, headroom, "{effort:?} headroom");
            assert_eq!(
                generation.protocol_overhead, protocol,
                "{effort:?} protocol"
            );
            assert_eq!(
                generation.available_input(),
                declared - total - headroom - protocol,
                "{effort:?} generation input"
            );
            generation.validate().unwrap();

            let translate_limit = useful * 100 / ContextBudget::OUTPUT_TO_INPUT_PERCENT;
            let translation = ContextBudget::for_window(window, effort);
            let translation_window = declared.min(translate_limit + total + headroom + protocol);
            assert_eq!(
                translation.context_window, translation_window,
                "{effort:?} translation window"
            );
            assert_eq!(
                translation.reserved_output, total,
                "{effort:?} translation reservation"
            );
            assert_eq!(
                translation.reserved_reasoning, reasoning,
                "{effort:?} translation allowance"
            );
            assert_eq!(
                translation.useful_output(),
                useful,
                "{effort:?} translation useful"
            );
            assert_eq!(
                translation.available_input(),
                translation_window - total - headroom - protocol,
                "{effort:?} translation input"
            );
            translation.validate().unwrap();

            let assessment_limit = useful * 100 / 50;
            let assessment = ContextBudget::for_assessment_window(window, effort);
            let assessment_window = declared.min(assessment_limit + total + headroom + protocol);
            assert_eq!(
                assessment.context_window, assessment_window,
                "{effort:?} assessment window"
            );
            assert_eq!(
                assessment.reserved_output, total,
                "{effort:?} assessment reservation"
            );
            assert_eq!(
                assessment.reserved_reasoning, reasoning,
                "{effort:?} assessment allowance"
            );
            assert_eq!(
                assessment.available_input(),
                assessment_window - total - headroom - protocol,
                "{effort:?} assessment input"
            );
            assessment.validate().unwrap();
        }
    }

    // Documented worked example: 1M window at Medium.
    let medium = ContextBudget::for_generation_window(Some(1_000_000), ReasoningEffort::Medium);
    assert_eq!(medium.useful_output(), 32_768);
    assert_eq!(medium.reserved_reasoning, 21_299);
    assert_eq!(medium.reserved_output, 54_067);
    assert_eq!(medium.available_input(), 1_000_000 - 54_067 - 8_192 - 512);
    let medium_translation = ContextBudget::for_window(Some(1_000_000), ReasoningEffort::Medium);
    assert_eq!(medium_translation.available_input(), 20_480);
    assert_eq!(medium_translation.context_window, 83_251);
    let medium_assessment =
        ContextBudget::for_assessment_window(Some(1_000_000), ReasoningEffort::Medium);
    assert_eq!(medium_assessment.available_input(), 65_536);
    assert_eq!(medium_assessment.context_window, 128_307);

    // High keeps the same useful answer and source allowance; only the top-up grows.
    let high_translation = ContextBudget::for_window(Some(1_000_000), ReasoningEffort::High);
    assert_eq!(high_translation.useful_output(), 32_768);
    assert_eq!(high_translation.reserved_reasoning, 24_576);
    assert_eq!(high_translation.reserved_output, 57_344);
    assert_eq!(high_translation.available_input(), 20_480);

    // None still keeps the documented small allowance.
    let none = ContextBudget::for_generation_window(Some(1_000_000), ReasoningEffort::None);
    assert_eq!(none.reserved_reasoning, 1_638);
    assert_eq!(none.reserved_output, 34_406);
    assert_eq!(none.useful_output(), 32_768);
}

#[test]
fn translation_planning_fits_the_large_paragraph_and_refuses_beyond_the_source_limit() {
    // ~42.8KB estimates to 14,274 tokens: over the old Medium ceiling (7,167)
    // and below the new source allowance (20,480).
    let large = "x".repeat(42_822);
    let chapter = format!("## One\n{large}\n");
    for (effort, _) in EFFORTS {
        let budget = ContextBudget::for_generation_window(Some(1_000_000), effort);
        let plan = match ContextBudgetEngine.assemble_generation(&request(budget, &chapter)) {
            Ok(Assembly::Fits(plan)) => plan,
            other => panic!("{effort:?} at 1M should plan the large paragraph: {other:?}"),
        };
        assert_eq!(plan.batches.len(), 1, "{effort:?} should fit one batch");
        assert_eq!(
            plan.batches[0].reserved_output_tokens, budget.reserved_output,
            "{effort:?} batch must send the total completion reservation"
        );
        assert_eq!(
            plan.summary.reserved_output_per_batch,
            budget.reserved_output
        );
        assert_eq!(
            plan.summary.reserved_reasoning_per_batch,
            budget.reserved_reasoning
        );
        assert_eq!(plan.summary.passage_count, 1);
    }

    // Exact source allowance: 61,440 bytes estimate to 20,480 tokens and fit.
    let exact = "x".repeat(61_440);
    let medium = ContextBudget::for_generation_window(Some(1_000_000), ReasoningEffort::Medium);
    let fits = match ContextBudgetEngine.assemble_generation(&request(medium, &exact)) {
        Ok(Assembly::Fits(plan)) => plan,
        other => panic!("the exact source allowance must fit: {other:?}"),
    };
    assert_eq!(fits.batches.len(), 1);
    assert_eq!(fits.batches[0].reserved_output_tokens, 54_067);

    // One token over refuses, and a larger window or effort does not raise the limit.
    let over = "y".repeat(61_441);
    for (window, effort) in [
        (Some(1_000_000), ReasoningEffort::Medium),
        (Some(1_000_000), ReasoningEffort::High),
        (Some(2_000_000), ReasoningEffort::High),
    ] {
        let budget = ContextBudget::for_generation_window(window, effort);
        let refusal = match ContextBudgetEngine.assemble_generation(&request(budget, &over)) {
            Ok(Assembly::Refused(refusal)) => refusal,
            other => panic!("{window:?}/{effort:?} must refuse the oversized passage: {other:?}"),
        };
        assert_eq!(
            refusal.reason,
            RefusalReason::PassageExceedsBudget {
                passage: 0,
                passage_tokens: 20_481,
                available_input: 20_480,
            }
        );
        assert_eq!(
            refusal.summary.reserved_output_per_batch,
            budget.reserved_output
        );
        assert_eq!(
            refusal.summary.reserved_reasoning_per_batch,
            budget.reserved_reasoning
        );
        assert!(
            refusal.message.contains(
                "Passage 0 needs 20481 estimated tokens but a batch has only 20480 available for source text."
            ),
            "refusal must state the available source limit: {}",
            refusal.message
        );
        assert!(
            refusal.message.contains(
                "Nothing is split or dropped automatically: split the paragraph in the source."
            ),
            "refusal must direct the writer to split in the source: {}",
            refusal.message
        );
        assert!(
            refusal.message.contains(
                "The source limit is set by the reserved answer and output ratio; a larger model window does not raise it."
            ),
            "refusal must explain why a larger window does not help: {}",
            refusal.message
        );
        assert!(
            !refusal
                .message
                .contains("choose a model with a larger window"),
            "the old larger-window advice must be gone: {}",
            refusal.message
        );
    }
}

#[test]
fn source_update_batches_add_reasoning_on_top_and_use_the_raised_source_allowance() {
    let budget = ContextBudget::for_window(Some(1_000_000), ReasoningEffort::Medium);
    let changes = SourceChanges.diff("A.\n", "B.\n").unwrap();
    let new_tokens = estimate_tokens(&changes.changes[0].new.text);
    let packing = match SourceUpdatePlanner
        .plan(&SourceUpdatePlanningRequest {
            changes: &changes,
            budget,
            essential_input_tokens: 0,
            per_change_context_tokens: 0,
            estimator: "utf8_bytes/3_round_up",
        })
        .unwrap()
    {
        SourceUpdatePlanOutcome::Planned(packing) => packing,
        other => panic!("expected a planned source update: {other:?}"),
    };
    let useful = (new_tokens * ContextBudget::OUTPUT_TO_INPUT_PERCENT / 100)
        .max(1)
        .min(budget.useful_output());
    assert_eq!(
        packing.batches[0].reserved_output_tokens,
        useful + budget.reserved_reasoning,
        "source-update batch must add the reasoning allowance on top of its proportional answer"
    );
    assert_eq!(packing.batches[0].reserved_output_tokens, 21_300);

    // A change that needs ~15k source tokens fits now (the old Medium allowance
    // was 7,167) and reserves its proportional answer plus the allowance.
    let long_new = format!("{}\n", "B".repeat(44_999));
    let long_changes = SourceChanges.diff("A.\n", &long_new).unwrap();
    assert_eq!(long_changes.changes.len(), 1);
    let long_new_tokens = estimate_tokens(&long_changes.changes[0].new.text);
    assert!(long_new_tokens > 14_000);
    let long_packing = match SourceUpdatePlanner
        .plan(&SourceUpdatePlanningRequest {
            changes: &long_changes,
            budget,
            essential_input_tokens: 0,
            per_change_context_tokens: 0,
            estimator: "utf8_bytes/3_round_up",
        })
        .unwrap()
    {
        SourceUpdatePlanOutcome::Planned(packing) => packing,
        other => panic!("the raised source allowance should fit the long change: {other:?}"),
    };
    let expected_useful = (long_new_tokens * 160 / 100).min(budget.useful_output());
    assert_eq!(
        long_packing.batches[0].reserved_output_tokens,
        expected_useful + budget.reserved_reasoning
    );

    // Many small batches each add the allowance on top of their own proportional answer.
    let tight = ContextBudget {
        context_window: 123,
        reserved_output: 105,
        reserved_reasoning: 5,
        safety_headroom: 10,
        protocol_overhead: 5,
    };
    let small_changes = SourceChanges
        .diff(
            "A.\n\nKeep one.\n\nB.\n\nKeep two.\n\nC.\n",
            "X.\n\nKeep one.\n\nY.\n\nKeep two.\n\nZ.\n",
        )
        .unwrap();
    assert_eq!(small_changes.changes.len(), 3);
    let small_packing = match SourceUpdatePlanner
        .plan(&SourceUpdatePlanningRequest {
            changes: &small_changes,
            budget: tight,
            essential_input_tokens: 0,
            per_change_context_tokens: 0,
            estimator: "utf8_bytes/3_round_up",
        })
        .unwrap()
    {
        SourceUpdatePlanOutcome::Planned(packing) => packing,
        other => panic!("expected one batch per small change: {other:?}"),
    };
    assert_eq!(small_packing.batches.len(), 3);
    assert_eq!(
        small_packing
            .batches
            .iter()
            .map(|batch| (batch.index, batch.change_start, batch.change_end))
            .collect::<Vec<_>>(),
        vec![(0, 0, 1), (1, 1, 2), (2, 2, 3)]
    );
    assert!(
        small_packing
            .batches
            .iter()
            .all(|batch| batch.reserved_output_tokens == 6),
        "every small source-update batch must reserve useful output 1 plus reasoning allowance 5: {:?}",
        small_packing.batches
    );
}

struct Fixture {
    _root: TempDir,
    source: PathBuf,
    edition: PathBuf,
    editorial: Arc<EditorialManager>,
    locks: Arc<ChapterGenerationLocks>,
}

impl Fixture {
    fn with_manuscript(manuscript: &str) -> Self {
        let root = TempDir::new().unwrap();
        let source = root.path().join("source.md");
        fs::write(&source, manuscript).unwrap();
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
        Self {
            _root: root,
            source: source.parent().unwrap().to_path_buf(),
            edition,
            editorial,
            locks: Arc::new(ChapterGenerationLocks::new()),
        }
    }

    fn manager(&self) -> TranslationGenerationManager {
        TranslationGenerationManager::new(
            self.editorial.clone(),
            Arc::new(ContextBudgetEngine),
            Arc::new(PromptAssembler),
            Arc::new(StructuralValidator),
            self.locks.clone(),
        )
    }

    fn chapter(&self) -> ChapterId {
        self.editorial.open(&self.edition).unwrap().state.chapters[0].id
    }

    fn store(&self) -> OperationStore {
        OperationStore::new(&self.edition)
    }

    fn request(&self, chapter: ChapterId, effort: ReasoningEffort) -> GenerationRequest {
        GenerationRequest {
            chapter,
            source: self.source.clone(),
            model: ModelProvenance::new("fake", "deterministic/echo").unwrap(),
            budget: ContextBudget::for_generation_window(Some(1_000_000), effort),
            effort,
        }
    }
}

#[tokio::test]
async fn medium_reasoning_plans_and_dispatches_the_large_paragraph_with_total_max_tokens() {
    let paragraph = "x".repeat(42_822);
    let fixture = Fixture::with_manuscript(&format!("## One\n{paragraph}\n"));
    let chapter = fixture.chapter();
    let preview = fixture
        .manager()
        .preview(
            &fixture.edition,
            fixture.request(chapter, ReasoningEffort::Medium),
        )
        .unwrap();
    let GenerationPreview::Planned { operation, summary } = preview else {
        panic!("Medium reasoning at 1M should plan the large paragraph: {preview:?}");
    };
    assert_eq!(summary.reserved_output_per_batch, 54_067);
    assert_eq!(summary.reserved_reasoning_per_batch, 21_299);
    assert_eq!(summary.available_input, 1_000_000 - 54_067 - 8_192 - 512);
    assert_eq!(operation.budget.reserved_output, 54_067);
    assert_eq!(operation.budget.reserved_reasoning, 21_299);
    assert_eq!(operation.budget.reasoning_effort, ReasoningEffort::Medium);
    assert_eq!(operation.batches.len(), 1);
    assert_eq!(operation.batches[0].reserved_output_tokens, 54_067);

    let stored = fixture.store().lease().unwrap().load(operation.id).unwrap();
    assert_eq!(stored.budget.reserved_reasoning, 21_299);
    assert_eq!(stored.budget.reserved_output, 54_067);

    let provider = ScriptedProvider::new();
    let _ = fixture
        .manager()
        .run(&fixture.edition, operation.id, &provider)
        .await
        .unwrap();
    let calls = provider.calls();
    assert!(!calls.is_empty(), "the planned batch must be dispatched");
    assert!(
        calls
            .iter()
            .all(|call| call.reserved_output_tokens == 54_067
                && call.reasoning_effort == Some(ReasoningEffort::Medium)),
        "every provider call must carry the total completion reservation and effort: {calls:?}"
    );
}

#[tokio::test]
async fn old_operation_budget_without_reasoning_allowance_loads_and_validates_unchanged() {
    let paragraph = "x".repeat(42_822);
    let fixture = Fixture::with_manuscript(&format!("## One\n{paragraph}\n"));
    let chapter = fixture.chapter();
    let preview = fixture
        .manager()
        .preview(
            &fixture.edition,
            fixture.request(chapter, ReasoningEffort::Medium),
        )
        .unwrap();
    let GenerationPreview::Planned { operation, .. } = preview else {
        panic!("expected a plan: {preview:?}");
    };

    let mut legacy = serde_json::to_value(&operation).unwrap();
    legacy["budget"]
        .as_object_mut()
        .unwrap()
        .remove("reserved_reasoning");
    let loaded: ChapterOperation = serde_json::from_value(legacy).unwrap();
    assert_eq!(loaded.budget.reserved_reasoning, 0);
    assert_eq!(loaded.budget.reserved_output, 54_067);
    assert_eq!(loaded.batches, operation.batches);
    loaded.validate().unwrap();

    let mut invalid = serde_json::to_value(&operation).unwrap();
    invalid["budget"]["reserved_reasoning"] = serde_json::json!(54_067);
    let invalid: ChapterOperation = serde_json::from_value(invalid).unwrap();
    assert!(
        invalid.validate().is_err(),
        "a budget with no useful output beyond its reasoning allowance must be refused"
    );

    let legacy_budget: OperationBudget = serde_json::from_value(serde_json::json!({
        "context_window": 8192,
        "reserved_output": 400,
        "safety_headroom": 200,
        "protocol_overhead": 50,
        "reasoning_effort": "none",
    }))
    .unwrap();
    assert_eq!(legacy_budget.reserved_reasoning, 0);
    assert_eq!(legacy_budget.reserved_output, 400);
}

#[test]
fn docs_and_ui_labels_publish_the_reasoning_allowance_contract() {
    use std::{fs, path::Path};

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let docs = fs::read_to_string(root.join("docs/translation-planning-budget.md"))
        .expect("read docs/translation-planning-budget.md");
    let docs = docs.split_whitespace().collect::<Vec<_>>().join(" ");
    for expected in [
        "Reasoning effort is added on top of the useful answer reservation as an allowance, as a percentage of that reservation: `none` adds 5%, `minimal` adds 15%, `low` adds 50%, `medium` adds 65% and `high` adds 75%.",
        "The total completion reservation — useful answer plus reasoning allowance — is what the provider receives as `max_tokens`.",
        "Reasoning therefore consumes extra completion capacity and context-window room without shrinking the useful answer or the source a batch can carry.",
        "The limit comes from the useful answer reservation and output ratio, so choosing a model with a larger context window does not raise it; split the oversized paragraph in the source or choose a plan that reserves more useful output.",
        "Records written before the reasoning allowance was recorded load with a zero allowance; their recorded output reservation and planned batches are reused unchanged.",
    ] {
        assert!(docs.contains(expected), "docs must state {expected:?}");
    }

    let labels =
        fs::read_to_string(root.join("iriebook-tauri-ui/src/i18n/locales/en/translation.json"))
            .expect("read translation locale");
    assert!(
        labels.contains("\"outputReservation\": \"Output reservation per batch\""),
        "the plan summary must label the output reservation row"
    );
    assert!(
        labels.contains("\"reasoningAllowance\": \"Reasoning allowance\""),
        "the plan summary must label the reasoning allowance row"
    );

    let source =
        fs::read_to_string(root.join("iriebook/src/engines/translation/context_budget.rs"))
            .expect("read context budget");
    assert!(
        !source.contains("reasoning_share_percent"),
        "the old share-based reasoning carve-out must be gone"
    );
    assert!(
        source.contains("reasoning_allowance_percent"),
        "the budget must use the allowance policy"
    );
}
