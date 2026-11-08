//! Reviewed source-update proposals.
//!
//! The model may only offer edits against the exact change set and current working text.
//! It never supplies snapshots, spans, ids, or decisions. The engine resolves the model's
//! response into stable proposal-item identities; a durable proposal is immutable and
//! validates the complete change set at its read boundary.

use crate::utilities::{
    chapter_operations::{ModelProvenance, OperationBudget, OperationId, SourceUpdateInputs},
    source_evolution::{SourceChange, SourceChangeId, SourceChangeKind, SourceChangeSet},
    translation::EditionId,
    translation_chapters::ChapterId,
};
use anyhow::{Result, ensure};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Pre-release. A required field or changed meaning bumps this; old proposals are refused
/// explicitly rather than guessed at.
pub const SOURCE_UPDATE_PROPOSAL_FORMAT_VERSION: u32 = 1;

/// Identity of the prompt policy a proposal was produced under.
pub const SOURCE_UPDATE_PROMPT: &str = "source_update_prompt/v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceUpdateAction {
    InsertBefore,
    InsertAfter,
    Replace,
    Delete,
}

/// What the model is allowed to return. It names a source change and quotes a target from
/// the current working translation; it cannot name a snapshot, span, or proposal identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelSourceUpdateEdit {
    pub change: SourceChangeId,
    pub action: SourceUpdateAction,
    pub target: String,
    #[serde(default)]
    pub replacement: Option<String>,
    #[serde(default)]
    pub rationale: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelSourceUpdateResponse {
    pub edits: Vec<ModelSourceUpdateEdit>,
}

/// Why a model response could not become a proposal. A batch with any violation is not a
/// proposal; it must not be presented as a checked, complete answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProposalViolation {
    Malformed(String),
    InvalidChangeSet(String),
    EmptyTarget { index: usize },
    InvalidReplacement { index: usize },
    EmptyRationale { index: usize },
    UnknownChange { index: usize },
    DuplicateChange { index: usize },
    ActionMismatch { index: usize },
}

/// One engine-vouched proposal item. The identity is assigned by the engine, not the model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceUpdateEdit {
    pub id: Uuid,
    pub change: SourceChangeId,
    pub action: SourceUpdateAction,
    pub target: String,
    #[serde(default)]
    pub replacement: Option<String>,
    #[serde(default)]
    pub rationale: Option<String>,
}

impl SourceUpdateEdit {
    fn validate_against(&self, changes: &SourceChangeSet) -> Result<()> {
        ensure!(!self.id.is_nil(), "A source-update edit needs an identity");
        ensure!(
            !self.target.trim().is_empty(),
            "A source-update edit needs a target"
        );
        match self.action {
            SourceUpdateAction::Delete => ensure!(
                self.replacement.is_none(),
                "A deletion must not carry replacement text"
            ),
            SourceUpdateAction::InsertBefore
            | SourceUpdateAction::InsertAfter
            | SourceUpdateAction::Replace => ensure!(
                self.replacement
                    .as_deref()
                    .is_some_and(|text| !text.trim().is_empty()),
                "An insertion or replacement needs non-empty replacement text"
            ),
        }
        if let Some(rationale) = &self.rationale {
            ensure!(
                !rationale.trim().is_empty(),
                "A proposal rationale must not be empty"
            );
        }
        let change = changes
            .changes
            .iter()
            .find(|change| change.id == self.change)
            .ok_or_else(|| anyhow::anyhow!("A source-update edit names an unknown change"))?;
        let action_matches = matches!(
            (change.kind, self.action),
            (
                SourceChangeKind::Insert,
                SourceUpdateAction::InsertBefore | SourceUpdateAction::InsertAfter
            ) | (SourceChangeKind::Replace, SourceUpdateAction::Replace)
                | (SourceChangeKind::Delete, SourceUpdateAction::Delete)
        );
        ensure!(
            action_matches,
            "A source-update action does not match its source change kind"
        );
        Ok(())
    }
}

/// The immutable proposal's provenance. The operation record supplies the model and budget;
/// the proposal carries them so it can be read without ambient state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceUpdateProvenance {
    pub operation: OperationId,
    pub edition_id: EditionId,
    pub chapter: ChapterId,
    pub model: ModelProvenance,
    pub budget: OperationBudget,
    pub prompt: String,
    pub created_at: DateTime<Utc>,
    pub inputs: SourceUpdateInputs,
}

impl SourceUpdateProvenance {
    fn validate(&self) -> Result<()> {
        ensure!(
            !self.operation.is_nil(),
            "A source update needs a real operation"
        );
        ensure!(
            !self.edition_id.is_nil(),
            "A source update needs a real edition"
        );
        ensure!(
            !self.chapter.is_nil(),
            "A source update needs a real chapter"
        );
        self.model.validate()?;
        self.budget.validate()?;
        ensure!(
            !self.prompt.trim().is_empty(),
            "A source update proposal needs a prompt identity"
        );
        self.inputs.validate()
    }
}

