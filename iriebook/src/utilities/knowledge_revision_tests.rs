use super::*;
use crate::utilities::translation_knowledge::{Guidance, KnowledgeStatus, Terminology};
use chrono::TimeZone;

fn at(second: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, second).unwrap()
}

fn entry(kind: KnowledgeKind, rationale: &str) -> KnowledgeEntry {
    KnowledgeEntry::new(kind, rationale, at(0)).unwrap()
}

fn file(entries: Vec<KnowledgeEntry>) -> KnowledgeFile {
    let mut file = KnowledgeFile::empty(EditionId::new());
    file.entries = entries;
    file.validate().unwrap();
    file
}

fn voice(text: &str, rationale: &str) -> KnowledgeEntry {
    entry(
        KnowledgeKind::AuthorialVoice(Guidance { text: text.into() }),
        rationale,
    )
}

fn term(source: &str, preferred: &str) -> KnowledgeKind {
    KnowledgeKind::Terminology(Terminology {
        source: source.into(),
        preferred: preferred.into(),
    })
}

fn origin(chapter: ChapterId, acceptance: Uuid) -> RevisionOrigin {
    RevisionOrigin {
        chapter,
        acceptance,
    }
}

fn change(action: KnowledgeChangeAction) -> KnowledgeChange {
    KnowledgeChange {
        id: KnowledgeChangeId::new(),
        action,
    }
}

#[test]
fn a_model_response_resolves_ids_and_rejects_unknown_targets() {
    let first = voice("Dry.", "reviewed");
    let baseline = file(vec![first.clone()]);
    let response = format!(
        r#"{{"changes":[{{"action":"revise","target":"{}","kind":{{"category":"authorial_voice","text":"Drier."}},"rationale":"The editor removed sentiment."}}]}}"#,
        first.id
    );
    let changes = resolve_changes(
        &baseline,
        &response,
        origin(ChapterId::new(), Uuid::new_v4()),
        at(1),
    )
    .unwrap();
    assert_eq!(changes.len(), 1);
    assert!(matches!(
        changes[0].action,
        KnowledgeChangeAction::Revise { .. }
    ));

    let bad = format!(
        r#"{{"changes":[{{"action":"remove","target":"{}","rationale":"Gone."}}]}}"#,
        KnowledgeId::new()
    );
    assert!(matches!(
        resolve_changes(
            &baseline,
            &bad,
            origin(ChapterId::new(), Uuid::new_v4()),
            at(1)
        ),
        Err(ChangeViolation::UnknownTarget { .. })
    ));
}

#[test]
fn overlapping_targets_and_duplicate_additions_are_refused() {
    let first = voice("Dry.", "reviewed");
    let baseline = file(vec![first.clone()]);
    let overlap = format!(
        r#"{{"changes":[
                {{"action":"revise","target":"{id}","kind":{{"category":"authorial_voice","text":"Drier."}},"rationale":"One."}},
                {{"action":"remove","target":"{id}","rationale":"Two."}}
            ]}}"#,
        id = first.id
    );
    assert!(matches!(
        resolve_changes(
            &baseline,
            &overlap,
            origin(ChapterId::new(), Uuid::new_v4()),
            at(1)
        ),
        Err(ChangeViolation::DuplicateTarget { .. })
    ));

    let duplicate = r#"{"changes":[
            {"action":"add","kind":{"category":"authorial_voice","text":"Dry."},"rationale":"Once."},
            {"action":"add","kind":{"category":"authorial_voice","text":"Dry."},"rationale":"Once."}
        ]}"#;
    assert!(matches!(
        resolve_changes(
            &baseline,
            duplicate,
            origin(ChapterId::new(), Uuid::new_v4()),
            at(1)
        ),
        Err(ChangeViolation::DuplicateAddition { .. })
    ));
}

