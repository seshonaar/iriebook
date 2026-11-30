//! Knowledge revision: frozen baseline, reviewed proposal, duplicate-learning guard, atomic
//! approval, and reconciliation when knowledge or instructions moved.

use iriebook::{
    engines::translation::context_budget::ContextBudget,
    managers::{
        editorial_drafts::EditorialDraftManager,
        editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks,
        translation_guidance::TranslationGuidanceManager,
        translation_knowledge::TranslationKnowledgeManager,
        translation_knowledge_revision::{
            KnowledgeRevisionApproval, KnowledgeRevisionOutcome, KnowledgeRevisionPreview,
            KnowledgeRevisionRequest, TranslationKnowledgeRevisionManager,
        },
    },
    resource_access::{
        chapter_operations::OperationStore,
        editorial_store::EditorialStore,
        knowledge_revision_store::KnowledgeRevisionStore,
        translation_instructions::InstructionLevel,
        translation_knowledge::KnowledgeStore,
        translation_provider::{ProviderError, ProviderErrorKind},
        translation_store::TranslationStore,
    },
    utilities::{
        chapter_operations::{
            ModelProvenance, OperationId, OperationKind, OperationStatus, ReasoningEffort,
        },
        knowledge_revision::{
            KnowledgeDecision, KnowledgeRevisionRecord, KnowledgeRevisionStatus,
            PendingKnowledgeApplication, RevisionOrigin, apply_changes,
        },
        translation::EditionManifest,
        translation_chapters::ChapterId,
        translation_knowledge::{Guidance, KnowledgeFile, KnowledgeId, KnowledgeKind},
    },
};
use iriebook_test_support::ScriptedProvider;
use std::{fs, path::PathBuf, sync::Arc};
use tempfile::TempDir;
use uuid::Uuid;

const SOURCE: &str = "Prima propoziție stă pe masă.\n\nA doua propoziție arde lin.\n\nA treia propoziție se termină.\n";
const ACCEPTED: &str = "One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n";

fn empty_changes() -> String {
    r#"{"changes":[]}"#.into()
}

fn one_addition() -> String {
    r#"{"changes":[{"action":"add","kind":{"category":"authorial_voice","text":"Keep the narrator dry and unsentimental."},"rationale":"The accepted text removes the lyrical flourish."}]}"#.into()
}

fn two_additions() -> String {
    r#"{"changes":[
        {"action":"add","kind":{"category":"authorial_voice","text":"Keep the narrator dry."},"rationale":"The accepted text is unsentimental."},
        {"action":"add","kind":{"category":"world_fact","text":"The village is inland."},"rationale":"The accepted text keeps the setting."}
    ]}"#.into()
}

fn revision_of(target: KnowledgeId) -> String {
    format!(
        r#"{{"changes":[{{"action":"revise","target":"{target}","kind":{{"category":"authorial_voice","text":"Drier still."}},"rationale":"The editor removed the remaining warmth."}}]}}"#
    )
}

struct Fixture {
    _root: TempDir,
    source: PathBuf,
    edition: PathBuf,
    editorial: Arc<EditorialManager>,
    locks: Arc<ChapterGenerationLocks>,
    chapter: ChapterId,
    acceptance: Uuid,
}

impl Fixture {
    fn new(translation: &str) -> Self {
        Self::with_source(SOURCE, translation)
    }

