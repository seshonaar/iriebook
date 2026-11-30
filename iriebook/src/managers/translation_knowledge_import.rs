//! Same-source donor import: one-time, per-entry reviewed, no ongoing dependency.
//!
//! Donor entries are presented with their original identity, kind, status and rationale. Adoption
//! creates a new local entry and records [`KnowledgeEvidence::Import`] with the donor edition,
//! entry, revision and target language. Manual instructions are a separate explicit copy and are
//! never touched by knowledge adoption.

use crate::{
    managers::translation_knowledge::TranslationKnowledgeManager,
    resource_access::{
        translation_instructions::{InstructionLevel, InstructionStore, InstructionText},
        translation_knowledge::KnowledgeStore,
        translation_store::TranslationStore,
    },
    utilities::{
        editorial::SnapshotId,
        knowledge_import::{KnowledgeImportCandidate, KnowledgeImportDecision},
        translation::{EditionId, EditionManifest},
        translation_knowledge::{KnowledgeEntry, KnowledgeEvidence, KnowledgeFile, KnowledgeId},
    },
};
use anyhow::{Context, Result, ensure};
use chrono::Utc;
use std::{collections::HashSet, path::Path};
use uuid::Uuid;

#[derive(Debug, Default, Clone, Copy)]
pub struct TranslationKnowledgeImportManager;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeImportPreview {
    pub donor_edition: EditionId,
    pub donor_revision: Option<Uuid>,
    pub donor_target_language: String,
    pub receiving_target_language: String,
    pub entries: Vec<KnowledgeImportCandidate>,
}

#[derive(Debug)]
pub enum KnowledgeImportOutcome {
    Imported {
        knowledge: KnowledgeFile,
        /// Donor entry identities that were adopted, in donor order.
        imported: Vec<KnowledgeId>,
    },
    NoChange {
        knowledge: Option<KnowledgeFile>,
    },
    DonorChanged,
    ReceiverChanged,
    UnknownEntry {
        entry: KnowledgeId,
    },
}

#[derive(Debug)]
pub enum ManualInstructionCopy {
    Copied(InstructionText),
    NoDonorInstructions,
    NoChange,
}

