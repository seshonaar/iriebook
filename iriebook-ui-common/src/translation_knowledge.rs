//! Presentation-facing views for manual instructions and edition knowledge.
//!
//! The managers remain the only writers and readers of durable truth. This module resolves the
//! edition/source paths, converts their durable shapes into UI values, and parses the small input
//! vocabulary a form uses. It owns no rule about what knowledge means.

use crate::edition_lineage::resolve_edition_source;
use anyhow::{Context, Result, bail, ensure};
use iriebook::{
    managers::{
        translation_guidance::TranslationGuidanceManager,
        translation_knowledge::TranslationKnowledgeManager,
    },
    resource_access::translation_instructions::{InstructionLevel, InstructionText},
    utilities::{
        editorial::SnapshotId,
        translation_knowledge::{
            Guidance, KnowledgeEntry, KnowledgeEvidence, KnowledgeFile, KnowledgeId, KnowledgeKind,
            KnowledgeStatus, Terminology,
        },
    },
};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct InstructionTextView {
    pub text: String,
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct InstructionsView {
    pub book: Option<InstructionTextView>,
    pub edition: Option<InstructionTextView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct KnowledgeEvidenceView {
    /// `acceptance | import | manual_edit`
    pub source: String,
    pub chapter: Option<String>,
    pub acceptance: Option<String>,
    pub donor_edition: Option<String>,
    pub donor_entry: Option<String>,
    pub donor_revision: Option<String>,
    pub donor_target_language: Option<String>,
    pub at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct KnowledgeEntryView {
    pub id: String,
    /// `active | disabled`
    pub status: String,
    /// `authorial_voice | world_fact | edition_guidance | terminology`
    pub category: String,
    /// Present for guidance categories.
    pub text: Option<String>,
    /// Present for terminology.
    pub source_term: Option<String>,
    pub preferred: Option<String>,
    pub rationale: String,
    pub evidence: Vec<KnowledgeEvidenceView>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct KnowledgeView {
    /// `None` means no knowledge file has been recorded yet.
    pub revision: Option<String>,
    pub entries: Vec<KnowledgeEntryView>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct KnowledgeKindInput {
    /// `authorial_voice | world_fact | edition_guidance | terminology`
    pub category: String,
    pub text: Option<String>,
    pub source_term: Option<String>,
    pub preferred: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct KnowledgeEntryDraft {
    pub kind: KnowledgeKindInput,
    pub rationale: String,
}

pub fn instructions_view(book_path: &str, library_path: &str) -> Result<InstructionsView> {
    let (edition, source) = paths(book_path, library_path)?;
    let guidance = TranslationGuidanceManager.read(&source, &edition)?;
    Ok(InstructionsView {
        book: guidance.book.as_ref().map(instruction_view),
        edition: guidance.edition.as_ref().map(instruction_view),
    })
}

pub fn save_instructions(
    book_path: &str,
    library_path: &str,
    level: &str,
    expected_hash: Option<&str>,
    text: &str,
) -> Result<InstructionsView> {
    let (edition, source) = paths(book_path, library_path)?;
    let level = instruction_level(level)?;
    let expected = parse_snapshot(expected_hash)?;
    TranslationGuidanceManager.save(&source, &edition, level, expected.as_ref(), text)?;
    instructions_view(book_path, library_path)
}

pub fn knowledge_view(book_path: &str) -> Result<KnowledgeView> {
    let edition = edition_path(book_path)?;
    Ok(view(TranslationKnowledgeManager.read(&edition)?))
}

pub fn add(
    book_path: &str,
    expected_revision: Option<&str>,
    draft: KnowledgeEntryDraft,
) -> Result<KnowledgeView> {
    let edition = edition_path(book_path)?;
    let expected = parse_revision(expected_revision)?;
    let kind = kind(draft.kind)?;
    Ok(view(Some(TranslationKnowledgeManager.add(
        &edition,
        expected,
        kind,
        draft.rationale,
    )?)))
}

pub fn replace(
    book_path: &str,
    expected_revision: Option<&str>,
    id: &str,
    draft: KnowledgeEntryDraft,
) -> Result<KnowledgeView> {
    let edition = edition_path(book_path)?;
    let expected = parse_revision(expected_revision)?
        .context("Knowledge has not been recorded for this edition")?;
    let id = parse_knowledge_id(id)?;
    let kind = kind(draft.kind)?;
    Ok(view(Some(TranslationKnowledgeManager.replace(
        &edition,
        expected,
        id,
        kind,
        draft.rationale,
    )?)))
}

pub fn set_status(
    book_path: &str,
    expected_revision: Option<&str>,
    id: &str,
    status: &str,
) -> Result<KnowledgeView> {
    let edition = edition_path(book_path)?;
    let expected = parse_revision(expected_revision)?
        .context("Knowledge has not been recorded for this edition")?;
    let id = parse_knowledge_id(id)?;
    let status = match status {
        "active" => KnowledgeStatus::Active,
        "disabled" => KnowledgeStatus::Disabled,
        other => bail!("Unknown knowledge status {other:?}"),
    };
    Ok(view(Some(
        TranslationKnowledgeManager.set_status(&edition, expected, id, status)?,
    )))
}

pub fn remove(book_path: &str, expected_revision: Option<&str>, id: &str) -> Result<KnowledgeView> {
    let edition = edition_path(book_path)?;
    let expected = parse_revision(expected_revision)?
        .context("Knowledge has not been recorded for this edition")?;
    let id = parse_knowledge_id(id)?;
    Ok(view(Some(
        TranslationKnowledgeManager.remove(&edition, expected, id)?,
    )))
}

pub(crate) fn view(file: Option<KnowledgeFile>) -> KnowledgeView {
    match file {
        Some(file) => KnowledgeView {
            revision: Some(file.revision.to_string()),
            entries: file.entries.iter().map(entry_view).collect(),
        },
        None => KnowledgeView {
            revision: None,
            entries: Vec::new(),
        },
    }
}

pub(crate) fn entry_view(entry: &KnowledgeEntry) -> KnowledgeEntryView {
    let (category, text, source_term, preferred) = kind_fields(&entry.kind);
    KnowledgeEntryView {
        id: entry.id.to_string(),
        status: status_label(entry.status).into(),
        category,
        text,
        source_term,
        preferred,
        rationale: entry.rationale.clone(),
        evidence: entry.evidence.iter().map(evidence_view).collect(),
        created_at: entry.created_at.to_rfc3339(),
        updated_at: entry.updated_at.to_rfc3339(),
    }
}

fn evidence_view(evidence: &KnowledgeEvidence) -> KnowledgeEvidenceView {
    match evidence {
        KnowledgeEvidence::Acceptance {
            chapter,
            acceptance,
        } => KnowledgeEvidenceView {
            source: "acceptance".into(),
            chapter: Some(chapter.to_string()),
            acceptance: Some(acceptance.to_string()),
            donor_edition: None,
            donor_entry: None,
            donor_revision: None,
            donor_target_language: None,
            at: None,
        },
        KnowledgeEvidence::Import {
            donor_edition,
            donor_entry,
            donor_revision,
            donor_target_language,
        } => KnowledgeEvidenceView {
            source: "import".into(),
            chapter: None,
            acceptance: None,
            donor_edition: Some(donor_edition.to_string()),
            donor_entry: Some(donor_entry.to_string()),
            donor_revision: Some(donor_revision.to_string()),
            donor_target_language: donor_target_language.clone(),
            at: None,
        },
        KnowledgeEvidence::ManualEdit { at } => KnowledgeEvidenceView {
            source: "manual_edit".into(),
            chapter: None,
            acceptance: None,
            donor_edition: None,
            donor_entry: None,
            donor_revision: None,
            donor_target_language: None,
            at: Some(at.to_rfc3339()),
        },
    }
}

fn instruction_view(text: &InstructionText) -> InstructionTextView {
    InstructionTextView {
        text: text.text.clone(),
        hash: text.hash.as_str().to_owned(),
    }
}

fn kind(input: KnowledgeKindInput) -> Result<KnowledgeKind> {
    Ok(match input.category.as_str() {
        "authorial_voice" => KnowledgeKind::AuthorialVoice(Guidance {
            text: input.text.unwrap_or_default(),
        }),
        "world_fact" => KnowledgeKind::WorldFact(Guidance {
            text: input.text.unwrap_or_default(),
        }),
        "edition_guidance" => KnowledgeKind::EditionGuidance(Guidance {
            text: input.text.unwrap_or_default(),
        }),
        "terminology" => KnowledgeKind::Terminology(Terminology {
            source: input.source_term.unwrap_or_default(),
            preferred: input.preferred.unwrap_or_default(),
        }),
        other => bail!("Unknown knowledge category {other:?}"),
    })
}

fn instruction_level(level: &str) -> Result<InstructionLevel> {
    match level {
        "book" => Ok(InstructionLevel::Book),
        "edition" => Ok(InstructionLevel::Edition),
        other => bail!("Unknown instruction level {other:?}"),
    }
}

fn parse_snapshot(hash: Option<&str>) -> Result<Option<SnapshotId>> {
    hash.filter(|value| !value.is_empty())
        .map(|value| SnapshotId::try_from(value.to_owned()))
        .transpose()
}

fn parse_revision(revision: Option<&str>) -> Result<Option<Uuid>> {
    revision
        .filter(|value| !value.is_empty())
        .map(|value| {
            let value = Uuid::parse_str(value)
                .with_context(|| format!("Invalid knowledge revision {value:?}"))?;
            ensure!(!value.is_nil(), "Knowledge revision must not be nil");
            Ok(value)
        })
        .transpose()
}

fn parse_knowledge_id(id: &str) -> Result<KnowledgeId> {
    KnowledgeId::try_from(id)
}

fn paths(book_path: &str, library_path: &str) -> Result<(std::path::PathBuf, std::path::PathBuf)> {
    let edition = edition_path(book_path)?;
    let (edition, source_manuscript) = resolve_edition_source(Path::new(library_path), &edition)?;
    let source = source_manuscript
        .parent()
        .context("Source manuscript has no book folder")?
        .to_path_buf();
    Ok((edition, source))
}

fn edition_path(book_path: &str) -> Result<std::path::PathBuf> {
    Path::new(book_path)
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .context("An edition manuscript path is required")
}

fn status_label(status: KnowledgeStatus) -> &'static str {
    match status {
        KnowledgeStatus::Active => "active",
        KnowledgeStatus::Disabled => "disabled",
    }
}

/// The one kind-to-display-fields mapping shared by the entries panel and reviewed changes.
pub(crate) fn kind_fields(
    kind: &KnowledgeKind,
) -> (String, Option<String>, Option<String>, Option<String>) {
    let category = category_label(kind.category()).to_owned();
    match kind {
        KnowledgeKind::AuthorialVoice(guidance)
        | KnowledgeKind::WorldFact(guidance)
        | KnowledgeKind::EditionGuidance(guidance) => {
            (category, Some(guidance.text.clone()), None, None)
        }
        KnowledgeKind::Terminology(terminology) => (
            category,
            None,
            Some(terminology.source.clone()),
            Some(terminology.preferred.clone()),
        ),
    }
}

fn category_label(
    category: iriebook::utilities::translation_knowledge::KnowledgeCategory,
) -> &'static str {
    use iriebook::utilities::translation_knowledge::KnowledgeCategory::*;
    match category {
        AuthorialVoice => "authorial_voice",
        WorldFact => "world_fact",
        EditionGuidance => "edition_guidance",
        Terminology => "terminology",
    }
}
