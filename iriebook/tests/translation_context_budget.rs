//! Context budgeting: never split a paragraph, never truncate essential material, and
//! always report what elastic material was left out.

use iriebook::{
    engines::{
        traits::TranslationContextEngine,
        translation::context_budget::{
            Assembly, ContextBudget, ContextBudgetEngine, ContextRefusal, ContextRequest,
            ESTIMATOR, estimate_tokens, passages,
        },
    },
    utilities::{
        chapter_operations::{
            ChapterOperation, ModelProvenance, OperationBudget, Partition,
            PlannedBatch as OperationBatch, TranslationInputs, TranslationPlan,
        },
        editorial::SnapshotId,
        translation::EditionId,
        translation_chapters::ChapterId,
    },
};

const BUDGET: ContextBudget = ContextBudget {
    context_window: 200,
    reserved_output: 40,
    safety_headroom: 20,
    protocol_overhead: 10,
};

/// ~119 bytes, so 40 estimated tokens.
fn paragraph(letter: char) -> String {
    format!("{}\n\n", letter.to_string().repeat(117))
}

fn request<'a>(
    source: &'a str,
    instructions: &'a str,
    neighbours: &'a [&'a str],
) -> ContextRequest<'a> {
    request_with_reserve(source, instructions, neighbours, 0)
}

fn request_with_reserve<'a>(
    source: &'a str,
    instructions: &'a str,
    neighbours: &'a [&'a str],
    knowledge_reserve_tokens: u32,
) -> ContextRequest<'a> {
    ContextRequest {
        budget: BUDGET,
        preferred_input_tokens: None,
        instructions,
        chapter_source: source,
        previous_accepted: None,
        neighbours,
        knowledge_reserve_tokens,
    }
}

fn fits(assembly: Assembly) -> iriebook::engines::translation::context_budget::ContextPlan {
    match assembly {
        Assembly::Fits(plan) => plan,
        Assembly::Refused(refusal) => panic!("expected a plan, refused: {refusal:?}"),
    }
}

fn refused(assembly: Assembly) -> ContextRefusal {
    match assembly {
        Assembly::Fits(plan) => panic!("expected a refusal, planned: {plan:?}"),
        Assembly::Refused(refusal) => refusal,
    }
}

#[test]
fn passages_are_never_split_and_coverage_is_complete() {
    let source = ["a", "b", "c", "d", "e"]
        .iter()
        .map(|letter| paragraph(letter.chars().next().unwrap()))
        .collect::<String>();
    let plan = fits(
        ContextBudgetEngine
            .assemble(&request(&source, "", &[]))
            .unwrap(),
    );
    assert_eq!(plan.summary.passage_count, 5);
    assert_eq!(plan.batches.len(), 2);
    assert_eq!(plan.batches[0].passage_start, 0);
    assert_eq!(plan.batches[0].passage_end, 3);
    assert_eq!(plan.batches[1].passage_start, 3);
    assert_eq!(plan.batches[1].passage_end, 5);
    // Contiguous coverage: no passage is dropped, duplicated or moved.
    for pair in plan.batches.windows(2) {
        assert_eq!(pair[0].passage_end, pair[1].passage_start);
    }
    let available = BUDGET.available_input();
    for batch in &plan.batches {
        assert!(
            batch.estimated_input_tokens <= available,
            "batch {} overran the window",
            batch.index
        );
        assert_eq!(batch.reserved_output_tokens, BUDGET.reserved_output);
    }
}

#[test]
fn protocol_overhead_is_part_of_every_batch_budget() {
    // 195 UTF-8 bytes estimate to 65 tokens. Two fit the passage capacity (130), but the
    // batch's protocol overhead is also part of what is sent. The packer must reserve it
    // before deciding the two paragraphs belong together.
    let paragraph = format!("{}\n\n", "x".repeat(193));
    let source = [paragraph.clone(), paragraph].concat();
    let plan = fits(
        ContextBudgetEngine
            .assemble(&request(&source, "", &[]))
            .unwrap(),
    );
    assert_eq!(plan.batches.len(), 2);
    let available = BUDGET.available_input();
    for batch in &plan.batches {
        assert!(
            batch.estimated_input_tokens <= available,
            "batch {} overran available input: {} > {available}",
            batch.index,
            batch.estimated_input_tokens
        );
    }
}