impl TranslationKnowledgeImportManager {
    /// Read both editions and present the donor's entries. This is a review value; it writes
    /// nothing and records no dependency.
    pub fn preview(&self, receiver: &Path, donor: &Path) -> Result<KnowledgeImportPreview> {
        let (receiver_manifest, donor_manifest) = self.lineage(receiver, donor)?;
        let knowledge = TranslationKnowledgeManager.read(donor)?;
        let entries = knowledge
            .as_ref()
            .map(|file| {
                file.entries
                    .iter()
                    .cloned()
                    .map(|entry| KnowledgeImportCandidate {
                        language_specific: donor_manifest.target_language
                            != receiver_manifest.target_language,
                        entry,
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(KnowledgeImportPreview {
            donor_edition: donor_manifest.edition_id,
            donor_revision: knowledge.as_ref().map(|file| file.revision),
            donor_target_language: donor_manifest.target_language.as_str().to_owned(),
            receiving_target_language: receiver_manifest.target_language.as_str().to_owned(),
            entries,
        })
    }

    /// Adopt the accepted donor entries as one local knowledge revision. Both revisions are
    /// concurrency tokens: a donor change invalidates the review, and a receiver change is not
    /// overwritten. Rejected entries are not written.
    pub fn adopt(
        &self,
        receiver: &Path,
        donor: &Path,
        expected_donor_revision: Option<Uuid>,
        expected_receiver_revision: Option<Uuid>,
        decisions: &[KnowledgeImportDecision],
    ) -> Result<KnowledgeImportOutcome> {
        let (receiver_manifest, donor_manifest) = self.lineage(receiver, donor)?;
        let donor_knowledge = TranslationKnowledgeManager.read(donor)?;
        let receiver_knowledge = TranslationKnowledgeManager.read(receiver)?;
        if donor_knowledge.as_ref().map(|file| file.revision) != expected_donor_revision {
            return Ok(KnowledgeImportOutcome::DonorChanged);
        }
        if receiver_knowledge.as_ref().map(|file| file.revision) != expected_receiver_revision {
            return Ok(KnowledgeImportOutcome::ReceiverChanged);
        }
        let donor_entries = donor_knowledge
            .as_ref()
            .map(|file| file.entries.as_slice())
            .unwrap_or(&[]);
        ensure!(
            decisions.len() == donor_entries.len(),
            "Every donor entry needs exactly one import decision"
        );
        if donor_entries.is_empty() {
            return Ok(KnowledgeImportOutcome::NoChange {
                knowledge: receiver_knowledge,
            });
        }
        let mut decided = HashSet::new();
        for decision in decisions {
            ensure!(
                decided.insert(decision.entry),
                "A donor entry was decided twice"
            );
            if !donor_entries.iter().any(|entry| entry.id == decision.entry) {
                return Ok(KnowledgeImportOutcome::UnknownEntry {
                    entry: decision.entry,
                });
            }
        }
        for entry in donor_entries {
            ensure!(
                decided.contains(&entry.id),
                "Donor entry {id} has no import decision",
                id = entry.id
            );
        }

        let mut next = receiver_knowledge
            .clone()
            .unwrap_or_else(|| KnowledgeFile::empty(receiver_manifest.edition_id));
        let mut imported = Vec::new();
        let now = Utc::now();
        let donor_revision = donor_knowledge
            .as_ref()
            .context("Donor knowledge disappeared after review")?
            .revision;
        for entry in donor_entries {
            let accepted = decisions
                .iter()
                .find(|decision| decision.entry == entry.id)
                .is_some_and(|decision| decision.accepted);
            if !accepted {
                continue;
            }
            let mut adopted =
                KnowledgeEntry::new(entry.kind.clone(), entry.rationale.clone(), now)?;
            adopted.status = entry.status;
            adopted.evidence = vec![KnowledgeEvidence::Import {
                donor_edition: donor_manifest.edition_id,
                donor_entry: entry.id,
                donor_revision,
                donor_target_language: Some(donor_manifest.target_language.as_str().to_owned()),
            }];
            adopted.updated_at = now;
            next.add(adopted)?;
            imported.push(entry.id);
        }
        if imported.is_empty() {
            return Ok(KnowledgeImportOutcome::NoChange {
                knowledge: receiver_knowledge,
            });
        }
        KnowledgeStore::new(receiver).write(receiver_knowledge.as_ref(), &next)?;
        Ok(KnowledgeImportOutcome::Imported {
            knowledge: next,
            imported,
        })
    }

    /// Copy the donor edition's manual instructions into the receiver, separately from knowledge
    /// adoption. The shared book instructions already have one home for both editions and are not
    /// copied. Absence on the donor does not erase the receiver.
    pub fn copy_manual_instructions(
        &self,
        receiver: &Path,
        donor: &Path,
        source: &Path,
        expected_receiver: Option<&SnapshotId>,
    ) -> Result<ManualInstructionCopy> {
        self.lineage(receiver, donor)?;
        self.source_lineage(source, receiver)?;
        let donor_instructions = InstructionStore::read(InstructionLevel::Edition, source, donor)?;
        let Some(donor_instructions) = donor_instructions else {
            return Ok(ManualInstructionCopy::NoDonorInstructions);
        };
        let receiver_instructions =
            InstructionStore::read(InstructionLevel::Edition, source, receiver)?;
        if receiver_instructions.as_ref().map(|text| &text.hash) == expected_receiver
            && receiver_instructions
                .as_ref()
                .map(|text| text.text.as_str())
                == Some(donor_instructions.text.as_str())
        {
            return Ok(ManualInstructionCopy::NoChange);
        }
        let copied = InstructionStore::write(
            InstructionLevel::Edition,
            source,
            receiver,
            expected_receiver,
            &donor_instructions.text,
        )?;
        let copied = copied.context("Copying non-empty instructions produced no file")?;
        Ok(ManualInstructionCopy::Copied(copied))
    }

    fn lineage(&self, receiver: &Path, donor: &Path) -> Result<(EditionManifest, EditionManifest)> {
        let receiver_manifest =
            TranslationStore::load_edition(receiver)?.context("Receiving edition is missing")?;
        let donor_manifest =
            TranslationStore::load_edition(donor)?.context("Donor edition is missing")?;
        ensure!(
            receiver_manifest.source_id == donor_manifest.source_id,
            "A donor must be an edition of the same source book"
        );
        ensure!(
            receiver_manifest.edition_id != donor_manifest.edition_id,
            "An edition cannot import knowledge from itself"
        );
        Ok((receiver_manifest, donor_manifest))
    }

    fn source_lineage(&self, source: &Path, edition: &Path) -> Result<()> {
        let manifest =
            TranslationStore::load_edition(edition)?.context("Edition manifest is missing")?;
        let project = TranslationStore::load_source(source).with_context(|| {
            format!(
                "The source book for this edition is unavailable: {}",
                source.display()
            )
        })?;
        let project = project.context("The source book is not registered")?;
        ensure!(
            project.source_id == manifest.source_id,
            "The source book does not belong to this edition's lineage"
        );
        Ok(())
    }
}