#[test]
fn only_accepted_items_are_written_and_evidence_names_the_acceptance() {
    let keep = voice("Dry.", "reviewed");
    let remove = entry(term("hut", "colibă"), "reviewed");
    let baseline = file(vec![keep.clone(), remove.clone()]);
    let merge = change(KnowledgeChangeAction::Merge {
        keep: keep.id,
        remove: vec![remove.id],
        kind: KnowledgeKind::AuthorialVoice(Guidance {
            text: "Dry and unsentimental.".into(),
        }),
        rationale: "Fold the terminology into voice.".into(),
    });
    let addition = change(KnowledgeChangeAction::Add {
        kind: term("lantern", "felinar"),
        rationale: "The accepted wording uses it consistently.".into(),
    });
    let rejected = change(KnowledgeChangeAction::Remove {
        target: keep.id,
        rationale: "No.".into(),
    });
    let changes = vec![merge, addition, rejected];
    let accepted = vec![true, true, false];
    let chapter = ChapterId::new();
    let acceptance = Uuid::new_v4();
    let next = apply_changes(
        &baseline,
        &changes,
        &accepted,
        origin(chapter, acceptance),
        at(2),
    )
    .unwrap();
    assert_eq!(next.entries.len(), 2);
    let merged = next.entry(keep.id).unwrap();
    assert_eq!(
        merged.kind,
        KnowledgeKind::AuthorialVoice(Guidance {
            text: "Dry and unsentimental.".into()
        })
    );
    assert_eq!(merged.evidence.len(), 1);
    assert_eq!(
        merged.evidence[0],
        KnowledgeEvidence::Acceptance {
            chapter,
            acceptance
        }
    );
    assert!(next.entry(remove.id).is_none());
    assert!(next.active().any(|entry| {
        entry.kind
            == KnowledgeKind::Terminology(Terminology {
                source: "lantern".into(),
                preferred: "felinar".into(),
            })
    }));
}

#[test]
fn rejecting_every_item_returns_the_baseline_untouched() {
    let baseline = file(vec![voice("Dry.", "reviewed")]);
    let changes = vec![change(KnowledgeChangeAction::Remove {
        target: baseline.entries[0].id,
        rationale: "No.".into(),
    })];
    let next = apply_changes(
        &baseline,
        &changes,
        &[false],
        origin(ChapterId::new(), Uuid::new_v4()),
        at(2),
    )
    .unwrap();
    assert_eq!(next, baseline);
    assert_eq!(next.revision, baseline.revision);
}

#[test]
fn disabled_entries_remain_in_the_baseline_and_can_be_reviewed() {
    let mut disabled = voice("Dry.", "reviewed");
    disabled.status = KnowledgeStatus::Disabled;
    let baseline = file(vec![disabled.clone()]);
    let response = format!(
        r#"{{"changes":[{{"action":"remove","target":"{}","rationale":"Obsolete."}}]}}"#,
        disabled.id
    );
    let changes = resolve_changes(
        &baseline,
        &response,
        origin(ChapterId::new(), Uuid::new_v4()),
        at(1),
    )
    .unwrap();
    let next = apply_changes(
        &baseline,
        &changes,
        &[true],
        origin(ChapterId::new(), Uuid::new_v4()),
        at(2),
    )
    .unwrap();
    assert!(next.entries.is_empty());
}

#[test]
fn decisions_are_complete_and_identity_based() {
    let baseline = file(vec![voice("Dry.", "reviewed")]);
    let change = change(KnowledgeChangeAction::Add {
        kind: KnowledgeKind::WorldFact(Guidance {
            text: "The village is inland.".into(),
        }),
        rationale: "Repeated in accepted text.".into(),
    });
    let mut record = KnowledgeRevisionRecord::new(
        OperationId::new(),
        baseline.edition_id,
        ChapterId::new(),
        Uuid::new_v4(),
        KnowledgeRevisionBaseline {
            knowledge_revision: Some(baseline.revision),
            knowledge: Some(SnapshotId::for_text("knowledge")),
            instructions: None,
            source_manuscript: SnapshotId::for_text("source"),
            chapter_source: SnapshotId::for_text("chapter"),
            accepted: SnapshotId::for_text("accepted"),
            proposal: None,
            source_language: "ro".into(),
            target_language: "en".into(),
            review_language: "en".into(),
        },
        baseline,
        at(0),
    )
    .unwrap();
    record.propose(vec![change.clone()], at(1)).unwrap();
    assert!(record.decide(&[], at(2)).is_err());
    assert!(
        record
            .decide(
                &[KnowledgeDecision {
                    change: KnowledgeChangeId::new(),
                    accepted: true,
                }],
                at(2)
            )
            .is_err()
    );
    record
        .decide(
            &[KnowledgeDecision {
                change: change.id,
                accepted: false,
            }],
            at(2),
        )
        .unwrap();
    record.finish_no_change(at(3)).unwrap();
    assert_eq!(record.status, KnowledgeRevisionStatus::NoChange);
}

