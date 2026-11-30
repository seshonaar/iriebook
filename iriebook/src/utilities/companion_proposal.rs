//! Immutable companion-text proposal domain and pure staleness projection.
//!
//! A proposal is an offer, never an applied state. Application records are separate and
//! append-only; staleness is derived from the snapshots, not stored as a mutable boolean.

use crate::utilities::{
    chapter_operations::ReasoningEffort,
    hash::{sha256_hex, sha256_hex_bytes},
    translation::{EditionId, SourceId},
};
use chrono::{DateTime, Utc};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const COMPANION_PROPOSAL_FORMAT_VERSION: u32 = 3;
pub const COMPANION_APPLICATION_FORMAT_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionTarget {
    Title,
    Blurb,
}

/// The manifest identity a companion source snapshot came from.
///
/// An original book has only a `SourceProject`/`SourceId`; a translation edition has an
/// `EditionManifest`/`EditionId`. Title and blurb generation must work from the original that a
/// translation descends from, so a source identity cannot require an edition id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompanionSourceIdentity {
    Original { source_id: SourceId },
    Edition { edition_id: EditionId },
}

impl CompanionSourceIdentity {
    pub fn is_nil(self) -> bool {
        match self {
            Self::Original { source_id } => source_id.is_nil(),
            Self::Edition { edition_id } => edition_id.is_nil(),
        }
    }

