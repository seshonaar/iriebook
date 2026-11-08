//! M5.4: source-update prompt, model resolution, and immutable proposal store.

use iriebook::{
    engines::{
        traits::{SourceEvolutionEngine, SourceUpdatePromptEngine},
        translation::{
            context_budget::estimate_tokens,
            contracts::{SourceChanges, SourceUpdatePrompts},
            source_update_prompt::{SourceUpdatePrompt, budget_counts},
        },
    },
    resource_access::source_update_proposal_store::SourceUpdateProposalStore,
    utilities::{
        chapter_operations::{ModelProvenance, OperationBudget, OperationId, SourceUpdateInputs},
        editorial::SnapshotId,
        hash::sha256_hex,
        source_evolution::{SourceChangeKind, SourceChangeSet},
        source_update_proposal::{
            ProposalViolation, SOURCE_UPDATE_PROMPT, SourceUpdateAction, SourceUpdateEdit,
            SourceUpdateProposal, SourceUpdateProvenance, resolve_model_response,
        },
        translation::EditionId,
        translation_chapters::ChapterId,
    },
};
use std::fs;

fn changes() -> SourceChangeSet {
    SourceChanges
        .diff(
            "Keep.\n\nOld.\n\nKeep A.\n\nDelete me.\n\nKeep B.\n\nKeep C.\n",
            "Keep.\n\nNew.\n\nKeep A.\n\nKeep B.\n\nInserted.\n\nKeep C.\n",
        )
        .unwrap()
}

fn change_id(changes: &SourceChangeSet, kind: SourceChangeKind) -> String {
    changes
        .changes
        .iter()
        .find(|change| change.kind == kind)
        .unwrap()
        .id
        .to_string()
}

fn working() -> &'static str {
    "Keep translation.\n\nOld translation.\n\nKeep A translation.\n\nDelete translation.\n\nKeep B translation.\n\nKeep C translation.\n"
}

fn response(changes: &SourceChangeSet) -> String {
    format!(
        r#"{{"edits":[
          {{"change":"{}","action":"replace","target":"Old translation.","replacement":"New translation.","rationale":"Source replacement."}},
          {{"change":"{}","action":"insert_before","target":"Keep C translation.","replacement":"Inserted translation.","rationale":"Source insertion."}},
          {{"change":"{}","action":"delete","target":"Delete translation.","rationale":"Source deletion."}}
        ]}}"#,
        change_id(changes, SourceChangeKind::Replace),
        change_id(changes, SourceChangeKind::Insert),
        change_id(changes, SourceChangeKind::Delete),
    )
}

fn inputs(changes: &SourceChangeSet) -> SourceUpdateInputs {
    SourceUpdateInputs::new(
        SnapshotId::for_text("observed manuscript\n"),
        SnapshotId::for_text("covered chapter\n"),
        SnapshotId::for_text("observed chapter\n"),
        Some(SnapshotId::for_text("accepted translation\n")),
        SnapshotId::for_text(working()),
        Some(SnapshotId::for_text("Instructions\n")),
        None,
        "ro",
        "en",
        "en",
        changes,
    )
    .unwrap()
}

fn provenance(changes: &SourceChangeSet, operation: OperationId) -> SourceUpdateProvenance {
    SourceUpdateProvenance {
        operation,
        edition_id: EditionId::new(),
        chapter: ChapterId::new(),
        model: ModelProvenance::new("test", "test-model").unwrap(),
        budget: OperationBudget {
            context_window: 8_000,
            reserved_output: 1_000,
            safety_headroom: 100,
            protocol_overhead: 512,
            reasoning_effort: Default::default(),
        },
        prompt: "caller-supplied".into(),
        created_at: chrono::Utc::now(),
        inputs: inputs(changes),
    }
}

fn proposal(changes: &SourceChangeSet) -> SourceUpdateProposal {
    let operation = OperationId::new();
    let edits = resolve_model_response(operation, &response(changes), changes).unwrap();
    SourceUpdateProposal::new(provenance(changes, operation), changes.clone(), edits).unwrap()
}

