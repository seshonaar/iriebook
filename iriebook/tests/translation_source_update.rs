//! M5.3: bounded source-update planning and durable operation identity.

use iriebook::{
    engines::{
        traits::{SourceEvolutionEngine, SourceUpdatePlanningEngine},
        translation::{
            context_budget::ContextBudget,
            contracts::{SourceChanges, SourceUpdatePlanner},
            source_update_planning::{
                SOURCE_UPDATE_PLANNER, SourceUpdatePlanOutcome, SourceUpdatePlanningRequest,
            },
        },
    },
    utilities::{
        chapter_operations::{
            BatchScope, ChapterOperation, ModelProvenance, OperationBudget, OperationKind,
            OperationWork, Partition, PlannedBatch, SourceUpdateInputs, SourceUpdatePlan,
            SourceUpdateWork,
        },
        editorial::SnapshotId,
        hash::Sha256Digest,
        source_evolution::SourceChangeSet,
        translation_chapters::ChapterId,
    },
};

fn budget(available: u32) -> ContextBudget {
    ContextBudget {
        context_window: available + 115,
        reserved_output: 100,
        reserved_reasoning: 0,
        safety_headroom: 10,
        protocol_overhead: 5,
    }
}

fn three_changes() -> SourceChangeSet {
    SourceChanges
        .diff(
            "A.\n\nKeep one.\n\nB.\n\nKeep two.\n\nC.\n",
            "X.\n\nKeep one.\n\nY.\n\nKeep two.\n\nZ.\n",
        )
        .unwrap()
}

fn packing(
    outcome: SourceUpdatePlanOutcome,
) -> iriebook::engines::translation::source_update_planning::SourceUpdatePacking {
    match outcome {
        SourceUpdatePlanOutcome::Planned(packing) => packing,
        other => panic!("expected a planned packing, got {other:?}"),
    }
}

fn request<'a>(
    changes: &'a SourceChangeSet,
    budget: ContextBudget,
    essential_input_tokens: u32,
) -> SourceUpdatePlanningRequest<'a> {
    SourceUpdatePlanningRequest {
        changes,
        budget,
        essential_input_tokens,
        per_change_context_tokens: 0,
        estimator: "test_estimator/v1",
    }
}

#[test]
fn a_no_change_set_is_not_a_plan() {
    let changes = SourceChanges.diff("A.\n", "A.\n").unwrap();
    assert!(matches!(
        SourceUpdatePlanner
            .plan(&request(&changes, budget(100), 0))
            .unwrap(),
        SourceUpdatePlanOutcome::NoChanges
    ));
}

#[test]
fn changes_are_packed_in_order_with_contiguous_cluster_scopes() {
    let changes = three_changes();
    let packing = packing(
        SourceUpdatePlanner
            .plan(&request(&changes, budget(1000), 10))
            .unwrap(),
    );
    assert_eq!(packing.batches.len(), 1);
    let batch = &packing.batches[0];
    assert_eq!(batch.index, 0);
    assert_eq!(batch.change_start, 0);
    assert_eq!(batch.change_end, 3);
    assert!(batch.estimated_input_tokens >= 10);
    assert!(batch.reserved_output_tokens > 0);
    assert_eq!(packing.partition.algorithm, SOURCE_UPDATE_PLANNER);
    assert!(packing.partition.digest.starts_with("sha256:"));
}

#[test]
fn reasoning_allowance_is_added_on_top_of_a_change_output_reservation() {
    let changes = SourceChanges.diff("A.\n", "B.\n").unwrap();
    let budget = ContextBudget {
        context_window: 500,
        reserved_output: 105,
        reserved_reasoning: 5,
        safety_headroom: 10,
        protocol_overhead: 5,
    };
    let packing = packing(
        SourceUpdatePlanner
            .plan(&request(&changes, budget, 0))
            .unwrap(),
    );
    assert_eq!(packing.batches.len(), 1);
    assert_eq!(packing.batches[0].reserved_output_tokens, 6);
}