#[test]
fn essential_instructions_that_do_not_fit_are_refused_not_truncated() {
    let source = paragraph('a');
    let instructions = "Required instruction. ".repeat(40);
    let refusal = refused(
        ContextBudgetEngine
            .assemble(&request(&source, &instructions, &[]))
            .unwrap(),
    );
    assert!(
        refusal.message.contains("Nothing is truncated"),
        "{refusal:?}"
    );
    assert!(matches!(
        refusal.reason,
        iriebook::engines::translation::context_budget::RefusalReason::EssentialContextExceedsBudget { .. }
    ));
    assert!(refusal.summary.batches.is_empty());
}

#[test]
fn an_oversized_paragraph_is_refused_rather_than_split_or_dropped() {
    let source = format!("{}\n\n", "x".repeat(2000));
    let refusal = refused(
        ContextBudgetEngine
            .assemble(&request(&source, "", &[]))
            .unwrap(),
    );
    assert!(matches!(
        refusal.reason,
        iriebook::engines::translation::context_budget::RefusalReason::PassageExceedsBudget { .. }
    ));
    assert!(refusal.summary.batches.is_empty());
}

#[test]
fn elastic_neighbours_are_trimmed_first_and_reported() {
    let source = paragraph('a');
    let near = paragraph('n');
    let far = paragraph('f').repeat(10);
    let neighbours = [near.as_str(), far.as_str()];
    let plan = fits(
        ContextBudgetEngine
            .assemble(&request(&source, "", &neighbours))
            .unwrap(),
    );
    // The first neighbour fits; the oversized second one does not, and that is disclosed.
    assert_eq!(plan.selected_neighbours, vec![0]);
    assert!(plan.summary.included_neighbour_tokens > 0);
    assert_eq!(plan.summary.omitted_neighbour_count, 1);
    assert_eq!(plan.batches.len(), 1);
}

#[test]
fn planning_is_deterministic() {
    let source = ["a", "b", "c"]
        .iter()
        .map(|c| paragraph(c.chars().next().unwrap()))
        .collect::<String>();
    let first = fits(
        ContextBudgetEngine
            .assemble(&request(&source, "Guidance.", &[]))
            .unwrap(),
    );
    let second = fits(
        ContextBudgetEngine
            .assemble(&request(&source, "Guidance.", &[]))
            .unwrap(),
    );
    assert_eq!(first, second);
    assert_eq!(first.summary.estimator, ESTIMATOR);
}

#[test]
fn a_window_that_cannot_reserve_output_is_refused() {
    let source = paragraph('a');
    let tiny = ContextBudget {
        context_window: 50,
        reserved_output: 40,
        safety_headroom: 20,
        protocol_overhead: 10,
    };
    let refusal = refused(
        ContextBudgetEngine
            .assemble(&ContextRequest {
                budget: tiny,
                preferred_input_tokens: None,
                instructions: "",
                chapter_source: &source,
                previous_accepted: None,
                neighbours: &[],
                knowledge_reserve_tokens: 0,
            })
            .unwrap(),
    );
    assert!(refusal.message.contains("larger model"), "{refusal:?}");
}

#[test]
fn estimates_stay_conservative_for_ascii_and_multibyte_text() {
    assert_eq!(estimate_tokens(""), 1);
    assert_eq!(estimate_tokens("abcd"), 2);
    assert_eq!(estimate_tokens("abc"), 1);
    // Three UTF-8 bytes per CJK character still yields at least one token per character.
    assert_eq!(estimate_tokens("汉字"), 2);
}