/// A durable, immutable offer. It names its complete change set, so a read can validate the
/// set rather than trusting a referenced digest. Missing changes are allowed; they remain
/// unaddressed and are exposed by [`Self::unaddressed`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceUpdateProposal {
    pub format_version: u32,
    pub provenance: SourceUpdateProvenance,
    pub change_set: SourceChangeSet,
    pub edits: Vec<SourceUpdateEdit>,
}

impl SourceUpdateProposal {
    /// Build a proposal from already-resolved edits, stamping the prompt policy of this build.
    pub fn new(
        mut provenance: SourceUpdateProvenance,
        change_set: SourceChangeSet,
        edits: Vec<SourceUpdateEdit>,
    ) -> Result<Self> {
        provenance.prompt = SOURCE_UPDATE_PROMPT.to_owned();
        let proposal = Self {
            format_version: SOURCE_UPDATE_PROPOSAL_FORMAT_VERSION,
            provenance,
            change_set,
            edits,
        };
        proposal.validate()?;
        Ok(proposal)
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.format_version == SOURCE_UPDATE_PROPOSAL_FORMAT_VERSION,
            "Unsupported source-update proposal format {}; this build understands {}",
            self.format_version,
            SOURCE_UPDATE_PROPOSAL_FORMAT_VERSION
        );
        self.provenance.validate()?;
        self.change_set.validate()?;
        ensure!(
            self.provenance
                .inputs
                .change_evidence_matches(&self.change_set),
            "A source-update proposal's change identity does not match its change set"
        );
        let mut edit_ids = std::collections::HashSet::new();
        let mut change_ids = std::collections::HashSet::new();
        for edit in &self.edits {
            ensure!(
                edit_ids.insert(edit.id),
                "A source-update proposal cannot repeat an edit identity"
            );
            ensure!(
                change_ids.insert(edit.change.clone()),
                "A source-update proposal cannot address one change twice"
            );
            edit.validate_against(&self.change_set)?;
        }
        Ok(())
    }

    /// Changes the model left unaddressed, in source-change order. These remain unresolved;
    /// their absence is never a coverage claim.
    pub fn unaddressed(&self) -> Vec<&SourceChange> {
        let addressed: std::collections::HashSet<_> =
            self.edits.iter().map(|edit| &edit.change).collect();
        self.change_set
            .changes
            .iter()
            .filter(|change| !addressed.contains(&change.id))
            .collect()
    }

    pub fn edit_for(&self, change: &SourceChangeId) -> Option<&SourceUpdateEdit> {
        self.edits.iter().find(|edit| &edit.change == change)
    }
}

/// Resolve a model response against the exact change set. Missing changes are allowed;
/// unknown, duplicate, malformed, or action-mismatched edits reject the whole response.
pub fn resolve_model_response(
    response: &str,
    changes: &SourceChangeSet,
) -> Result<Vec<SourceUpdateEdit>, ProposalViolation> {
    changes
        .validate()
        .map_err(|error| ProposalViolation::InvalidChangeSet(error.to_string()))?;
    let parsed: ModelSourceUpdateResponse = serde_json::from_str(response)
        .map_err(|error| ProposalViolation::Malformed(error.to_string()))?;
    let mut seen = std::collections::HashSet::new();
    let mut edits = Vec::with_capacity(parsed.edits.len());
    for (index, edit) in parsed.edits.into_iter().enumerate() {
        if edit.target.trim().is_empty() {
            return Err(ProposalViolation::EmptyTarget { index });
        }
        let replacement = match edit.action {
            SourceUpdateAction::Delete => {
                if edit
                    .replacement
                    .as_deref()
                    .is_some_and(|text| !text.is_empty())
                {
                    return Err(ProposalViolation::InvalidReplacement { index });
                }
                None
            }
            SourceUpdateAction::InsertBefore
            | SourceUpdateAction::InsertAfter
            | SourceUpdateAction::Replace => {
                let Some(replacement) = edit.replacement.filter(|text| !text.trim().is_empty())
                else {
                    return Err(ProposalViolation::InvalidReplacement { index });
                };
                Some(replacement)
            }
        };
        let rationale = match edit.rationale {
            Some(rationale) if rationale.trim().is_empty() => {
                return Err(ProposalViolation::EmptyRationale { index });
            }
            Some(rationale) => Some(rationale),
            None => None,
        };
        let change = changes
            .changes
            .iter()
            .find(|change| change.id == edit.change)
            .ok_or(ProposalViolation::UnknownChange { index })?;
        let action_matches = matches!(
            (change.kind, edit.action),
            (
                SourceChangeKind::Insert,
                SourceUpdateAction::InsertBefore | SourceUpdateAction::InsertAfter
            ) | (SourceChangeKind::Replace, SourceUpdateAction::Replace)
                | (SourceChangeKind::Delete, SourceUpdateAction::Delete)
        );
        if !action_matches {
            return Err(ProposalViolation::ActionMismatch { index });
        }
        if !seen.insert(edit.change.clone()) {
            return Err(ProposalViolation::DuplicateChange { index });
        }
        edits.push(SourceUpdateEdit {
            id: Uuid::new_v4(),
            change: edit.change,
            action: edit.action,
            target: edit.target,
            replacement,
            rationale,
        });
    }
    Ok(edits)
}