#[test]
fn a_tight_budget_splits_between_changes_but_never_inside_one() {
    let changes = three_changes();
    let packing = packing(
        SourceUpdatePlanner
            .plan(&request(&changes, budget(3), 0))
            .unwrap(),
    );
    assert_eq!(packing.batches.len(), 3);
    assert_eq!(
        packing
            .batches
            .iter()
            .map(|batch| (batch.change_start, batch.change_end))
            .collect::<Vec<_>>(),
        vec![(0, 1), (1, 2), (2, 3)]
    );
    assert!(
        packing
            .batches
            .iter()
            .all(|batch| batch.estimated_input_tokens > 0 && batch.reserved_output_tokens > 0)
    );
}

#[test]
fn essential_context_that_does_not_fit_is_refused_rather_than_truncated() {
    let changes = three_changes();
    assert!(matches!(
        SourceUpdatePlanner
            .plan(&request(&changes, budget(10), 10))
            .unwrap(),
        SourceUpdatePlanOutcome::Refused(refusal)
            if matches!(
                refusal.reason,
                iriebook::engines::translation::source_update_planning::SourceUpdateRefusalReason::EssentialContextExceedsBudget { .. }
            )
    ));
}

#[test]
fn a_single_change_that_cannot_fit_is_refused() {
    let changes = SourceChanges
        .diff(
            "A long source sentence.\n",
            "A much longer changed sentence.\n",
        )
        .unwrap();
    assert!(matches!(
        SourceUpdatePlanner
            .plan(&request(&changes, budget(1), 0))
            .unwrap(),
        SourceUpdatePlanOutcome::Refused(refusal)
            if matches!(
                refusal.reason,
                iriebook::engines::translation::source_update_planning::SourceUpdateRefusalReason::ChangeExceedsBudget { .. }
            )
    ));
}

#[test]
fn planning_is_deterministic_and_records_the_same_partition() {
    let changes = three_changes();
    let first = packing(
        SourceUpdatePlanner
            .plan(&request(&changes, budget(3), 0))
            .unwrap(),
    );
    let second = packing(
        SourceUpdatePlanner
            .plan(&request(&changes, budget(3), 0))
            .unwrap(),
    );
    assert_eq!(first, second);
}

fn update_inputs(changes: &SourceChangeSet) -> SourceUpdateInputs {
    SourceUpdateInputs::new(
        SnapshotId::for_text("observed manuscript\n"),
        SnapshotId::for_text("## One\nOld\n\n"),
        SnapshotId::for_text("## One\nNew\n\n"),
        Some(SnapshotId::for_text("accepted translation\n")),
        SnapshotId::for_text("working translation\n"),
        None,
        "ro",
        "en",
        "en",
        changes,
    )
    .unwrap()
}

fn update_plan(changes: &SourceChangeSet) -> SourceUpdatePlan {
    let batch_count = changes.changes.len() as u32;
    SourceUpdatePlan {
        edition_id: iriebook::utilities::translation::EditionId::new(),
        chapter: ChapterId::new(),
        attempt: 1,
        supersedes: None,
        model: ModelProvenance::new("test", "test-model").unwrap(),
        budget: OperationBudget {
            context_window: 1000,
            reserved_output: 100,
            reserved_reasoning: 0,
            safety_headroom: 10,
            protocol_overhead: 5,
            reasoning_effort: Default::default(),
        },
        inputs: update_inputs(changes),
        batches: vec![
            PlannedBatch::planned(0, 0, batch_count, 100, 50)
                .with_scope(BatchScope::change_clusters(0, batch_count)),
        ],
        estimator: "test_estimator/v1".into(),
        partition: Partition::new(SOURCE_UPDATE_PLANNER, "sha256:test").unwrap(),
    }
}

#[test]
fn a_source_update_operation_names_its_kind_and_change_evidence() {
    let changes = three_changes();
    let operation =
        ChapterOperation::update_source(update_plan(&changes), chrono::Utc::now()).unwrap();
    assert_eq!(operation.kind(), OperationKind::SourceUpdate);
    assert_eq!(operation.source_update().unwrap().inputs.changes.count, 3);
    assert_eq!(
        operation.source_update().unwrap().inputs.changes.digest,
        changes.digest
    );
    assert!(operation.translation().is_err());
    assert!(operation.assessment().is_err());
}