#[test]
fn the_prompt_carries_change_ids_working_text_and_the_json_contract() {
    let changes = changes();
    let prompt = SourceUpdatePrompt {
        source_language: "ro",
        target_language: "en",
        review_language: "en",
        instructions: "Keep the irony.",
        knowledge: "Voice: dry.",
        accepted: Some("Accepted wording."),
        working: working(),
        changes: &changes.changes,
    };
    let messages = SourceUpdatePrompts.messages(&prompt);
    let system = &messages[0].content;
    let user = &messages[1].content;
    assert!(system.contains("strict JSON"));
    assert!(system.contains("exactly once"));
    assert!(system.contains("Keep the irony."));
    assert!(system.contains("Voice: dry."));
    assert!(user.contains(&changes.changes[0].id.to_string()));
    assert!(user.contains("Current working translation"));
    assert!(user.contains("Old translation."));
    assert!(user.contains("Previously accepted translation"));
    assert!(user.contains("Source changes"));
}

#[test]
fn prompt_budget_counts_are_derived_from_the_exact_prompt_inputs() {
    let changes = changes();
    let prompt = SourceUpdatePrompt {
        source_language: "ro",
        target_language: "en",
        review_language: "en",
        instructions: "Keep the irony.",
        knowledge: "Voice: dry.",
        accepted: Some("Accepted wording."),
        working: working(),
        changes: &changes.changes,
    };
    let counts = budget_counts(&prompt);
    assert_eq!(
        counts.essential_input_tokens,
        estimate_tokens("Keep the irony.")
            + estimate_tokens("Voice: dry.")
            + estimate_tokens("Accepted wording.")
            + estimate_tokens(working())
    );
    assert_eq!(counts.per_change_context_tokens, 0);
}

#[test]
fn prompt_assembly_is_deterministic() {
    let changes = changes();
    let prompt = SourceUpdatePrompt {
        source_language: "ro",
        target_language: "en",
        review_language: "en",
        instructions: "",
        knowledge: "",
        accepted: None,
        working: working(),
        changes: &changes.changes,
    };
    assert_eq!(
        SourceUpdatePrompts.messages(&prompt),
        SourceUpdatePrompts.messages(&prompt)
    );
}

#[test]
fn a_valid_response_resolves_to_engine_owned_edits() {
    let changes = changes();
    let edits = resolve_model_response(OperationId::new(), &response(&changes), &changes).unwrap();
    assert_eq!(edits.len(), 3);
    assert!(edits.iter().all(|edit| !edit.id.is_nil()));
    assert_eq!(edits[0].action, SourceUpdateAction::Replace);
    assert_eq!(edits[1].action, SourceUpdateAction::InsertBefore);
    assert_eq!(edits[2].action, SourceUpdateAction::Delete);
    assert!(edits[2].replacement.is_none());
}

#[test]
fn a_partial_response_is_a_partial_proposal_not_a_coverage_claim() {
    let changes = changes();
    let partial = format!(
        r#"{{"edits":[{{"change":"{}","action":"delete","target":"Delete translation."}}]}}"#,
        change_id(&changes, SourceChangeKind::Delete)
    );
    let operation = OperationId::new();
    let edits = resolve_model_response(operation, &partial, &changes).unwrap();
    let proposal =
        SourceUpdateProposal::new(provenance(&changes, operation), changes.clone(), edits).unwrap();
    assert_eq!(proposal.edits.len(), 1);
    assert_eq!(proposal.unaddressed().len(), 2);
}

