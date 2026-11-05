//! Edition knowledge: the learned and manually maintained guidance this edition's AI work is
//! given, with stable identity, status, rationale and evidence.
//!
//! Knowledge is edition-scoped (M4 decision D1). Sharing with another edition happens only
//! through explicit, reviewed donor import; there is no book-level file and no silent
//! inheritance. A category travels with its own payload, so a terminology entry cannot exist
//! without the pair it is about and a guidance entry cannot pretend to be terminology.

use crate::utilities::{
    translation::{EditionId, LanguageTag},
    translation_chapters::ChapterId,
};
use anyhow::{Result, ensure};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Pre-release, like every portable format here. Adding a required field or changing a field's
/// meaning bumps it; an incompatible file is refused by version rather than guessed at.
pub const KNOWLEDGE_FORMAT_VERSION: u32 = 1;

/// Stable entry identity. Never derived from text, order, or category: reordering the list must
/// not change what an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct KnowledgeId(Uuid);

impl KnowledgeId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn is_nil(self) -> bool {
        self.0.is_nil()
    }
}

impl Default for KnowledgeId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for KnowledgeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl TryFrom<&str> for KnowledgeId {
    type Error = anyhow::Error;

    fn try_from(value: &str) -> Result<Self> {
        let id = Uuid::parse_str(value)
            .map_err(|_| anyhow::anyhow!("Invalid knowledge entry identity: {value:?}"))?;
        ensure!(!id.is_nil(), "Knowledge entry identity must not be nil");
        Ok(Self(id))
    }
}

/// Disabled entries stay in the file and keep their evidence; they simply do not enter any
/// prompt. Disabling is reversible; removing is a separate explicit act.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeStatus {
    Active,
    Disabled,
}

/// How an entry came to exist. Manual entries carry no evidence; learned entries name the
/// acceptance they were derived from; imported entries name the donor and the revision they
/// were read at. Evidence is what lets a later reviewer ask "why is this here?".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum KnowledgeEvidence {
    Acceptance {
        chapter: ChapterId,
        acceptance: Uuid,
    },
    Import {
        donor_edition: EditionId,
        donor_entry: KnowledgeId,
        donor_revision: Uuid,
        /// The donor edition's target language at import time. Optional only so pre-import
        /// evidence remains readable; every import made by M4.8 writes it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        donor_target_language: Option<String>,
    },
    /// The entry was learned or imported, then changed by hand. Recorded once, so provenance
    /// cannot keep claiming the current wording is exactly what a model proposed.
    ManualEdit { at: DateTime<Utc> },
}

/// Authorial guidance is free text. The newtype keeps it from being confused with a
/// terminology pair when constructing an entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guidance {
    pub text: String,
}

impl Guidance {
    fn validate(&self) -> Result<()> {
        ensure!(
            !self.text.trim().is_empty(),
            "A knowledge entry needs guidance text"
        );
        Ok(())
    }
}

/// A source term and the wording this edition prefers for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Terminology {
    pub source: String,
    pub preferred: String,
}

impl Terminology {
    fn validate(&self) -> Result<()> {
        ensure!(
            !self.source.trim().is_empty(),
            "A terminology entry needs a source term"
        );
        ensure!(
            !self.preferred.trim().is_empty(),
            "A terminology entry needs preferred wording"
        );
        Ok(())
    }
}

/// What kind of guidance this is, carrying its own payload. The category is derived from the
/// value, so an entry cannot claim terminology while holding free guidance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "category", rename_all = "snake_case")]
pub enum KnowledgeKind {
    /// The highest-priority learned concern: voice and style.
    AuthorialVoice(Guidance),
    /// Book and world facts, authorial intent.
    WorldFact(Guidance),
    /// Language- and edition-specific translation guidance.
    EditionGuidance(Guidance),
    /// Terminology and preferred expressions.
    Terminology(Terminology),
}

/// Stable label for presentation and for prompt ordering. Knowledge itself never orders by
/// this; the selector decides, and the label only describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeCategory {
    AuthorialVoice,
    WorldFact,
    EditionGuidance,
    Terminology,
}

impl KnowledgeKind {
    pub fn category(&self) -> KnowledgeCategory {
        match self {
            Self::AuthorialVoice(_) => KnowledgeCategory::AuthorialVoice,
            Self::WorldFact(_) => KnowledgeCategory::WorldFact,
            Self::EditionGuidance(_) => KnowledgeCategory::EditionGuidance,
            Self::Terminology(_) => KnowledgeCategory::Terminology,
        }
    }