#[test]
fn an_empty_proposal_is_a_valid_no_change_review() {
    let baseline = file(vec![]);
    let mut record = KnowledgeRevisionRecord::new(
        OperationId::new(),
        baseline.edition_id,
        ChapterId::new(),
        Uuid::new_v4(),
        KnowledgeRevisionBaseline {
            knowledge_revision: None,
            knowledge: None,
            instructions: None,
            source_manuscript: SnapshotId::for_text("source"),
            chapter_source: SnapshotId::for_text("chapter"),
            accepted: SnapshotId::for_text("accepted"),
            proposal: None,
            source_language: "ro".into(),
            target_language: "en".into(),
            review_language: "en".into(),
        },
        baseline,
        at(0),
    )
    .unwrap();
    record.propose(Vec::new(), at(1)).unwrap();
    record.finish_no_change(at(2)).unwrap();
    assert!(record.finished());
    assert!(record.all_decided());
}

#[test]
fn the_baseline_names_every_changed_fact_itself() {
    let baseline = KnowledgeRevisionBaseline {
        knowledge_revision: Some(Uuid::new_v4()),
        knowledge: Some(SnapshotId::for_text("knowledge")),
        instructions: Some(SnapshotId::for_text("instructions")),
        source_manuscript: SnapshotId::for_text("source"),
        chapter_source: SnapshotId::for_text("chapter"),
        accepted: SnapshotId::for_text("accepted"),
        proposal: None,
        source_language: "ro".into(),
        target_language: "en".into(),
        review_language: "en".into(),
    };
    assert!(
        baseline
            .changed_against(
                Some(&SnapshotId::for_text("knowledge")),
                Some(&SnapshotId::for_text("instructions"))
            )
            .is_empty()
    );
    assert_eq!(
        baseline.changed_against(
            Some(&SnapshotId::for_text("other knowledge")),
            Some(&SnapshotId::for_text("instructions"))
        ),
        vec![ChangedKnowledgeBaseline::Knowledge]
    );
    assert_eq!(
        baseline.changed_against(
            Some(&SnapshotId::for_text("knowledge")),
            Some(&SnapshotId::for_text("other instructions"))
        ),
        vec![ChangedKnowledgeBaseline::Instructions]
    );
}

#[test]
fn reconciliation_conflict_is_derived_from_accepted_targets_only() {
    let target = voice("Dry.", "reviewed");
    let baseline = file(vec![target.clone()]);
    let change = change(KnowledgeChangeAction::Revise {
        target: target.id,
        kind: KnowledgeKind::AuthorialVoice(Guidance {
            text: "Drier.".into(),
        }),
        rationale: "The editor removed the warmth.".into(),
    });
    let mut record = KnowledgeRevisionRecord::new(
        OperationId::new(),
        baseline.edition_id,
        ChapterId::new(),
        Uuid::new_v4(),
        KnowledgeRevisionBaseline {
            knowledge_revision: Some(baseline.revision),
            knowledge: Some(SnapshotId::for_text("knowledge")),
            instructions: None,
            source_manuscript: SnapshotId::for_text("source"),
            chapter_source: SnapshotId::for_text("chapter"),
            accepted: SnapshotId::for_text("accepted"),
            proposal: None,
            source_language: "ro".into(),
            target_language: "en".into(),
            review_language: "en".into(),
        },
        baseline.clone(),
        at(0),
    )
    .unwrap();
    record.propose(vec![change.clone()], at(1)).unwrap();
    record
        .decide(
            &[KnowledgeDecision {
                change: change.id,
                accepted: true,
            }],
            at(2),
        )
        .unwrap();
    let mut current = baseline.clone();
    assert!(record.reconciliation_conflict(&current).is_none());
    current.entries[0].kind = KnowledgeKind::AuthorialVoice(Guidance {
        text: "Warm and lyrical.".into(),
    });
    let conflict = record.reconciliation_conflict(&current).unwrap();
    assert_eq!(conflict.change, change.id);
    assert_eq!(conflict.target, target.id);

    record
        .decide(
            &[KnowledgeDecision {
                change: change.id,
                accepted: false,
            }],
            at(3),
        )
        .unwrap();
    assert!(record.reconciliation_conflict(&current).is_none());
}