#[test]
fn action_mismatch_unknown_and_duplicate_changes_are_refused() {
    let changes = changes();
    let replace = change_id(&changes, SourceChangeKind::Replace);
    let insert = change_id(&changes, SourceChangeKind::Insert);
    let delete = change_id(&changes, SourceChangeKind::Delete);

    let mismatch = format!(
        r#"{{"edits":[{{"change":"{}","action":"delete","target":"Old translation."}}]}}"#,
        replace
    );
    assert!(matches!(
        resolve_model_response(OperationId::new(), &mismatch, &changes),
        Err(ProposalViolation::ActionMismatch { .. })
    ));

    let unknown = r#"{"edits":[{"change":"0000000000000000000000000000000000000000000000000000000000000000","action":"delete","target":"x"}]}"#;
    assert!(matches!(
        resolve_model_response(OperationId::new(), unknown, &changes),
        Err(ProposalViolation::UnknownChange { .. })
    ));

    let duplicate = format!(
        r#"{{"edits":[
          {{"change":"{insert}","action":"insert_before","target":"Keep C translation.","replacement":"A."}},
          {{"change":"{insert}","action":"insert_after","target":"Keep C translation.","replacement":"B."}}
        ]}}"#
    );
    assert!(matches!(
        resolve_model_response(OperationId::new(), &duplicate, &changes),
        Err(ProposalViolation::DuplicateChange { .. })
    ));

    let empty_delete_replacement = format!(
        r#"{{"edits":[{{"change":"{delete}","action":"delete","target":"Delete translation.","replacement":"x"}}]}}"#
    );
    assert!(matches!(
        resolve_model_response(OperationId::new(), &empty_delete_replacement, &changes),
        Err(ProposalViolation::InvalidReplacement { .. })
    ));

    let empty_target = format!(
        r#"{{"edits":[{{"change":"{replace}","action":"replace","target":"  ","replacement":"x"}}]}}"#
    );
    assert!(matches!(
        resolve_model_response(OperationId::new(), &empty_target, &changes),
        Err(ProposalViolation::EmptyTarget { .. })
    ));

    assert!(matches!(
        resolve_model_response(OperationId::new(), "not json", &changes),
        Err(ProposalViolation::Malformed(_))
    ));
}

#[test]
fn a_proposal_validates_its_change_identity_and_edits() {
    let changes = changes();
    let proposal = proposal(&changes);
    assert_eq!(proposal.provenance.prompt, SOURCE_UPDATE_PROMPT);
    proposal.validate().unwrap();

    let mut wrong_identity = proposal.clone();
    wrong_identity.provenance.inputs.changes.digest =
        iriebook::utilities::hash::Sha256Digest::of("different changes");
    assert!(wrong_identity.validate().is_err());

    let mut duplicate = proposal.clone();
    duplicate.edits.push(duplicate.edits[0].clone());
    assert!(duplicate.validate().is_err());
}

#[test]
fn the_store_publishes_once_reads_back_and_validates_the_change_set() {
    let root = tempfile::tempdir().unwrap();
    let edition = root.path().join("edition");
    fs::create_dir(&edition).unwrap();
    let changes = changes();
    let proposal = proposal(&changes);
    let store = SourceUpdateProposalStore::new(&edition);
    store.publish(&proposal).unwrap();
    assert_eq!(
        store.read(proposal.provenance.operation).unwrap(),
        Some(proposal.clone())
    );
    assert_eq!(store.list().unwrap(), vec![proposal.clone()]);
    assert!(store.publish(&proposal).is_err());

    // A proposal file carrying an invalid change set must not read as a proposal.
    let mut invalid = proposal.clone();
    invalid.change_set.changes[0].id = invalid.change_set.changes[1].id.clone();
    let folder = edition.join(".iriebook/translation/source-updates");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join(format!("{}.json", invalid.provenance.operation)),
        serde_json::to_vec(&invalid).unwrap(),
    )
    .unwrap();
    assert!(store.read(invalid.provenance.operation).is_err());
}