    fn validate(&self) -> Result<()> {
        match self {
            Self::AuthorialVoice(guidance)
            | Self::WorldFact(guidance)
            | Self::EditionGuidance(guidance) => guidance.validate(),
            Self::Terminology(terminology) => terminology.validate(),
        }
    }
}

impl KnowledgeEvidence {
    fn validate(&self) -> Result<()> {
        match self {
            Self::Acceptance {
                chapter,
                acceptance,
            } => {
                ensure!(!chapter.is_nil(), "Evidence needs a real chapter");
                ensure!(!acceptance.is_nil(), "Evidence needs a real acceptance");
            }
            Self::Import {
                donor_edition,
                donor_entry,
                donor_revision,
                donor_target_language,
            } => {
                ensure!(
                    !donor_edition.is_nil(),
                    "Evidence needs a real donor edition"
                );
                ensure!(!donor_entry.is_nil(), "Evidence needs a real donor entry");
                ensure!(
                    !donor_revision.is_nil(),
                    "Evidence needs a real donor revision"
                );
                if let Some(language) = donor_target_language {
                    LanguageTag::parse(language).map_err(|error| {
                        anyhow::anyhow!("Evidence donor target language: {error}")
                    })?;
                }
            }
            Self::ManualEdit { .. } => {}
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeEntry {
    pub id: KnowledgeId,
    pub status: KnowledgeStatus,
    pub kind: KnowledgeKind,
    /// Why this entry exists. Required: an entry without a reason cannot be reviewed.
    pub rationale: String,
    pub evidence: Vec<KnowledgeEvidence>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl KnowledgeEntry {
    pub fn new(
        kind: KnowledgeKind,
        rationale: impl Into<String>,
        at: DateTime<Utc>,
    ) -> Result<Self> {
        let entry = Self {
            id: KnowledgeId::new(),
            status: KnowledgeStatus::Active,
            kind,
            rationale: rationale.into(),
            evidence: Vec::new(),
            created_at: at,
            updated_at: at,
        };
        entry.validate()?;
        Ok(entry)
    }

    /// A direct edit of what the entry says. Identity, status and evidence survive: an edit is
    /// not a new entry and must not silently drop why it exists.
    pub fn replace(
        &mut self,
        kind: KnowledgeKind,
        rationale: impl Into<String>,
        at: DateTime<Utc>,
    ) -> Result<()> {
        // A learned or imported entry whose *wording* is edited by hand no longer says exactly
        // what was learned. Mark it once, so provenance stays truthful without growing on every
        // keystroke. A rationale-only edit changes no wording and must not mark, because M4.7
        // will read this marker as a claim about the text rather than about attention paid.
        let mut candidate = self.clone();
        let learned = candidate
            .evidence
            .iter()
            .any(|evidence| !matches!(evidence, KnowledgeEvidence::ManualEdit { .. }));
        let already_marked = candidate
            .evidence
            .iter()
            .any(|evidence| matches!(evidence, KnowledgeEvidence::ManualEdit { .. }));
        let wording_changed = candidate.kind != kind;
        if learned && !already_marked && wording_changed {
            candidate
                .evidence
                .push(KnowledgeEvidence::ManualEdit { at });
        }
        candidate.kind = kind;
        candidate.rationale = rationale.into();
        candidate.updated_at = at;
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    pub fn set_status(&mut self, status: KnowledgeStatus, at: DateTime<Utc>) {
        self.status = status;
        self.updated_at = at;
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.id.is_nil(),
            "Knowledge entry identity must not be nil"
        );
        ensure!(
            !self.rationale.trim().is_empty(),
            "A knowledge entry needs a rationale"
        );
        ensure!(
            self.updated_at >= self.created_at,
            "A knowledge entry cannot be updated before it was created"
        );
        self.kind.validate()?;
        for evidence in &self.evidence {
            evidence.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeFile {
    pub format_version: u32,
    pub edition_id: EditionId,
    /// Durability identity of this revision. Every direct edit rotates it, so a stale editor
    /// cannot overwrite a newer knowledge state.
    pub revision: Uuid,
    pub entries: Vec<KnowledgeEntry>,
}

impl KnowledgeFile {
    /// The empty starting point for an edition that has never recorded knowledge.
    pub fn empty(edition_id: EditionId) -> Self {
        Self {
            format_version: KNOWLEDGE_FORMAT_VERSION,
            edition_id,
            revision: Uuid::new_v4(),
            entries: Vec::new(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.format_version == KNOWLEDGE_FORMAT_VERSION,
            "Unsupported knowledge format {}; this build understands {}",
            self.format_version,
            KNOWLEDGE_FORMAT_VERSION
        );
        ensure!(!self.edition_id.is_nil(), "Knowledge needs a real edition");
        ensure!(
            !self.revision.is_nil(),
            "Knowledge revision must not be nil"
        );
        let mut seen = std::collections::HashSet::new();
        for entry in &self.entries {
            entry.validate()?;
            ensure!(
                seen.insert(entry.id),
                "Knowledge entry {id} appears more than once",
                id = entry.id
            );
        }
        Ok(())
    }

    pub fn entry(&self, id: KnowledgeId) -> Option<&KnowledgeEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    pub fn active(&self) -> impl Iterator<Item = &KnowledgeEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.status == KnowledgeStatus::Active)
    }

    /// Add a validated entry and rotate the revision. Duplicate identity is refused rather
    /// than merged: identity must not be silently reassigned.
    pub fn add(&mut self, entry: KnowledgeEntry) -> Result<()> {
        entry.validate()?;
        ensure!(
            self.entry(entry.id).is_none(),
            "Knowledge entry {} already exists",
            entry.id
        );
        self.entries.push(entry);
        self.touch();
        Ok(())
    }

    pub fn replace(
        &mut self,
        id: KnowledgeId,
        kind: KnowledgeKind,
        rationale: impl Into<String>,
        at: DateTime<Utc>,
    ) -> Result<()> {
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or_else(|| anyhow::anyhow!("Knowledge entry {id} does not exist"))?;
        entry.replace(kind, rationale, at)?;
        self.touch();
        Ok(())
    }

    pub fn set_status(
        &mut self,
        id: KnowledgeId,
        status: KnowledgeStatus,
        at: DateTime<Utc>,
    ) -> Result<()> {
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or_else(|| anyhow::anyhow!("Knowledge entry {id} does not exist"))?;
        entry.set_status(status, at);
        self.touch();
        Ok(())
    }

    /// Removing is an explicit act, not a status. The file keeps its revision history in Git.
    pub fn remove(&mut self, id: KnowledgeId) -> Result<()> {
        let position = self
            .entries
            .iter()
            .position(|entry| entry.id == id)
            .ok_or_else(|| anyhow::anyhow!("Knowledge entry {id} does not exist"))?;
        self.entries.remove(position);
        self.touch();
        Ok(())
    }

    fn touch(&mut self) {
        self.revision = Uuid::new_v4();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    fn at(second: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, second).unwrap()
    }

    fn learned() -> KnowledgeEntry {
        let mut entry = KnowledgeEntry::new(
            KnowledgeKind::AuthorialVoice(Guidance {
                text: "Dry.".into(),
            }),
            "reviewed",
            at(0),
        )
        .unwrap();
        entry.evidence.push(KnowledgeEvidence::Acceptance {
            chapter: ChapterId::new(),
            acceptance: Uuid::new_v4(),
        });
        entry
    }

    #[test]
    fn a_refused_edit_leaves_the_entry_untouched() {
        let mut entry = learned();
        let before = entry.clone();
        let error = entry
            .replace(
                KnowledgeKind::AuthorialVoice(Guidance { text: "  ".into() }),
                "changed",
                at(1),
            )
            .unwrap_err();
        assert!(error.to_string().contains("guidance text"));
        assert_eq!(entry, before);
    }

    #[test]
    fn a_rationale_only_edit_does_not_claim_the_wording_was_edited_by_hand() {
        let mut entry = learned();
        entry
            .replace(
                KnowledgeKind::AuthorialVoice(Guidance {
                    text: "Dry.".into(),
                }),
                "a better reason",
                at(1),
            )
            .unwrap();
        assert!(
            !entry
                .evidence
                .iter()
                .any(|evidence| matches!(evidence, KnowledgeEvidence::ManualEdit { .. }))
        );
    }
}