    fn with_source(source: &str, translation: &str) -> Self {
        let root = TempDir::new().unwrap();
        let source_file = root.path().join("source.md");
        fs::write(&source_file, source).unwrap();
        let project = TranslationStore::initialize_source(&source_file).unwrap();
        let edition = root.path().join("english");
        fs::create_dir(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        let editorial = Arc::new(EditorialManager::default());
        editorial.initialize(&source_file, &edition).unwrap();
        let chapter = editorial.open(&edition).unwrap().state.chapters[0].id;
        let drafts = EditorialDraftManager::new(editorial.clone());
        let checkpoint = drafts.start(&edition).unwrap();
        let checkpoint = drafts
            .edit(&edition, &checkpoint, chapter, translation)
            .unwrap();
        drafts.flush(&edition, &checkpoint).unwrap();
        let state = editorial.open(&edition).unwrap().state;
        let state = editorial.accept_chapter(&edition, &state, chapter).unwrap();
        let acceptance = state.state.chapters[0]
            .acceptances
            .last()
            .unwrap()
            .acceptance_id;
        Self {
            _root: root,
            source: source_file.parent().unwrap().to_path_buf(),
            edition,
            editorial,
            locks: Arc::new(ChapterGenerationLocks::new()),
            chapter,
            acceptance,
        }
    }

    fn manager(&self) -> TranslationKnowledgeRevisionManager {
        TranslationKnowledgeRevisionManager::new(
            self.editorial.clone(),
            Arc::new(iriebook::engines::translation::context_budget::ContextBudgetEngine),
            self.locks.clone(),
        )
    }

    fn request(&self) -> KnowledgeRevisionRequest {
        self.request_with(ContextBudget {
            context_window: 8192,
            reserved_output: 400,
            safety_headroom: 200,
            protocol_overhead: 50,
        })
    }

    fn request_with(&self, budget: ContextBudget) -> KnowledgeRevisionRequest {
        KnowledgeRevisionRequest {
            chapter: self.chapter,
            acceptance: self.acceptance,
            model: ModelProvenance::new("fake", "deterministic/echo").unwrap(),
            budget,
            effort: ReasoningEffort::None,
            review_language: "en".into(),
            source: self.source.clone(),
            proposal: Some("The lantern flared like a lamp.".into()),
        }
    }

    fn preview(&self) -> iriebook::utilities::chapter_operations::ChapterOperation {
        match self
            .manager()
            .preview(&self.edition, self.request())
            .unwrap()
        {
            KnowledgeRevisionPreview::Planned { operation, .. } => operation,
            other => panic!("unexpected preview: {other:?}"),
        }
    }

    fn preview_with(&self, budget: ContextBudget) -> KnowledgeRevisionPreview {
        self.manager()
            .preview(&self.edition, self.request_with(budget))
            .unwrap()
    }

    fn add_knowledge(&self, kind: KnowledgeKind, rationale: &str) -> KnowledgeFile {
        let before = TranslationKnowledgeManager.read(&self.edition).unwrap();
        TranslationKnowledgeManager
            .add(
                &self.edition,
                before.as_ref().map(|file| file.revision),
                kind,
                rationale,
            )
            .unwrap()
    }

    fn current_knowledge(&self) -> Option<KnowledgeFile> {
        TranslationKnowledgeManager.read(&self.edition).unwrap()
    }

    fn decide(&self, id: iriebook::utilities::chapter_operations::OperationId, accepted: bool) {
        let record = self.manager().record(&self.edition, id).unwrap();
        let decisions: Vec<KnowledgeDecision> = record
            .changes
            .iter()
            .map(|change| KnowledgeDecision {
                change: change.id,
                accepted,
            })
            .collect();
        self.manager()
            .decide(&self.edition, id, &decisions)
            .unwrap();
    }
}

#[test]
fn knowledge_review_freezes_the_explicit_before_version_for_the_accepted_source() {
    let f = Fixture::new(ACCEPTED);
    let state = EditorialStore::read_state(&f.edition).unwrap();
    let source = state.chapters[0].source.clone();
    let before = "The lantern flared like a lamp.";
    EditorialStore::lease(&f.edition)
        .unwrap()
        .set_knowledge_before(f.chapter, source.clone(), before.into())
        .unwrap();
    let mut request = f.request();
    request.proposal = None;
    let KnowledgeRevisionPreview::Planned { operation, .. } =
        f.manager().preview(&f.edition, request).unwrap()
    else {
        panic!("expected a review plan");
    };
    let proposal = operation
        .knowledge_revision()
        .unwrap()
        .inputs
        .proposal
        .as_ref()
        .unwrap();
    EditorialStore::lease(&f.edition)
        .unwrap()
        .set_knowledge_before(f.chapter, source, "A different draft.".into())
        .unwrap();
    assert_eq!(
        EditorialStore::read_snapshot(&f.edition, proposal).unwrap(),
        before
    );
}

#[test]
fn a_full_chapter_review_fits_the_review_budget_not_the_translation_one() {
    let paragraph = "A sentence long enough to weigh on the review budget. ".repeat(400);
    let source = format!("{paragraph}\n\n{paragraph}\n\n{paragraph}\n");
    let accepted = source.clone();
    let f = Fixture::with_source(&source, &accepted);
    let effort = ReasoningEffort::Medium;
    let translation = ContextBudget::for_window(Some(1_000_000), effort);
    let review = ContextBudget::for_knowledge_review_window(Some(1_000_000), effort);
    assert!(translation.available_input() < review.available_input());

    // Assessment packs paired passages and may deliberately keep batches small; that shape
    // still refuses a whole chapter under a medium-effort reserve. Knowledge review reads the
    // chapter once and must not inherit that proportional ceiling.
    let assessment = ContextBudget::for_assessment_window(Some(1_000_000), effort);
    assert!(matches!(
        f.preview_with(assessment),
        KnowledgeRevisionPreview::Refused(_)
    ));

    let mut request = f.request_with(review);
    request.proposal = None;
    request.effort = effort;
    let preview = f.manager().preview(&f.edition, request).unwrap();
    assert!(
        matches!(preview, KnowledgeRevisionPreview::Planned { .. }),
        "a full chapter must fit the shape a review actually answers: {preview:?}"
    );
}

#[tokio::test]
async fn preview_freezes_the_acceptance_baseline_and_refuses_a_second_proposal() {
    let f = Fixture::new(ACCEPTED);
    TranslationGuidanceManager
        .save(
            &f.source,
            &f.edition,
            InstructionLevel::Edition,
            None,
            "Keep the narrator dry.",
        )
        .unwrap();
    f.add_knowledge(
        KnowledgeKind::AuthorialVoice(Guidance {
            text: "Do not sentimentalize.".into(),
        }),
        "reviewed",
    );
    let baseline = f.current_knowledge().unwrap();
    let operation = f.preview();
    assert_eq!(operation.kind(), OperationKind::ReviseKnowledge);
    assert_eq!(operation.status, OperationStatus::Planned);
    let work = operation.knowledge_revision().unwrap();
    assert_eq!(work.inputs.acceptance, f.acceptance);
    assert_eq!(
        work.inputs.accepted,
        iriebook::utilities::editorial::SnapshotId::for_text(ACCEPTED)
    );
    assert!(work.inputs.proposal.is_some());
    assert_eq!(work.inputs.knowledge_revision, Some(baseline.revision));
    let record = f.manager().record(&f.edition, operation.id).unwrap();
    assert_eq!(record.status, KnowledgeRevisionStatus::Draft);
    assert_eq!(record.baseline_knowledge, baseline);
    assert_eq!(
        EditorialStore::read_snapshot(&f.edition, work.inputs.instructions.as_ref().unwrap())
            .unwrap(),
        "Edition guidance (specialises the book guidance):\nKeep the narrator dry.\n"
    );

    let second = f.manager().preview(&f.edition, f.request()).unwrap();
    let KnowledgeRevisionPreview::Existing {
        operation: existing,
        record: Some(existing_record),
    } = second
    else {
        panic!("expected the first attempt to block a duplicate");
    };
    assert_eq!(existing.id, operation.id);
    assert_eq!(existing_record, record);
    assert!(OperationStore::new(&f.edition).list().unwrap().len() == 1);
}

#[tokio::test]
async fn accepting_one_change_publishes_one_knowledge_revision_with_evidence() {
    let f = Fixture::new(ACCEPTED);
    let operation = f.preview();
    let outcome = f
        .manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(one_addition()),
        )
        .await
        .unwrap();
    let KnowledgeRevisionOutcome::Completed { record, .. } = outcome else {
        panic!("expected a completed proposal");
    };
    assert_eq!(record.status, KnowledgeRevisionStatus::Proposed);
    assert_eq!(record.changes.len(), 1);
    f.decide(operation.id, true);
    let approval = f
        .manager()
        .approve(&f.edition, &f.source, operation.id)
        .unwrap();
    let KnowledgeRevisionApproval::Applied { record, knowledge } = approval else {
        panic!("expected the proposal to apply");
    };
    assert_eq!(record.status, KnowledgeRevisionStatus::Applied);
    assert_eq!(
        record.applied.as_ref().unwrap().knowledge_revision,
        knowledge.revision
    );
    assert_eq!(knowledge.entries.len(), 1);
    assert_eq!(
        knowledge.entries[0].evidence,
        vec![
            iriebook::utilities::translation_knowledge::KnowledgeEvidence::Acceptance {
                chapter: f.chapter,
                acceptance: f.acceptance,
            }
        ]
    );
    assert_eq!(f.current_knowledge().unwrap(), knowledge);

