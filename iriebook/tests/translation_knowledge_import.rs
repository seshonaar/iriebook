//! Donor import: same-source review, per-entry adoption, provenance and separate guidance copy.

use iriebook::{
    managers::{
        translation_guidance::TranslationGuidanceManager,
        translation_knowledge::TranslationKnowledgeManager,
        translation_knowledge_import::{
            KnowledgeImportOutcome, ManualInstructionCopy, TranslationKnowledgeImportManager,
        },
    },
    resource_access::{
        translation_instructions::{InstructionLevel, InstructionStore},
        translation_store::TranslationStore,
    },
    utilities::{
        knowledge_import::KnowledgeImportDecision,
        translation::EditionManifest,
        translation_knowledge::{
            Guidance, KnowledgeEvidence, KnowledgeId, KnowledgeKind, KnowledgeStatus, Terminology,
        },
    },
};
use std::{fs, path::PathBuf};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    source: PathBuf,
    receiver: PathBuf,
    donor: PathBuf,
    donor_id: iriebook::utilities::translation::EditionId,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let source_file = root.path().join("source.md");
        fs::write(&source_file, "Sursă.\n").unwrap();
        let project = TranslationStore::initialize_source(&source_file).unwrap();
        let source = source_file.parent().unwrap().to_path_buf();
        let receiver = root.path().join("english");
        let donor = root.path().join("french");
        for (path, name, language) in [(&receiver, "English", "en"), (&donor, "French", "fr")] {
            fs::create_dir(path).unwrap();
            fs::write(path.join("manuscript.md"), "").unwrap();
            TranslationStore::create_edition(
                path,
                &EditionManifest::new(project.source_id, name, "ro", language).unwrap(),
            )
            .unwrap();
        }
        let donor_id = TranslationStore::load_edition(&donor)
            .unwrap()
            .unwrap()
            .edition_id;
        Self {
            _root: root,
            source,
            receiver,
            donor,
            donor_id,
        }
    }

    fn add_donor(&self, kind: KnowledgeKind, rationale: &str) -> KnowledgeId {
        let before = TranslationKnowledgeManager.read(&self.donor).unwrap();
        TranslationKnowledgeManager
            .add(
                &self.donor,
                before.as_ref().map(|file| file.revision),
                kind,
                rationale,
            )
            .unwrap()
            .entries
            .last()
            .unwrap()
            .id
    }

    fn receiver_revision(&self) -> Option<uuid::Uuid> {
        TranslationKnowledgeManager
            .read(&self.receiver)
            .unwrap()
            .map(|file| file.revision)
    }
}

fn manager() -> TranslationKnowledgeImportManager {
    TranslationKnowledgeImportManager
}

#[test]
fn preview_flags_language_specific_entries_and_writes_nothing() {
    let f = Fixture::new();
    f.add_donor(
        KnowledgeKind::AuthorialVoice(Guidance {
            text: "Dry.".into(),
        }),
        "reviewed",
    );
    f.add_donor(
        KnowledgeKind::Terminology(Terminology {
            source: "village".into(),
            preferred: "village".into(),
        }),
        "recurring term",
    );
    let preview = manager().preview(&f.receiver, &f.donor).unwrap();
    assert_eq!(preview.donor_edition, f.donor_id);
    assert_eq!(preview.donor_target_language, "fr");
    assert_eq!(preview.receiving_target_language, "en");
    assert_eq!(preview.entries.len(), 2);
    assert!(
        preview
            .entries
            .iter()
            .all(|candidate| candidate.language_specific)
    );
    assert!(
        TranslationKnowledgeManager
            .read(&f.receiver)
            .unwrap()
            .is_none()
    );
}

#[test]
fn adoption_writes_one_revision_with_import_provenance() {
    let f = Fixture::new();
    let first = f.add_donor(
        KnowledgeKind::AuthorialVoice(Guidance {
            text: "Dry.".into(),
        }),
        "reviewed",
    );
    let second = f.add_donor(
        KnowledgeKind::WorldFact(Guidance {
            text: "Inland.".into(),
        }),
        "reviewed",
    );
    let preview = manager().preview(&f.receiver, &f.donor).unwrap();
    let decisions = vec![
        KnowledgeImportDecision {
            entry: first,
            accepted: true,
        },
        KnowledgeImportDecision {
            entry: second,
            accepted: false,
        },
    ];
    let outcome = manager()
        .adopt(
            &f.receiver,
            &f.donor,
            preview.donor_revision,
            f.receiver_revision(),
            &decisions,
        )
        .unwrap();
    let KnowledgeImportOutcome::Imported {
        knowledge,
        imported,
    } = outcome
    else {
        panic!("expected adoption");
    };
    assert_eq!(imported, vec![first]);
    assert_eq!(knowledge.entries.len(), 1);
    assert_eq!(
        knowledge.entries[0].evidence,
        vec![KnowledgeEvidence::Import {
            donor_edition: f.donor_id,
            donor_entry: first,
            donor_revision: preview.donor_revision.unwrap(),
            donor_target_language: Some("fr".into()),
        }]
    );
    assert_eq!(
        TranslationKnowledgeManager
            .read(&f.receiver)
            .unwrap()
            .unwrap(),
        knowledge
    );
}