#[test]
fn source_update_batches_must_cover_every_change_once_in_order() {
    let changes = three_changes();
    let mut operation =
        ChapterOperation::update_source(update_plan(&changes), chrono::Utc::now()).unwrap();
    operation.batches[0].scope = BatchScope::change_clusters(1, 3);
    assert!(operation.validate().is_err());

    operation.batches[0].scope = BatchScope::change_clusters(0, 2);
    assert!(operation.validate().is_err());
}

#[test]
fn source_update_resume_refuses_changed_evidence_or_partition() {
    let changes = three_changes();
    let operation =
        ChapterOperation::update_source(update_plan(&changes), chrono::Utc::now()).unwrap();
    assert_eq!(
        operation.resume_verdict(&operation.work),
        iriebook::utilities::chapter_operations::ResumeVerdict::Matches
    );

    let mut changed = operation.work.clone();
    if let OperationWork::SourceUpdate(work) = &mut changed {
        work.inputs.changes.digest = Sha256Digest::of("different changes");
    }
    assert_eq!(
        operation.resume_verdict(&changed),
        iriebook::utilities::chapter_operations::ResumeVerdict::EvidenceChanged
    );

    let mut repartitioned = operation.work.clone();
    if let OperationWork::SourceUpdate(work) = &mut repartitioned {
        work.partition = Partition::new("other_planner/v1", "sha256:other").unwrap();
    }
    assert_eq!(
        operation.resume_verdict(&repartitioned),
        iriebook::utilities::chapter_operations::ResumeVerdict::PartitionChanged
    );
}

#[test]
fn source_update_inputs_refuse_an_empty_or_unchanged_change_set() {
    let unchanged = SourceChanges.diff("A.\n", "A.\n").unwrap();
    assert!(
        SourceUpdateInputs::new(
            SnapshotId::for_text("manuscript\n"),
            SnapshotId::for_text("A.\n"),
            SnapshotId::for_text("A.\n"),
            None,
            SnapshotId::for_text("translation\n"),
            None,
            "ro",
            "en",
            "en",
            &unchanged,
        )
        .is_err()
    );
}

#[test]
fn a_source_update_work_record_round_trips_through_json() {
    let changes = three_changes();
    let operation =
        ChapterOperation::update_source(update_plan(&changes), chrono::Utc::now()).unwrap();
    let encoded = serde_json::to_string(&operation).unwrap();
    let decoded: ChapterOperation = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, operation);
    let work: &SourceUpdateWork = decoded.source_update().unwrap();
    assert_eq!(work.inputs.changes.count, 3);
}

#[test]
fn frozen_change_evidence_must_match_a_freshly_recomputed_change_set() {
    let changes = three_changes();
    let inputs = update_inputs(&changes);
    assert!(inputs.change_evidence_matches(&changes));

    let recomputed = SourceChanges
        .diff(
            "A.\n\nKeep one.\n\nDifferent.\n\nKeep two.\n\nC.\n",
            "X.\n\nKeep one.\n\nY.\n\nKeep two.\n\nZ.\n",
        )
        .unwrap();
    assert!(!inputs.change_evidence_matches(&recomputed));
}

#[test]
fn per_change_context_is_counted_in_the_batch_capacity() {
    let changes = three_changes();
    let mut request = request(&changes, budget(6), 0);
    request.per_change_context_tokens = 1;
    let packing = packing(SourceUpdatePlanner.plan(&request).unwrap());
    assert!(packing.batches.len() > 1);
}

#[test]
fn source_update_uses_the_shared_language_shape_rule() {
    let changes = three_changes();
    assert!(
        SourceUpdateInputs::new(
            SnapshotId::for_text("observed manuscript\n"),
            SnapshotId::for_text("## One\nOld\n\n"),
            SnapshotId::for_text("## One\nNew\n\n"),
            None,
            SnapshotId::for_text("working translation\n"),
            None,
            "not a language tag",
            "en",
            "en",
            &changes,
        )
        .is_err()
    );
}