    let duplicate = f.manager().preview(&f.edition, f.request()).unwrap();
    assert!(matches!(duplicate, KnowledgeRevisionPreview::Finished(_)));
}

#[tokio::test]
async fn rejecting_every_item_records_no_change_without_writing_knowledge() {
    let f = Fixture::new(ACCEPTED);
    let operation = f.preview();
    f.manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(one_addition()),
        )
        .await
        .unwrap();
    f.decide(operation.id, false);
    let approval = f
        .manager()
        .approve(&f.edition, &f.source, operation.id)
        .unwrap();
    let KnowledgeRevisionApproval::NoChange { record } = approval else {
        panic!("expected a no-change review");
    };
    assert_eq!(record.status, KnowledgeRevisionStatus::NoChange);
    assert!(f.current_knowledge().is_none());
    assert!(matches!(
        f.manager().preview(&f.edition, f.request()).unwrap(),
        KnowledgeRevisionPreview::Finished(_)
    ));
}

#[tokio::test]
async fn an_empty_proposal_is_a_valid_completed_no_change_outcome() {
    let f = Fixture::new(ACCEPTED);
    let operation = f.preview();
    let outcome = f
        .manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(empty_changes()),
        )
        .await
        .unwrap();
    let KnowledgeRevisionOutcome::Completed { record, .. } = outcome else {
        panic!("expected completion");
    };
    assert!(record.changes.is_empty());
    let approval = f
        .manager()
        .approve(&f.edition, &f.source, operation.id)
        .unwrap();
    assert!(matches!(
        approval,
        KnowledgeRevisionApproval::NoChange { .. }
    ));
    assert!(f.current_knowledge().is_none());
}