#[test]
fn donor_changed_after_preview_refuses_without_writing() {
    let f = Fixture::new();
    f.add_donor(
        KnowledgeKind::AuthorialVoice(Guidance {
            text: "Dry.".into(),
        }),
        "reviewed",
    );
    let preview = manager().preview(&f.receiver, &f.donor).unwrap();
    f.add_donor(
        KnowledgeKind::WorldFact(Guidance {
            text: "Inland.".into(),
        }),
        "later",
    );
    let decisions: Vec<KnowledgeImportDecision> = preview
        .entries
        .iter()
        .map(|candidate| KnowledgeImportDecision {
            entry: candidate.entry.id,
            accepted: true,
        })
        .collect();
    let outcome = manager()
        .adopt(
            &f.receiver,
            &f.donor,
            preview.donor_revision,
            f.receiver_revision(),
            &decisions,
        )
        .unwrap();
    assert!(matches!(outcome, KnowledgeImportOutcome::DonorChanged));
    assert!(
        TranslationKnowledgeManager
            .read(&f.receiver)
            .unwrap()
            .is_none()
    );
}

#[test]
fn receiver_changed_after_preview_refuses_without_overwriting() {
    let f = Fixture::new();
    f.add_donor(
        KnowledgeKind::AuthorialVoice(Guidance {
            text: "Dry.".into(),
        }),
        "reviewed",
    );
    let preview = manager().preview(&f.receiver, &f.donor).unwrap();
    let expected = f.receiver_revision();
    let before = TranslationKnowledgeManager
        .add(
            &f.receiver,
            expected,
            KnowledgeKind::EditionGuidance(Guidance {
                text: "British spelling.".into(),
            }),
            "existing",
        )
        .unwrap();
    let decisions: Vec<KnowledgeImportDecision> = preview
        .entries
        .iter()
        .map(|candidate| KnowledgeImportDecision {
            entry: candidate.entry.id,
            accepted: true,
        })
        .collect();
    let outcome = manager()
        .adopt(
            &f.receiver,
            &f.donor,
            preview.donor_revision,
            expected,
            &decisions,
        )
        .unwrap();
    assert!(matches!(outcome, KnowledgeImportOutcome::ReceiverChanged));
    assert_eq!(
        TranslationKnowledgeManager
            .read(&f.receiver)
            .unwrap()
            .unwrap(),
        before
    );
}

#[test]
fn rejecting_every_entry_is_a_no_change_without_knowledge_creation() {
    let f = Fixture::new();
    f.add_donor(
        KnowledgeKind::AuthorialVoice(Guidance {
            text: "Dry.".into(),
        }),
        "reviewed",
    );
    let preview = manager().preview(&f.receiver, &f.donor).unwrap();
    let decisions = vec![KnowledgeImportDecision {
        entry: preview.entries[0].entry.id,
        accepted: false,
    }];
    let outcome = manager()
        .adopt(
            &f.receiver,
            &f.donor,
            preview.donor_revision,
            f.receiver_revision(),
            &decisions,
        )
        .unwrap();
    assert!(matches!(
        outcome,
        KnowledgeImportOutcome::NoChange { knowledge: None }
    ));
    assert!(
        TranslationKnowledgeManager
            .read(&f.receiver)
            .unwrap()
            .is_none()
    );
}

#[test]
fn an_unknown_decision_is_a_value_and_writes_nothing() {
    let f = Fixture::new();
    f.add_donor(
        KnowledgeKind::AuthorialVoice(Guidance {
            text: "Dry.".into(),
        }),
        "reviewed",
    );
    let preview = manager().preview(&f.receiver, &f.donor).unwrap();
    let outcome = manager()
        .adopt(
            &f.receiver,
            &f.donor,
            preview.donor_revision,
            f.receiver_revision(),
            &[KnowledgeImportDecision {
                entry: KnowledgeId::new(),
                accepted: true,
            }],
        )
        .unwrap();
    assert!(matches!(
        outcome,
        KnowledgeImportOutcome::UnknownEntry { .. }
    ));
    assert!(
        TranslationKnowledgeManager
            .read(&f.receiver)
            .unwrap()
            .is_none()
    );
}