#[test]
fn a_planned_context_maps_onto_a_durable_operation() {
    let source = ["a", "b", "c"]
        .iter()
        .map(|c| paragraph(c.chars().next().unwrap()))
        .collect::<String>();
    let plan = fits(
        ContextBudgetEngine
            .assemble(&request(&source, "", &[]))
            .unwrap(),
    );
    let operation = ChapterOperation::translate(
        TranslationPlan {
            edition_id: EditionId::new(),
            chapter: ChapterId::new(),
            attempt: 1,
            supersedes: None,
            model: ModelProvenance::new("fake", "deterministic/echo").unwrap(),
            budget: OperationBudget {
                context_window: BUDGET.context_window,
                reserved_output: BUDGET.reserved_output,
                safety_headroom: BUDGET.safety_headroom,
                protocol_overhead: BUDGET.protocol_overhead,
                reasoning_effort: iriebook::utilities::chapter_operations::ReasoningEffort::None,
            },
            inputs: TranslationInputs {
                source_manuscript: SnapshotId::for_text("manuscript"),
                chapter_source: SnapshotId::for_text(&source),
                previous_source: None,
                previous_accepted: None,
                instructions: None,
                knowledge: None,
                source_language: Some("ro".into()),
                target_language: Some("en".into()),
            },
            batches: plan
                .batches
                .iter()
                .map(|batch| {
                    OperationBatch::planned(
                        batch.index,
                        batch.passage_start,
                        batch.passage_end,
                        batch.estimated_input_tokens,
                        batch.reserved_output_tokens,
                    )
                })
                .collect(),
            estimator: ESTIMATOR.into(),
            partition: Partition::new("blank_line_paragraphs/v1", "sha256:fixture").unwrap(),
            knowledge_selector: None,
            knowledge_facts: None,
        },
        chrono::Utc::now(),
    )
    .unwrap();
    assert_eq!(operation.batches.len(), plan.batches.len());
    assert_eq!(operation.resumable_batches().len(), plan.batches.len());
}

#[test]
fn segmentation_keeps_every_byte_of_the_source() {
    let source = "First.\r\n\r\nSecond.\n\n\nThird.";
    let parsed = passages(source);
    let rebuilt = parsed
        .iter()
        .map(|passage| passage.text)
        .collect::<String>();
    assert_eq!(rebuilt, source);
}

#[test]
fn a_knowledge_reserve_is_reported_and_packing_accounts_for_it() {
    let source: String = ["a", "b", "c"]
        .iter()
        .map(|c| paragraph(c.chars().next().unwrap()))
        .collect::<String>();
    let without = fits(
        ContextBudgetEngine
            .assemble(&request(&source, "", &[]))
            .unwrap(),
    );
    assert_eq!(without.summary.knowledge_reserve_tokens, 0);
    assert_eq!(without.batches.len(), 1);
    assert_eq!(without.summary.batches[0].estimated_input_tokens, 120 + 10);

    let with = fits(
        ContextBudgetEngine
            .assemble(&request_with_reserve(&source, "", &[], 20))
            .unwrap(),
    );
    assert_eq!(with.summary.knowledge_reserve_tokens, 20);
    // 130 available - 20 reserved leaves room for two paragraphs, so the third needs a batch.
    assert_eq!(with.batches.len(), 2);
    assert_eq!(with.summary.batches[0].estimated_input_tokens, 20 + 80 + 10);
    assert_eq!(with.summary.batches[1].estimated_input_tokens, 20 + 40 + 10);
}

#[test]
fn a_reserve_that_leaves_no_room_for_source_refuses_with_its_own_reason() {
    let source = paragraph('a');
    let instructions = "x".repeat(240); // 80 estimated tokens
    let refusal = refused(
        ContextBudgetEngine
            .assemble(&request_with_reserve(&source, &instructions, &[], 60))
            .unwrap(),
    );
    assert!(
        matches!(
            refusal.reason,
            iriebook::engines::translation::context_budget::RefusalReason::KnowledgeReserveExceedsBudget { .. }
        ),
        "{refusal:?}"
    );
    assert!(refusal.message.contains("knowledge reserve"), "{refusal:?}");
}

#[test]
fn paired_units_are_packed_by_both_halves_and_never_split() {
    use iriebook::engines::translation::packing::aligned_units;

    let source = [paragraph('a'), paragraph('b'), paragraph('c')].concat();
    let translation = [paragraph('x'), paragraph('y'), paragraph('z')].concat();
    let units = aligned_units(&source, &translation).unwrap();
    let plan = fits(
        ContextBudgetEngine
            .assemble_units(&request(&source, "", &[]), &units)
            .unwrap(),
    );
    // One paired unit is two paragraphs of ~40 tokens; two would already exceed the 130-token
    // capacity, so the packer must split between pairs and never inside one.
    assert_eq!(plan.batches.len(), 3);
    assert_eq!(plan.summary.passage_count, 3);
    assert_eq!(plan.batches[0].estimated_input_tokens, 40 + 40 + 10);
    assert_eq!(plan.batches[0].passage_start, 0);
    assert_eq!(plan.batches[0].passage_end, 1);
    // The single-text packer still puts the same three paragraphs in one batch.
    let single = fits(
        ContextBudgetEngine
            .assemble(&request(&source, "", &[]))
            .unwrap(),
    );
    assert_eq!(single.batches.len(), 1);
}