#[tokio::test]
async fn all_accepted_items_are_published_as_one_revision() {
    let f = Fixture::new(ACCEPTED);
    let operation = f.preview();
    f.manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(two_additions()),
        )
        .await
        .unwrap();
    f.decide(operation.id, true);
    let approval = f
        .manager()
        .approve(&f.edition, &f.source, operation.id)
        .unwrap();
    let KnowledgeRevisionApproval::Applied { knowledge, .. } = approval else {
        panic!("expected both additions to apply");
    };
    assert_eq!(knowledge.entries.len(), 2);
    assert!(
        knowledge
            .entries
            .iter()
            .all(|entry| entry.evidence.len() == 1)
    );
}

#[tokio::test]
async fn knowledge_moved_after_the_proposal_requires_reconciliation_and_rebases() {
    let f = Fixture::new(ACCEPTED);
    let operation = f.preview();
    f.manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(one_addition()),
        )
        .await
        .unwrap();
    f.decide(operation.id, true);
    f.add_knowledge(
        KnowledgeKind::WorldFact(Guidance {
            text: "The story happens inland.".into(),
        }),
        "unrelated edit",
    );

    let approval = f
        .manager()
        .approve(&f.edition, &f.source, operation.id)
        .unwrap();
    let KnowledgeRevisionApproval::NeedsReconciliation { changed, .. } = approval else {
        panic!("expected reconciliation to be required");
    };
    assert_eq!(
        changed,
        vec![
            iriebook::managers::translation_knowledge_revision::ChangedKnowledgeBaseline::Knowledge
        ]
    );
    assert_eq!(f.current_knowledge().unwrap().entries.len(), 1);

    let approval = f
        .manager()
        .reconcile(&f.edition, &f.source, operation.id)
        .unwrap();
    let KnowledgeRevisionApproval::Applied { record, knowledge } = approval else {
        panic!("expected reconciliation to apply");
    };
    assert_eq!(knowledge.entries.len(), 2);
    assert!(record.reconciled.is_some());
    assert_eq!(record.status, KnowledgeRevisionStatus::Applied);
}

#[tokio::test]
async fn a_second_proposal_for_the_same_acceptance_cannot_apply_again() {
    let f = Fixture::new(ACCEPTED);
    let operation = f.preview();
    f.manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(one_addition()),
        )
        .await
        .unwrap();
    f.decide(operation.id, true);
    let first = f.manager().record(&f.edition, operation.id).unwrap();
    let mut other = KnowledgeRevisionRecord::new(
        OperationId::new(),
        first.edition_id,
        first.chapter,
        first.acceptance,
        first.baseline.clone(),
        first.baseline_knowledge.clone(),
        chrono::Utc::now(),
    )
    .unwrap();
    other.propose(Vec::new(), chrono::Utc::now()).unwrap();
    other.finish_no_change(chrono::Utc::now()).unwrap();
    KnowledgeRevisionStore::new(&f.edition)
        .publish(&other)
        .unwrap();

    let approval = f
        .manager()
        .approve(&f.edition, &f.source, operation.id)
        .unwrap();
    let KnowledgeRevisionApproval::AlreadyLearned { record } = approval else {
        panic!("expected the finished sibling to block a second lesson");
    };
    assert_eq!(record.operation, other.operation);
    assert!(f.current_knowledge().is_none());
}