#[test]
fn a_proposal_round_trips_on_disk_and_the_store_list_is_ordered() {
    let root = tempfile::tempdir().unwrap();
    let edition = root.path().join("edition");
    fs::create_dir(&edition).unwrap();
    let changes = changes();
    let first = proposal(&changes);
    let mut second = proposal(&changes);
    second.provenance.created_at = first.provenance.created_at + chrono::Duration::seconds(1);
    let store = SourceUpdateProposalStore::new(&edition);
    store.publish(&first).unwrap();
    store.publish(&second).unwrap();
    let listed = store.list().unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].provenance.operation, first.provenance.operation);
    assert_eq!(listed[1].provenance.operation, second.provenance.operation);
}

#[test]
fn empty_rationales_and_invalid_change_sets_are_refused() {
    let changes = changes();
    let replace = change_id(&changes, SourceChangeKind::Replace);
    let empty_rationale = format!(
        r#"{{"edits":[{{"change":"{replace}","action":"replace","target":"Old translation.","replacement":"New translation.","rationale":"  "}}]}}"#
    );
    assert!(matches!(
        resolve_model_response(OperationId::new(), &empty_rationale, &changes),
        Err(ProposalViolation::EmptyRationale { .. })
    ));

    let mut invalid = changes.clone();
    invalid.changes[1].id = invalid.changes[0].id.clone();
    assert!(matches!(
        resolve_model_response(OperationId::new(), &response(&invalid), &invalid),
        Err(ProposalViolation::InvalidChangeSet(_))
    ));
}

#[test]
fn a_proposal_rejects_two_edits_for_one_change() {
    let changes = changes();
    let mut proposal = proposal(&changes);
    let mut second = proposal.edits[0].clone();
    second.id = uuid::Uuid::new_v4();
    proposal.edits.push(second);
    assert!(proposal.validate().is_err());
}

#[test]
fn delete_with_an_empty_replacement_is_invalid_in_both_paths() {
    let changes = changes();
    let delete = change_id(&changes, SourceChangeKind::Delete);
    let response = format!(
        r#"{{"edits":[{{"change":"{delete}","action":"delete","target":"Delete translation.","replacement":""}}]}}"#
    );
    assert!(matches!(
        resolve_model_response(OperationId::new(), &response, &changes),
        Err(ProposalViolation::InvalidReplacement { .. })
    ));

    let mut proposal = proposal(&changes);
    let delete_edit = proposal
        .edits
        .iter_mut()
        .find(|edit| edit.action == SourceUpdateAction::Delete)
        .unwrap();
    delete_edit.replacement = Some(String::new());
    assert!(proposal.validate().is_err());
}

#[test]
fn the_prompt_policy_identity_is_pinned_to_its_reviewed_text() {
    // The fixture is frozen. Changing either message template or this fixture is a prompt
    // policy review and requires bumping SOURCE_UPDATE_PROMPT.
    let changes = changes();
    let prompt = SourceUpdatePrompt {
        source_language: "ro",
        target_language: "en",
        review_language: "en",
        instructions: "SENTINEL_INSTRUCTIONS",
        knowledge: "SENTINEL_KNOWLEDGE",
        accepted: Some("SENTINEL_ACCEPTED"),
        working: "SENTINEL_WORKING",
        changes: &changes.changes,
    };
    let messages = SourceUpdatePrompts.messages(&prompt);
    let material = format!("{}\u{1e}{}", messages[0].content, messages[1].content);
    assert_eq!(
        sha256_hex(&material),
        "37ed428d38f514e06ae60f0300976e60f00b5f8a92173990c1c4061f46e3a4a3",
        "The source-update prompt policy changed. Review it and bump SOURCE_UPDATE_PROMPT."
    );
}

#[test]
fn resolving_the_same_response_for_the_same_operation_yields_identical_edits() {
    let changes = changes();
    let operation = OperationId::new();
    let first = resolve_model_response(operation, &response(&changes), &changes).unwrap();
    let second = resolve_model_response(operation, &response(&changes), &changes).unwrap();
    assert_eq!(first, second);
    assert_eq!(
        SourceUpdateEdit::id_for(operation, &first[0].change),
        first[0].id
    );
}
