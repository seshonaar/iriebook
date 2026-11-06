//! Presentation-facing donor import.
//!
//! The core manager owns lineage checks, per-entry decisions, both concurrency tokens and the
//! separate manual-instruction copy. This module projects donor candidates into owned review
//! values and parses the decision vocabulary; it never merges or writes knowledge itself.

use crate::translation_knowledge::{KnowledgeEvidenceView, KnowledgeView, entry_view, view};
use anyhow::{Context, Result};
use iriebook::{
    managers::translation_knowledge_import::{
        KnowledgeImportOutcome, KnowledgeImportPreview, ManualInstructionCopy,
        TranslationKnowledgeImportManager,
    },
    utilities::{
        editorial::SnapshotId,
        knowledge_import::{KnowledgeImportCandidate, KnowledgeImportDecision},
        translation_knowledge::KnowledgeId,
    },
};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Type)]
pub struct KnowledgeImportCandidateView {
    pub id: String,
    /// `active | disabled`
    pub status: String,
    /// `authorial_voice | world_fact | edition_guidance | terminology`
    pub category: String,
    pub text: Option<String>,
    pub source_term: Option<String>,
    pub preferred: Option<String>,
    pub rationale: String,
    pub evidence: Vec<KnowledgeEvidenceView>,
    pub language_specific: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct KnowledgeImportPreviewView {
    pub donor_edition: String,
    pub donor_revision: Option<String>,
    pub receiver_revision: Option<String>,
    pub donor_target_language: String,
    pub receiver_target_language: String,
    pub entries: Vec<KnowledgeImportCandidateView>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct KnowledgeImportDecisionInput {
    pub entry: String,
    pub accepted: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct KnowledgeImportOutcomeView {
    /// `imported | no_change | donor_changed | receiver_changed | unknown_entry`
    pub state: String,
    pub knowledge: Option<KnowledgeView>,
    pub imported: Vec<String>,
    pub unknown_entry: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ManualInstructionCopyView {
    /// `copied | no_donor_instructions | no_change`
    pub state: String,
    pub text: Option<String>,
    pub hash: Option<String>,
}

pub fn preview(book_path: &str, donor_path: &str) -> Result<KnowledgeImportPreviewView> {
    let receiver = edition_path(book_path)?;
    let donor = edition_path(donor_path)?;
    let manager = TranslationKnowledgeImportManager;
    let preview = manager.preview(&receiver, &donor)?;
    let receiver_knowledge =
        iriebook::managers::translation_knowledge::TranslationKnowledgeManager.read(&receiver)?;
    Ok(preview_view(
        preview,
        receiver_knowledge.map(|file| file.revision),
    ))
}

pub fn adopt(
    book_path: &str,
    donor_path: &str,
    expected_donor_revision: Option<&str>,
    expected_receiver_revision: Option<&str>,
    decisions: Vec<KnowledgeImportDecisionInput>,
) -> Result<KnowledgeImportOutcomeView> {
    let receiver = edition_path(book_path)?;
    let donor = edition_path(donor_path)?;
    let manager = TranslationKnowledgeImportManager;
    let decisions = decisions
        .into_iter()
        .map(|decision| {
            Ok(KnowledgeImportDecision {
                entry: KnowledgeId::try_from(decision.entry.as_str())?,
                accepted: decision.accepted,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let outcome = manager.adopt(
        &receiver,
        &donor,
        parse_uuid(expected_donor_revision)?,
        parse_uuid(expected_receiver_revision)?,
        &decisions,
    )?;
    Ok(outcome_view(outcome))
}

pub fn copy_manual_instructions(
    book_path: &str,
    library_path: &str,
    donor_path: &str,
    expected_receiver: Option<&str>,
) -> Result<ManualInstructionCopyView> {
    let receiver = edition_path(book_path)?;
    let donor = edition_path(donor_path)?;
    let source = source_folder(library_path, &receiver)?;
    let expected = expected_receiver
        .filter(|value| !value.is_empty())
        .map(|value| SnapshotId::try_from(value.to_owned()))
        .transpose()?;
    let manager = TranslationKnowledgeImportManager;
    Ok(
        match manager.copy_manual_instructions(&receiver, &donor, &source, expected.as_ref())? {
            ManualInstructionCopy::Copied(text) => ManualInstructionCopyView {
                state: "copied".into(),
                text: Some(text.text),
                hash: Some(text.hash.as_str().to_owned()),
            },
            ManualInstructionCopy::NoDonorInstructions => ManualInstructionCopyView {
                state: "no_donor_instructions".into(),
                text: None,
                hash: None,
            },
            ManualInstructionCopy::NoChange => ManualInstructionCopyView {
                state: "no_change".into(),
                text: None,
                hash: None,
            },
        },
    )
}

fn preview_view(
    preview: KnowledgeImportPreview,
    receiver_revision: Option<Uuid>,
) -> KnowledgeImportPreviewView {
    KnowledgeImportPreviewView {
        donor_edition: preview.donor_edition.to_string(),
        donor_revision: preview.donor_revision.map(|revision| revision.to_string()),
        receiver_revision: receiver_revision.map(|revision| revision.to_string()),
        donor_target_language: preview.donor_target_language,
        receiver_target_language: preview.receiving_target_language,
        entries: preview.entries.iter().map(candidate_view).collect(),
    }
}

fn candidate_view(candidate: &KnowledgeImportCandidate) -> KnowledgeImportCandidateView {
    let entry = entry_view(&candidate.entry);
    KnowledgeImportCandidateView {
        id: entry.id,
        status: entry.status,
        category: entry.category,
        text: entry.text,
        source_term: entry.source_term,
        preferred: entry.preferred,
        rationale: entry.rationale,
        evidence: entry.evidence,
        language_specific: candidate.language_specific,
    }
}

fn outcome_view(outcome: KnowledgeImportOutcome) -> KnowledgeImportOutcomeView {
    match outcome {
        KnowledgeImportOutcome::Imported {
            knowledge,
            imported,
        } => KnowledgeImportOutcomeView {
            state: "imported".into(),
            knowledge: Some(view(Some(knowledge))),
            imported: imported.iter().map(|id| id.to_string()).collect(),
            unknown_entry: None,
        },
        KnowledgeImportOutcome::NoChange { knowledge } => KnowledgeImportOutcomeView {
            state: "no_change".into(),
            knowledge: Some(view(knowledge)),
            imported: Vec::new(),
            unknown_entry: None,
        },
        KnowledgeImportOutcome::DonorChanged => KnowledgeImportOutcomeView {
            state: "donor_changed".into(),
            knowledge: None,
            imported: Vec::new(),
            unknown_entry: None,
        },
        KnowledgeImportOutcome::ReceiverChanged => KnowledgeImportOutcomeView {
            state: "receiver_changed".into(),
            knowledge: None,
            imported: Vec::new(),
            unknown_entry: None,
        },
        KnowledgeImportOutcome::UnknownEntry { entry } => KnowledgeImportOutcomeView {
            state: "unknown_entry".into(),
            knowledge: None,
            imported: Vec::new(),
            unknown_entry: Some(entry.to_string()),
        },
    }
}

fn parse_uuid(value: Option<&str>) -> Result<Option<Uuid>> {
    value
        .filter(|value| !value.is_empty())
        .map(|value| Uuid::parse_str(value).with_context(|| format!("Invalid revision {value:?}")))
        .transpose()
}

fn edition_path(book_path: &str) -> Result<PathBuf> {
    Path::new(book_path)
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .context("An edition manuscript path is required")
}

fn source_folder(library_path: &str, edition: &Path) -> Result<PathBuf> {
    let (_, source_manuscript) =
        crate::edition_lineage::resolve_edition_source(Path::new(library_path), edition)?;
    source_manuscript
        .parent()
        .map(Path::to_path_buf)
        .context("Source manuscript has no book folder")
}