#[tokio::test]
async fn a_crash_after_the_knowledge_write_is_finished_by_the_intent() {
    let f = Fixture::new(ACCEPTED);
    let operation = f.preview();
    f.manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(one_addition()),
        )
        .await
        .unwrap();
    f.decide(operation.id, true);
    let record = f.manager().record(&f.edition, operation.id).unwrap();
    let next = apply_changes(
        &KnowledgeFile::empty(record.edition_id),
        &record.changes,
        &[true],
        RevisionOrigin {
            chapter: record.chapter,
            acceptance: record.acceptance,
        },
        chrono::Utc::now(),
    )
    .unwrap();
    let mut applying = record.clone();
    applying
        .begin_apply(
            PendingKnowledgeApplication {
                expected_knowledge_revision: None,
                next: next.clone(),
            },
            chrono::Utc::now(),
        )
        .unwrap();
    KnowledgeRevisionStore::new(&f.edition)
        .save(&record, &applying)
        .unwrap();
    KnowledgeStore::new(&f.edition).write(None, &next).unwrap();

    let approval = f
        .manager()
        .approve(&f.edition, &f.source, operation.id)
        .unwrap();
    let KnowledgeRevisionApproval::AlreadyFinished { record } = approval else {
        panic!("expected the intent to finish the publication");
    };
    assert_eq!(record.status, KnowledgeRevisionStatus::Applied);
    assert_eq!(f.current_knowledge().unwrap().revision, next.revision);
}

#[tokio::test]
async fn knowledge_changed_while_planned_does_not_change_the_frozen_baseline() {
    let f = Fixture::new(ACCEPTED);
    let baseline = f.add_knowledge(
        KnowledgeKind::AuthorialVoice(Guidance {
            text: "Dry.".into(),
        }),
        "reviewed",
    );
    let operation = f.preview();
    f.add_knowledge(
        KnowledgeKind::WorldFact(Guidance {
            text: "The story happens inland.".into(),
        }),
        "after planning",
    );
    let outcome = f
        .manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(empty_changes()),
        )
        .await
        .unwrap();
    let KnowledgeRevisionOutcome::Completed { record, .. } = outcome else {
        panic!("expected completion");
    };
    assert_eq!(record.baseline_knowledge, baseline);
    let approval = f
        .manager()
        .approve(&f.edition, &f.source, operation.id)
        .unwrap();
    assert!(matches!(
        approval,
        KnowledgeRevisionApproval::NeedsReconciliation { .. }
    ));
    let approval = f
        .manager()
        .reconcile(&f.edition, &f.source, operation.id)
        .unwrap();
    assert!(matches!(
        approval,
        KnowledgeRevisionApproval::NoChange { .. }
    ));
}

#[tokio::test]
async fn a_changed_target_refuses_reconciliation_without_writing() {
    let f = Fixture::new(ACCEPTED);
    let baseline = f.add_knowledge(
        KnowledgeKind::AuthorialVoice(Guidance {
            text: "Dry.".into(),
        }),
        "reviewed",
    );
    let target = baseline.entries[0].id;
    let operation = f.preview();
    f.manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(revision_of(target)),
        )
        .await
        .unwrap();
    f.decide(operation.id, true);
    TranslationKnowledgeManager
        .replace(
            &f.edition,
            baseline.revision,
            target,
            KnowledgeKind::AuthorialVoice(Guidance {
                text: "Warm and lyrical.".into(),
            }),
            "someone changed the target",
        )
        .unwrap();
    let before = f.current_knowledge().unwrap();
    let approval = f
        .manager()
        .reconcile(&f.edition, &f.source, operation.id)
        .unwrap();
    let KnowledgeRevisionApproval::Conflict {
        target: conflict, ..
    } = approval
    else {
        panic!("expected a target conflict");
    };
    assert_eq!(conflict, target);
    assert_eq!(f.current_knowledge().unwrap(), before);
}