    pub(crate) fn validate(self) -> Result<(), CompanionViolation> {
        if self.is_nil() {
            return Err(CompanionViolation::InvalidSourceIdentity);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CompanionProposalId(Uuid);

impl CompanionProposalId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl Default for CompanionProposalId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for CompanionProposalId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

impl TryFrom<&str> for CompanionProposalId {
    type Error = anyhow::Error;

    fn try_from(value: &str) -> anyhow::Result<Self> {
        let uuid = Uuid::parse_str(value)
            .map_err(|_| anyhow::anyhow!("Invalid companion proposal identity: {value:?}"))?;
        if uuid.is_nil() {
            return Err(anyhow::anyhow!(
                "Companion proposal identity must not be nil"
            ));
        }
        Ok(Self(uuid))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CompanionApplicationId(Uuid);

impl CompanionApplicationId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for CompanionApplicationId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for CompanionApplicationId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Structure-only protected shape. Natural-language text is deliberately excluded because a
/// translation is expected to change it; only structural positions/targets are compared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectedStructure {
    pub headings: Vec<ProtectedHeading>,
    pub links: Vec<ProtectedLink>,
    pub images: Vec<ProtectedImage>,
    pub footnotes: Vec<ProtectedFootnote>,
    pub captions: Vec<ProtectedCaption>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectedHeading {
    pub level: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectedLink {
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectedImage {
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectedFootnote {
    /// Vector order is the protected position; label text is structural identity.
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectedCaption {
    /// Position after the associated image in document order.
    pub after_image: usize,
}

impl ProtectedStructure {
    pub fn extract(text: &str) -> Self {
        let mut structure = Self {
            headings: Vec::new(),
            links: Vec::new(),
            images: Vec::new(),
            footnotes: Vec::new(),
            captions: Vec::new(),
        };
        let mut image_count = 0;
        let mut pending_image_caption = false;
        for event in Parser::new_ext(text, Options::all()) {
            match event {
                Event::Start(Tag::Heading { level, .. }) => {
                    structure
                        .headings
                        .push(ProtectedHeading { level: level as u8 });
                    pending_image_caption = false;
                }
                Event::Start(Tag::Link { dest_url, .. }) => {
                    structure.links.push(ProtectedLink {
                        target: dest_url.into_string(),
                    });
                    pending_image_caption = false;
                }
                Event::Start(Tag::Image { dest_url, .. }) => {
                    image_count += 1;
                    structure.images.push(ProtectedImage {
                        target: dest_url.into_string(),
                    });
                }
                Event::End(TagEnd::Image) => {
                    pending_image_caption = true;
                }
                Event::Start(Tag::Paragraph) if pending_image_caption => {
                    structure.captions.push(ProtectedCaption {
                        after_image: image_count,
                    });
                    pending_image_caption = false;
                }
                Event::FootnoteReference(label) => {
                    structure.footnotes.push(ProtectedFootnote {
                        label: label.into_string(),
                    });
                }
                _ => {}
            }
        }
        structure
    }

    pub fn preserves(source: &str, proposed: &str) -> bool {
        Self::extract(source) == Self::extract(proposed)
    }

    pub fn fingerprint(&self) -> String {
        sha256_hex_bytes(&serde_json::to_vec(self).expect("protected structure serializes"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionPromptIdentity {
    pub policy_version: u32,
    pub prompt_digest: String,
    pub target: CompanionTarget,
    pub source_language: String,
    pub target_language: String,
    pub review_language: String,
}

impl CompanionPromptIdentity {
    pub(crate) fn validate(&self) -> Result<(), CompanionViolation> {
        if self.policy_version == 0
            || self.prompt_digest.trim().is_empty()
            || self.source_language.trim().is_empty()
            || self.target_language.trim().is_empty()
            || self.review_language.trim().is_empty()
        {
            return Err(CompanionViolation::InvalidPromptIdentity);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionModelIdentity {
    pub provider: String,
    pub model: String,
}

impl CompanionModelIdentity {
    pub(crate) fn validate(&self) -> Result<(), CompanionViolation> {
        if self.provider.trim().is_empty()
            || self.model.trim().is_empty()
            || self.provider.contains("://")
            || self.model.contains("://")
            || self.provider.len() > 200
            || self.model.len() > 200
            || self.provider.chars().any(char::is_control)
            || self.model.chars().any(char::is_control)
        {
            return Err(CompanionViolation::InvalidProvenance);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionSourceSnapshot {
    pub text: String,
    pub sha256: String,
}

impl CompanionSourceSnapshot {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let sha256 = sha256_hex(text.as_str());
        Self { text, sha256 }
    }

    pub(crate) fn validate(&self) -> Result<(), CompanionViolation> {
        if self.text.trim().is_empty() || self.sha256 != sha256_hex(&self.text) {
            return Err(CompanionViolation::InvalidSourceSnapshot);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompanionTargetBaseline {
    Title { value: String },
    Blurb { bytes: Vec<u8>, sha256: String },
}

impl CompanionTargetBaseline {
    pub fn from_text(target: CompanionTarget, text: impl Into<String>) -> Self {
        let text = text.into();
        match target {
            CompanionTarget::Title => Self::Title { value: text },
            CompanionTarget::Blurb => {
                let bytes = text.into_bytes();
                let sha256 = sha256_hex_bytes(&bytes);
                Self::Blurb { bytes, sha256 }
            }
        }
    }

    pub fn target(&self) -> CompanionTarget {
        match self {
            Self::Title { .. } => CompanionTarget::Title,
            Self::Blurb { .. } => CompanionTarget::Blurb,
        }
    }

    pub fn text(&self) -> String {
        match self {
            Self::Title { value } => value.clone(),
            Self::Blurb { bytes, .. } => String::from_utf8_lossy(bytes).into_owned(),
        }
    }

    pub(crate) fn validate(&self) -> Result<(), CompanionViolation> {
        match self {
            Self::Title { value } if value.is_empty() => {
                Err(CompanionViolation::InvalidTargetBaseline)
            }
            Self::Blurb { bytes, sha256 } if *sha256 != sha256_hex_bytes(bytes) => {
                Err(CompanionViolation::InvalidTargetBaseline)
            }
            _ => Ok(()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionProvenance {
    pub source_identity: CompanionSourceIdentity,
    pub source_language: String,
    pub target_language: String,
    pub review_language: String,
    pub source: CompanionSourceSnapshot,
    pub target_baseline: CompanionTargetBaseline,
    pub prompt: CompanionPromptIdentity,
    pub model: CompanionModelIdentity,
    /// Operational generation parameters persisted with the proposal so a later reader can
    /// reconstruct the request budget. They are deliberately outside `prompt_digest`.
    pub reserved_output_tokens: u32,
    pub reasoning_effort: Option<ReasoningEffort>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionProposal {
    pub format_version: u32,
    pub id: CompanionProposalId,
    pub target: CompanionTarget,
    pub provenance: CompanionProvenance,
    pub proposed_text: String,
    pub source_structure: ProtectedStructure,
    pub proposed_structure: ProtectedStructure,
}

impl CompanionProposal {
    pub fn new(
        id: CompanionProposalId,
        target: CompanionTarget,
        provenance: CompanionProvenance,
        proposed_text: impl Into<String>,
    ) -> Result<Self, CompanionViolation> {
        let proposed_text = proposed_text.into();
        let proposal = Self {
            format_version: COMPANION_PROPOSAL_FORMAT_VERSION,
            id,
            target,
            source_structure: ProtectedStructure::extract(&provenance.source.text),
            proposed_structure: ProtectedStructure::extract(&proposed_text),
            provenance,
            proposed_text,
        };
        proposal.validate()?;
        Ok(proposal)
    }

    pub fn proposed_target(&self) -> CompanionTargetBaseline {
        CompanionTargetBaseline::from_text(self.target, self.proposed_text.clone())
    }

    pub fn validate(&self) -> Result<(), CompanionViolation> {
        if self.format_version != COMPANION_PROPOSAL_FORMAT_VERSION {
            return Err(CompanionViolation::UnsupportedFormat(self.format_version));
        }
        if self.proposed_text.is_empty() {
            return Err(CompanionViolation::EmptyProposedText);
        }
        if self.source_structure != ProtectedStructure::extract(&self.provenance.source.text) {
            return Err(CompanionViolation::InvalidSourceStructure);
        }
        if self.proposed_structure != ProtectedStructure::extract(&self.proposed_text) {
            return Err(CompanionViolation::InvalidProposedStructure);
        }
        if !ProtectedStructure::preserves(&self.provenance.source.text, &self.proposed_text) {
            return Err(CompanionViolation::StructureViolation);
        }
        if self.provenance.target_baseline.target() != self.target {
            return Err(CompanionViolation::TargetBaselineMismatch);
        }
        self.provenance.source_identity.validate()?;
        self.provenance.source.validate()?;
        self.provenance.target_baseline.validate()?;
        self.provenance.prompt.validate()?;
        self.provenance.model.validate()?;
        if self.provenance.source_language.trim().is_empty()
            || self.provenance.target_language.trim().is_empty()
            || self.provenance.review_language.trim().is_empty()
            || self.provenance.reserved_output_tokens == 0
            || self.provenance.prompt.target != self.target
            || self.provenance.prompt.source_language != self.provenance.source_language
            || self.provenance.prompt.target_language != self.provenance.target_language
            || self.provenance.prompt.review_language != self.provenance.review_language
        {
            return Err(CompanionViolation::InvalidProvenance);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionApplyIntent {
    Normal,
    RecoverLostAppend,
    OverwriteTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionApplicationRecord {
    pub format_version: u32,
    pub id: CompanionApplicationId,
    pub proposal: CompanionProposalId,
    pub intent: CompanionApplyIntent,
    pub pre_apply_target: CompanionTargetBaseline,
    pub applied_target: CompanionTargetBaseline,
    pub applied_structure: ProtectedStructure,
    pub owner_edition: EditionId,
    pub source: CompanionSourceSnapshot,
    pub applied_at: DateTime<Utc>,
}

impl CompanionApplicationRecord {
    pub fn validate(&self, proposal: &CompanionProposal) -> Result<(), CompanionViolation> {
        if self.format_version != COMPANION_APPLICATION_FORMAT_VERSION {
            return Err(CompanionViolation::UnsupportedFormat(self.format_version));
        }
        if self.proposal != proposal.id
            || self.pre_apply_target.target() != proposal.target
            || self.owner_edition.is_nil()
            || self.source != proposal.provenance.source
        {
            return Err(CompanionViolation::InvalidApplicationLink);
        }
        match self.intent {
            CompanionApplyIntent::Normal | CompanionApplyIntent::RecoverLostAppend => {
                if self.pre_apply_target != proposal.provenance.target_baseline {
                    return Err(CompanionViolation::InvalidApplicationLink);
                }
            }
            CompanionApplyIntent::OverwriteTarget => {
                if self.pre_apply_target == proposal.provenance.target_baseline
                    || self.pre_apply_target == proposal.proposed_target()
                {
                    return Err(CompanionViolation::InvalidApplicationLink);
                }
            }
        }
        if self.applied_target != proposal.proposed_target()
            || self.applied_structure != proposal.proposed_structure
        {
            return Err(CompanionViolation::InvalidApplicationLink);
        }
        self.pre_apply_target.validate()?;
        self.applied_target.validate()?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionStaleness {
    pub source: bool,
    pub target: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionProposalView {
    pub proposal: CompanionProposal,
    pub staleness: CompanionStaleness,
    pub target_equals_suggestion: bool,
    pub application: Option<CompanionApplicationRecord>,
}

impl CompanionProposalView {
    pub fn derive(
        proposal: CompanionProposal,
        current_source: &str,
        current_target: &CompanionTargetBaseline,
        application: Option<CompanionApplicationRecord>,
    ) -> Self {
        let source_stale = proposal.provenance.source.sha256 != sha256_hex(current_source);
        let target_baseline = application
            .as_ref()
            .map(|record| &record.applied_target)
            .unwrap_or(&proposal.provenance.target_baseline);
        let target_stale = current_target != target_baseline;
        let target_equals_suggestion = current_target == &proposal.proposed_target();
        Self {
            proposal,
            staleness: CompanionStaleness {
                source: source_stale,
                target: target_stale,
            },
            target_equals_suggestion,
            application,
        }
    }

    pub fn is_applied(&self) -> bool {
        self.application.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CompanionViolation {
    #[error("unsupported companion format version {0}")]
    UnsupportedFormat(u32),
    #[error("companion proposed text is empty")]
    EmptyProposedText,
    #[error("companion source identity is invalid")]
    InvalidSourceIdentity,
    #[error("companion source snapshot is invalid")]
    InvalidSourceSnapshot,
    #[error("companion target baseline is invalid")]
    InvalidTargetBaseline,
    #[error("companion target baseline does not match the target")]
    TargetBaselineMismatch,
    #[error("companion source structure does not match the source")]
    InvalidSourceStructure,
    #[error("companion proposed structure does not match the proposal")]
    InvalidProposedStructure,
    #[error("companion structure was not preserved")]
    StructureViolation,
    #[error("companion prompt identity is invalid")]
    InvalidPromptIdentity,
    #[error("companion provenance is invalid")]
    InvalidProvenance,
    #[error("companion application record does not link to the proposal")]
    InvalidApplicationLink,
}

#[cfg(test)]
#[path = "companion_proposal_tests.rs"]
mod tests;