#[test]
fn manual_instruction_copy_is_separate_from_knowledge_adoption() {
    let f = Fixture::new();
    f.add_donor(
        KnowledgeKind::AuthorialVoice(Guidance {
            text: "Dry.".into(),
        }),
        "reviewed",
    );
    TranslationGuidanceManager
        .save(
            &f.source,
            &f.donor,
            InstructionLevel::Edition,
            None,
            "Use the formal address.",
        )
        .unwrap();
    assert!(
        InstructionStore::read(InstructionLevel::Edition, &f.source, &f.receiver)
            .unwrap()
            .is_none()
    );
    let preview = manager().preview(&f.receiver, &f.donor).unwrap();
    manager()
        .adopt(
            &f.receiver,
            &f.donor,
            preview.donor_revision,
            f.receiver_revision(),
            &[KnowledgeImportDecision {
                entry: preview.entries[0].entry.id,
                accepted: true,
            }],
        )
        .unwrap();
    assert!(
        InstructionStore::read(InstructionLevel::Edition, &f.source, &f.receiver)
            .unwrap()
            .is_none(),
        "knowledge adoption must not copy manual instructions"
    );

    let copied = manager()
        .copy_manual_instructions(&f.receiver, &f.donor, &f.source, None)
        .unwrap();
    let ManualInstructionCopy::Copied(copied) = copied else {
        panic!("expected a manual copy");
    };
    assert_eq!(copied.text, "Use the formal address.");
    let current = InstructionStore::read(InstructionLevel::Edition, &f.source, &f.receiver)
        .unwrap()
        .unwrap();
    assert_eq!(current, copied);
    assert!(matches!(
        manager()
            .copy_manual_instructions(&f.receiver, &f.donor, &f.source, Some(&current.hash))
            .unwrap(),
        ManualInstructionCopy::NoChange
    ));
}

#[test]
fn a_donor_without_edition_instructions_does_not_erase_receiver_text() {
    let f = Fixture::new();
    TranslationGuidanceManager
        .save(
            &f.source,
            &f.receiver,
            InstructionLevel::Edition,
            None,
            "Keep the receiver's own rule.",
        )
        .unwrap();
    assert!(matches!(
        manager()
            .copy_manual_instructions(&f.receiver, &f.donor, &f.source, None)
            .unwrap(),
        ManualInstructionCopy::NoDonorInstructions
    ));
    let receiver = InstructionStore::read(InstructionLevel::Edition, &f.source, &f.receiver)
        .unwrap()
        .unwrap();
    assert_eq!(receiver.text, "Keep the receiver's own rule.");
}

#[test]
fn a_donor_without_knowledge_is_an_empty_no_change_review() {
    let f = Fixture::new();
    let preview = manager().preview(&f.receiver, &f.donor).unwrap();
    assert!(preview.entries.is_empty());
    assert!(preview.donor_revision.is_none());
    let outcome = manager()
        .adopt(&f.receiver, &f.donor, None, f.receiver_revision(), &[])
        .unwrap();
    assert!(matches!(
        outcome,
        KnowledgeImportOutcome::NoChange { knowledge: None }
    ));
}

#[test]
fn a_different_source_cannot_be_a_donor() {
    let f = Fixture::new();
    let other_root = TempDir::new().unwrap();
    let other_source_file = other_root.path().join("other.md");
    fs::write(&other_source_file, "Altă sursă.\n").unwrap();
    let other_project = TranslationStore::initialize_source(&other_source_file).unwrap();
    let other = other_root.path().join("other-edition");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("manuscript.md"), "").unwrap();
    TranslationStore::create_edition(
        &other,
        &EditionManifest::new(other_project.source_id, "Other", "ro", "en").unwrap(),
    )
    .unwrap();
    let error = manager().preview(&f.receiver, &other).unwrap_err();
    assert!(error.to_string().contains("same source book"), "{error}");
}

#[test]
fn disabled_entries_keep_their_status_and_provenance() {
    let f = Fixture::new();
    let id = f.add_donor(
        KnowledgeKind::WorldFact(Guidance {
            text: "Old fact.".into(),
        }),
        "reviewed",
    );
    let donor = TranslationKnowledgeManager.read(&f.donor).unwrap().unwrap();
    TranslationKnowledgeManager
        .set_status(&f.donor, donor.revision, id, KnowledgeStatus::Disabled)
        .unwrap();
    let preview = manager().preview(&f.receiver, &f.donor).unwrap();
    assert_eq!(preview.entries[0].entry.status, KnowledgeStatus::Disabled);
    let outcome = manager()
        .adopt(
            &f.receiver,
            &f.donor,
            preview.donor_revision,
            f.receiver_revision(),
            &[KnowledgeImportDecision {
                entry: id,
                accepted: true,
            }],
        )
        .unwrap();
    let KnowledgeImportOutcome::Imported { knowledge, .. } = outcome else {
        panic!("expected adoption");
    };
    assert_eq!(knowledge.entries[0].status, KnowledgeStatus::Disabled);
    assert_eq!(
        knowledge.entries[0].evidence[0],
        KnowledgeEvidence::Import {
            donor_edition: f.donor_id,
            donor_entry: id,
            donor_revision: preview.donor_revision.unwrap(),
            donor_target_language: Some("fr".into()),
        }
    );
}