#[tokio::test]
async fn instructions_moved_after_the_proposal_require_reconciliation() {
    let f = Fixture::new(ACCEPTED);
    let operation = f.preview();
    f.manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(one_addition()),
        )
        .await
        .unwrap();
    f.decide(operation.id, true);
    TranslationGuidanceManager
        .save(
            &f.source,
            &f.edition,
            InstructionLevel::Edition,
            None,
            "Use British spelling.",
        )
        .unwrap();
    let approval = f
        .manager()
        .approve(&f.edition, &f.source, operation.id)
        .unwrap();
    let KnowledgeRevisionApproval::NeedsReconciliation { changed, .. } = approval else {
        panic!("expected instruction reconciliation");
    };
    assert_eq!(
        changed,
        vec![
            iriebook::managers::translation_knowledge_revision::ChangedKnowledgeBaseline::Instructions
        ]
    );
    let approval = f
        .manager()
        .reconcile(&f.edition, &f.source, operation.id)
        .unwrap();
    assert!(matches!(
        approval,
        KnowledgeRevisionApproval::Applied { .. }
    ));
}

#[tokio::test]
async fn a_malformed_response_is_retained_and_an_explicit_resume_completes() {
    let f = Fixture::new(ACCEPTED);
    let operation = f.preview();
    let first = ScriptedProvider::new().succeed("not json");
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &first)
        .await
        .unwrap();
    let KnowledgeRevisionOutcome::Incomplete(partial) = outcome else {
        panic!("expected an incomplete run");
    };
    assert_eq!(first.calls().len(), 1);
    assert!(matches!(
        partial.batches[0].outcome,
        iriebook::utilities::chapter_operations::BatchOutcome::Failed {
            output: Some(_),
            ..
        }
    ));
    let draft = f.manager().record(&f.edition, operation.id).unwrap();
    assert_eq!(draft.status, KnowledgeRevisionStatus::Draft);
    assert!(
        draft.changes.is_empty(),
        "a rejected response is not a proposal"
    );

    let second = ScriptedProvider::new().succeed(one_addition());
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &second)
        .await
        .unwrap();
    let KnowledgeRevisionOutcome::Completed { record, .. } = outcome else {
        panic!("expected completion after retry");
    };
    assert_eq!(second.calls().len(), 1);
    assert_eq!(record.changes.len(), 1);
}

#[tokio::test]
async fn a_failed_transport_leaves_the_operation_resumable() {
    let f = Fixture::new(ACCEPTED);
    let operation = f.preview();
    let first = ScriptedProvider::new().then(Err(ProviderError::new(
        ProviderErrorKind::Transport,
        "connection lost",
    )));
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &first)
        .await
        .unwrap();
    assert!(matches!(outcome, KnowledgeRevisionOutcome::Incomplete(_)));
    let second = ScriptedProvider::new().succeed(empty_changes());
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &second)
        .await
        .unwrap();
    assert!(matches!(
        outcome,
        KnowledgeRevisionOutcome::Completed { .. }
    ));
    assert_eq!(second.calls().len(), 1);
}

#[tokio::test]
async fn a_completed_revision_does_not_call_the_model_again() {
    let f = Fixture::new(ACCEPTED);
    let operation = f.preview();
    f.manager()
        .run(
            &f.edition,
            operation.id,
            &ScriptedProvider::new().succeed(empty_changes()),
        )
        .await
        .unwrap();
    let second = ScriptedProvider::new();
    let outcome = f
        .manager()
        .run(&f.edition, operation.id, &second)
        .await
        .unwrap();
    assert!(matches!(
        outcome,
        KnowledgeRevisionOutcome::AlreadyFinished { .. }
    ));
    assert!(second.calls().is_empty());
}

#[test]
fn an_oversized_prompt_refuses_without_persisting() {
    let f = Fixture::new(&format!(
        "{}\n\n{}\n\n{}\n",
        "A very long accepted sentence. ".repeat(100),
        "Another very long accepted sentence. ".repeat(100),
        "A third very long accepted sentence. ".repeat(100),
    ));
    let preview = f.preview_with(ContextBudget {
        context_window: 400,
        reserved_output: 200,
        safety_headroom: 50,
        protocol_overhead: 20,
    });
    let KnowledgeRevisionPreview::Refused(refusal) = preview else {
        panic!("expected an essential-context refusal");
    };
    assert!(refusal.required_input > refusal.available_input);
    assert!(OperationStore::new(&f.edition).list().unwrap().is_empty());
    assert!(f.manager().operations(&f.edition).unwrap().is_empty());
}
