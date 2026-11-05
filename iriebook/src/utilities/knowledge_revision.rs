//! Reviewed knowledge consolidation: the model's proposed change set, the human decisions,
//! and the durable proposal record that binds both to one acceptance.
//!
//! The model never supplies entry identities, baseline revisions, or a decision. It proposes
//! semantic changes against a frozen [`KnowledgeFile`]; this module resolves those changes
//! against that exact baseline, assigns proposal identities, and applies only the accepted
//! subset. Publication is one knowledge revision, never one write per item.

use crate::utilities::{
    chapter_operations::OperationId,
    editorial::SnapshotId,
    translation::{EditionId, LanguageTag},
    translation_chapters::ChapterId,
    translation_knowledge::{
        KnowledgeEntry, KnowledgeEvidence, KnowledgeFile, KnowledgeId, KnowledgeKind,
    },
};
use anyhow::{Result, ensure};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// Pre-release. A required field or a changed meaning bumps this; an incompatible proposal is
/// refused by version rather than guessed at.
pub const KNOWLEDGE_REVISION_FORMAT_VERSION: u32 = 1;

/// Identity of the prompt policy a proposal was produced under.
pub const KNOWLEDGE_REVISION_PROMPT: &str = "knowledge_revision_prompt/v1";

/// A stable proposal-item identity. Decisions name this, never a list position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct KnowledgeChangeId(Uuid);

impl KnowledgeChangeId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn is_nil(self) -> bool {
        self.0.is_nil()
    }
}

impl Default for KnowledgeChangeId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for KnowledgeChangeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl TryFrom<&str> for KnowledgeChangeId {
    type Error = anyhow::Error;

    fn try_from(value: &str) -> Result<Self> {
        let id = Uuid::parse_str(value)
            .map_err(|_| anyhow::anyhow!("Invalid knowledge change identity: {value:?}"))?;
        ensure!(!id.is_nil(), "Knowledge change identity must not be nil");
        Ok(Self(id))
    }
}

/// One reviewed change against the frozen baseline. `Merge` preserves the kept entry's identity
/// and evidence while folding the removed entries' evidence into it; `Remove` is explicit deletion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum KnowledgeChangeAction {
    Add {
        kind: KnowledgeKind,
        rationale: String,
    },
    Revise {
        target: KnowledgeId,
        kind: KnowledgeKind,
        rationale: String,
    },
    Merge {
        keep: KnowledgeId,
        remove: Vec<KnowledgeId>,
        kind: KnowledgeKind,
        rationale: String,
    },
    Remove {
        target: KnowledgeId,
        rationale: String,
    },
}

impl KnowledgeChangeAction {
    fn rationale(&self) -> &str {
        match self {
            Self::Add { rationale, .. }
            | Self::Revise { rationale, .. }
            | Self::Merge { rationale, .. }
            | Self::Remove { rationale, .. } => rationale,
        }
    }

    fn targets(&self) -> Vec<KnowledgeId> {
        match self {
            Self::Add { .. } => Vec::new(),
            Self::Revise { target, .. } | Self::Remove { target, .. } => vec![*target],
            Self::Merge { keep, remove, .. } => {
                let mut targets = Vec::with_capacity(remove.len() + 1);
                targets.push(*keep);
                targets.extend(remove.iter().copied());
                targets
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeChange {
    pub id: KnowledgeChangeId,
    pub action: KnowledgeChangeAction,
}

impl KnowledgeChange {
    fn validate_against(&self, baseline: &KnowledgeFile) -> Result<()> {
        ensure!(
            !self.id.is_nil(),
            "A knowledge change needs a real identity"
        );
        ensure!(
            !self.action.rationale().trim().is_empty(),
            "A knowledge change needs a rationale"
        );
        match &self.action {
            KnowledgeChangeAction::Add { kind, rationale } => {
                KnowledgeEntry::new(kind.clone(), rationale.clone(), Utc::now())?;
            }
            KnowledgeChangeAction::Revise {
                target,
                kind,
                rationale,
            } => {
                let entry = baseline
                    .entry(*target)
                    .ok_or_else(|| anyhow::anyhow!("Knowledge entry {target} does not exist"))?;
                let mut candidate = entry.clone();
                candidate.kind = kind.clone();
                candidate.rationale = rationale.clone();
                candidate.validate()?;
            }
            KnowledgeChangeAction::Merge {
                keep,
                remove,
                kind,
                rationale,
            } => {
                ensure!(
                    !remove.is_empty(),
                    "A merge needs at least one entry to fold"
                );
                ensure!(
                    !remove.contains(keep),
                    "A merge cannot remove the entry it keeps"
                );
                let mut seen = HashSet::new();
                for id in remove {
                    ensure!(seen.insert(*id), "A merge repeats entry {id}");
                }
                let mut candidate = baseline
                    .entry(*keep)
                    .ok_or_else(|| anyhow::anyhow!("Knowledge entry {keep} does not exist"))?
                    .clone();
                candidate.kind = kind.clone();
                candidate.rationale = rationale.clone();
                for id in remove {
                    let entry = baseline
                        .entry(*id)
                        .ok_or_else(|| anyhow::anyhow!("Knowledge entry {id} does not exist"))?;
                    for evidence in &entry.evidence {
                        if !candidate.evidence.contains(evidence) {
                            candidate.evidence.push(evidence.clone());
                        }
                    }
                }
                candidate.validate()?;
            }
            KnowledgeChangeAction::Remove {
                target,
                rationale: _,
            } => {
                ensure!(
                    baseline.entry(*target).is_some(),
                    "Knowledge entry {target} does not exist"
                );
            }
        }
        Ok(())
    }
}

/// What the model is allowed to return. No ids, no baseline revision, no decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum ModelChange {
    Add {
        kind: KnowledgeKind,
        rationale: String,
    },
    Revise {
        target: KnowledgeId,
        kind: KnowledgeKind,
        rationale: String,
    },
    Merge {
        keep: KnowledgeId,
        remove: Vec<KnowledgeId>,
        kind: KnowledgeKind,
        rationale: String,
    },
    Remove {
        target: KnowledgeId,
        rationale: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelChangeSet {
    pub changes: Vec<ModelChange>,
}

/// Why a model response could not become a proposal. One invalid item rejects the whole
/// response: a knowledge revision is a reviewable whole, not a partial write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeViolation {
    Malformed(String),
    EmptyRationale { index: usize },
    UnknownTarget { index: usize },
    DuplicateTarget { index: usize },
    DuplicateAddition { index: usize },
    Unapplicable { detail: String },
}

impl ChangeViolation {
    pub fn detail(&self) -> String {
        match self {
            Self::Malformed(error) => format!("Malformed knowledge change set: {error}"),
            Self::EmptyRationale { index } => {
                format!("Knowledge change {} has no rationale", index + 1)
            }
            Self::UnknownTarget { index } => {
                format!(
                    "Knowledge change {} names an entry outside the baseline",
                    index + 1
                )
            }
            Self::DuplicateTarget { index } => format!(
                "Knowledge change {} targets an entry another change already targets",
                index + 1
            ),
            Self::DuplicateAddition { index } => format!(
                "Knowledge change {} repeats an addition already proposed",
                index + 1
            ),
            Self::Unapplicable { detail } => {
                format!("Knowledge change set cannot be applied: {detail}")
            }
        }
    }
}

/// Resolve one model response against the frozen baseline. The baseline is the only source of
/// entry identities; a target that is absent, repeated, or overlapped is refused rather than
/// repaired. The dry run also catches a change whose payload would make the file invalid.
pub fn resolve_changes(
    baseline: &KnowledgeFile,
    response: &str,
    origin: RevisionOrigin,
    at: DateTime<Utc>,
) -> Result<Vec<KnowledgeChange>, ChangeViolation> {
    let parsed: ModelChangeSet = serde_json::from_str(response)
        .map_err(|error| ChangeViolation::Malformed(error.to_string()))?;
    let mut changes = Vec::with_capacity(parsed.changes.len());
    let mut targets = HashSet::new();
    let mut additions = HashSet::new();
    for (index, change) in parsed.changes.into_iter().enumerate() {
        let rationale = match &change {
            ModelChange::Add { rationale, .. }
            | ModelChange::Revise { rationale, .. }
            | ModelChange::Merge { rationale, .. }
            | ModelChange::Remove { rationale, .. } => rationale,
        };
        if rationale.trim().is_empty() {
            return Err(ChangeViolation::EmptyRationale { index });
        }
        let action = match change {
            ModelChange::Add { kind, rationale } => {
                let identity = serde_json::to_string(&kind)
                    .map_err(|error| ChangeViolation::Malformed(error.to_string()))?;
                let identity = format!("{identity}\0{rationale}");
                if !additions.insert(identity) {
                    return Err(ChangeViolation::DuplicateAddition { index });
                }
                KnowledgeChangeAction::Add { kind, rationale }
            }
            ModelChange::Revise {
                target,
                kind,
                rationale,
            } => {
                if baseline.entry(target).is_none() {
                    return Err(ChangeViolation::UnknownTarget { index });
                }
                KnowledgeChangeAction::Revise {
                    target,
                    kind,
                    rationale,
                }
            }
            ModelChange::Merge {
                keep,
                remove,
                kind,
                rationale,
            } => {
                if baseline.entry(keep).is_none()
                    || remove.is_empty()
                    || remove.iter().any(|id| baseline.entry(*id).is_none())
                {
                    return Err(ChangeViolation::UnknownTarget { index });
                }
                KnowledgeChangeAction::Merge {
                    keep,
                    remove,
                    kind,
                    rationale,
                }
            }
            ModelChange::Remove { target, rationale } => {
                if baseline.entry(target).is_none() {
                    return Err(ChangeViolation::UnknownTarget { index });
                }
                KnowledgeChangeAction::Remove { target, rationale }
            }
        };
        let change = KnowledgeChange {
            id: KnowledgeChangeId::new(),
            action,
        };
        for target in change.action.targets() {
            if !targets.insert(target) {
                return Err(ChangeViolation::DuplicateTarget { index });
            }
        }
        changes.push(change);
    }
    let accepted = vec![true; changes.len()];
    apply_changes(baseline, &changes, &accepted, origin, at).map_err(|error| {
        ChangeViolation::Unapplicable {
            detail: format!("{error:#}"),
        }
    })?;
    Ok(changes)
}

/// One human decision per proposed item. The decision votes on the item's identity, not its
/// position, so reordering a reviewed list cannot silently retarget an approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeDecision {
    pub change: KnowledgeChangeId,
    pub accepted: bool,
}

/// The evidence every accepted change adds to the entry it creates or revises.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RevisionOrigin {
    pub chapter: ChapterId,
    pub acceptance: Uuid,
}

/// Apply the accepted subset to the baseline as **one** resulting file. Rejected items are not
/// written. Identity is preserved on revision and merge; provenance gains the acceptance
/// evidence, so a learned entry always says which acceptance reviewed it.
pub fn apply_changes(
    baseline: &KnowledgeFile,
    changes: &[KnowledgeChange],
    accepted: &[bool],
    origin: RevisionOrigin,
    at: DateTime<Utc>,
) -> Result<KnowledgeFile> {
    ensure!(
        changes.len() == accepted.len(),
        "Every knowledge change needs exactly one decision"
    );
    let mut votes = HashMap::with_capacity(changes.len());
    for (change, accepted) in changes.iter().zip(accepted) {
        ensure!(
            votes.insert(change.id, *accepted).is_none(),
            "Knowledge change {id} was decided twice",
            id = change.id
        );
    }
    ensure!(
        votes.len() == changes.len(),
        "A decision names an item outside the proposal"
    );

    let evidence = KnowledgeEvidence::Acceptance {
        chapter: origin.chapter,
        acceptance: origin.acceptance,
    };
    let mut next = baseline.clone();
    let mut applied = false;
    for change in changes {
        if !votes[&change.id] {
            continue;
        }
        applied = true;
        match &change.action {
            KnowledgeChangeAction::Add { kind, rationale } => {
                let mut entry = KnowledgeEntry::new(kind.clone(), rationale.clone(), at)?;
                entry.evidence.push(evidence.clone());
                entry.updated_at = at;
                next.add(entry)?;
            }
            KnowledgeChangeAction::Revise {
                target,
                kind,
                rationale,
            } => {
                let mut entry = next
                    .entry(*target)
                    .ok_or_else(|| anyhow::anyhow!("Knowledge entry {target} does not exist"))?
                    .clone();
                entry.kind = kind.clone();
                entry.rationale = rationale.clone();
                entry.updated_at = at;
                if !entry.evidence.contains(&evidence) {
                    entry.evidence.push(evidence.clone());
                }
                entry.validate()?;
                if let Some(stored) = next.entries.iter_mut().find(|entry| entry.id == *target) {
                    *stored = entry;
                }
            }
            KnowledgeChangeAction::Merge {
                keep,
                remove,
                kind,
                rationale,
            } => {
                ensure!(
                    !remove.is_empty() && !remove.contains(keep),
                    "A merge needs another entry to fold"
                );
                let mut kept = next
                    .entry(*keep)
                    .ok_or_else(|| anyhow::anyhow!("Knowledge entry {keep} does not exist"))?
                    .clone();
                kept.kind = kind.clone();
                kept.rationale = rationale.clone();
                kept.updated_at = at;
                for id in remove {
                    let entry = next
                        .entry(*id)
                        .ok_or_else(|| anyhow::anyhow!("Knowledge entry {id} does not exist"))?;
                    for evidence in &entry.evidence {
                        if !kept.evidence.contains(evidence) {
                            kept.evidence.push(evidence.clone());
                        }
                    }
                }
                if !kept.evidence.contains(&evidence) {
                    kept.evidence.push(evidence.clone());
                }
                kept.validate()?;
                for id in remove {
                    next.remove(*id)?;
                }
                if let Some(stored) = next.entries.iter_mut().find(|entry| entry.id == *keep) {
                    *stored = kept;
                } else {
                    anyhow::bail!("Knowledge entry {keep} disappeared while merging");
                }
            }
            KnowledgeChangeAction::Remove { target, .. } => {
                next.remove(*target)?;
            }
        }
    }
    if applied {
        next.revision = Uuid::new_v4();
    }
    next.validate()?;
    Ok(next)
}

/// The durable facts a proposal is bound to. The knowledge snapshot and revision are both
/// recorded: the revision is the concurrency token, the snapshot is the exact bytes the model
/// reviewed. Manual instructions are bound too, because a proposal reviewed under different
/// guidance is not silently reusable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeRevisionBaseline {
    pub knowledge_revision: Option<Uuid>,
    pub knowledge: Option<SnapshotId>,
    pub instructions: Option<SnapshotId>,
    pub source_manuscript: SnapshotId,
    pub chapter_source: SnapshotId,
    pub accepted: SnapshotId,
    pub proposal: Option<SnapshotId>,
    pub source_language: String,
    pub target_language: String,
    pub review_language: String,
}

impl KnowledgeRevisionBaseline {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.knowledge_revision.is_some() == self.knowledge.is_some(),
            "A knowledge baseline names both its revision and its snapshot, or neither"
        );
        for (label, language) in [
            ("source", &self.source_language),
            ("target", &self.target_language),
            ("review", &self.review_language),
        ] {
            LanguageTag::parse(language)
                .map_err(|error| anyhow::anyhow!("Knowledge revision {label} language: {error}"))?;
        }
        Ok(())
    }
}

/// A cross-file application intent. The record is marked `Applying` before the knowledge file is
/// written, so a crash between the two can be finished or abandoned by inspecting the current
/// revision rather than guessing which half happened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingKnowledgeApplication {
    pub expected_knowledge_revision: Option<Uuid>,
    pub next: KnowledgeFile,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppliedKnowledgeRevision {
    pub knowledge_revision: Uuid,
    pub at: DateTime<Utc>,
}

/// Explicit reconciliation after the baseline moved. The original baseline stays on the record;
/// this note says which newer state the accepted changes were actually rebased onto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeReconciliation {
    pub knowledge_from: Option<Uuid>,
    pub knowledge_to: Option<Uuid>,
    pub instructions_from: Option<SnapshotId>,
    pub instructions_to: Option<SnapshotId>,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeRevisionStatus {
    /// Planned, no model response consolidated yet.
    Draft,
    /// A complete, reviewable proposal. Decisions may be partial until approval.
    Proposed,
    /// An approval is mid-publication; recovery reads the knowledge file to finish or abandon.
    Applying,
    Applied,
    /// The review completed without changing knowledge, including all-rejected proposals.
    NoChange,
}

/// The durable proposal record filed under its operation identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeRevisionRecord {
    pub format_version: u32,
    /// Durability identity of this record, rotated on every transition.
    pub revision: Uuid,
    pub operation: OperationId,
    pub edition_id: EditionId,
    pub chapter: ChapterId,
    pub acceptance: Uuid,
    pub baseline: KnowledgeRevisionBaseline,
    /// The frozen entries the changes were resolved against. Kept beside the snapshot so a
    /// reviewer can apply a decision without reading an operation record first.
    pub baseline_knowledge: KnowledgeFile,
    pub changes: Vec<KnowledgeChange>,
    pub decisions: Vec<KnowledgeDecision>,
    pub status: KnowledgeRevisionStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<PendingKnowledgeApplication>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied: Option<AppliedKnowledgeRevision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reconciled: Option<KnowledgeReconciliation>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl KnowledgeRevisionRecord {
    pub fn new(
        operation: OperationId,
        edition_id: EditionId,
        chapter: ChapterId,
        acceptance: Uuid,
        baseline: KnowledgeRevisionBaseline,
        baseline_knowledge: KnowledgeFile,
        at: DateTime<Utc>,
    ) -> Result<Self> {
        let record = Self {
            format_version: KNOWLEDGE_REVISION_FORMAT_VERSION,
            revision: Uuid::new_v4(),
            operation,
            edition_id,
            chapter,
            acceptance,
            baseline,
            baseline_knowledge,
            changes: Vec::new(),
            decisions: Vec::new(),
            status: KnowledgeRevisionStatus::Draft,
            pending: None,
            applied: None,
            reconciled: None,
            created_at: at,
            updated_at: at,
        };
        record.validate()?;
        Ok(record)
    }

    pub fn finished(&self) -> bool {
        matches!(
            self.status,
            KnowledgeRevisionStatus::Applied | KnowledgeRevisionStatus::NoChange
        )
    }

    pub fn all_decided(&self) -> bool {
        self.decisions.len() == self.changes.len()
            && self
                .changes
                .iter()
                .all(|change| self.decisions.iter().any(|vote| vote.change == change.id))
    }

    pub fn accepted_count(&self) -> usize {
        self.decisions.iter().filter(|vote| vote.accepted).count()
    }

    /// Record the resolved model proposal. A proposal may legitimately be empty.
    pub fn propose(&mut self, changes: Vec<KnowledgeChange>, at: DateTime<Utc>) -> Result<()> {
        ensure!(
            self.status == KnowledgeRevisionStatus::Draft,
            "Only a draft knowledge revision can become a proposal"
        );
        for change in &changes {
            change.validate_against(&self.baseline_knowledge)?;
        }
        let mut ids = HashSet::new();
        for change in &changes {
            ensure!(
                ids.insert(change.id),
                "A proposal contains the same change twice"
            );
        }
        self.changes = changes;
        self.decisions.clear();
        self.status = KnowledgeRevisionStatus::Proposed;
        self.updated_at = at;
        self.touch();
        self.validate()
    }

    /// Persist the whole decision set. Partial decisions are allowed while reviewing; approval
    /// is the point that requires every item to have one.
    pub fn decide(&mut self, decisions: &[KnowledgeDecision], at: DateTime<Utc>) -> Result<()> {
        ensure!(
            self.status == KnowledgeRevisionStatus::Proposed,
            "Only a proposed knowledge revision can take decisions"
        );
        ensure!(
            decisions.len() == self.changes.len(),
            "Every proposed change needs exactly one decision"
        );
        let mut seen = HashSet::new();
        for decision in decisions {
            ensure!(
                seen.insert(decision.change),
                "A knowledge change was decided twice"
            );
            ensure!(
                self.changes
                    .iter()
                    .any(|change| change.id == decision.change),
                "A decision names an item outside the proposal"
            );
        }
        for change in &self.changes {
            ensure!(
                seen.contains(&change.id),
                "Knowledge change {id} has no decision",
                id = change.id
            );
        }
        self.decisions = decisions.to_vec();
        self.updated_at = at;
        self.touch();
        self.validate()
    }

    pub fn begin_apply(
        &mut self,
        pending: PendingKnowledgeApplication,
        at: DateTime<Utc>,
    ) -> Result<()> {
        ensure!(
            self.status == KnowledgeRevisionStatus::Proposed,
            "Only a proposed knowledge revision can be applied"
        );
        ensure!(
            self.all_decided(),
            "Every proposed change needs a decision before approval"
        );
        pending.next.validate()?;
        self.pending = Some(pending);
        self.status = KnowledgeRevisionStatus::Applying;
        self.updated_at = at;
        self.touch();
        self.validate()
    }

    pub fn finish_apply(&mut self, knowledge_revision: Uuid, at: DateTime<Utc>) -> Result<()> {
        ensure!(
            self.status == KnowledgeRevisionStatus::Applying,
            "Only an applying knowledge revision can finish"
        );
        ensure!(
            !knowledge_revision.is_nil(),
            "An applied knowledge revision needs a real revision"
        );
        self.pending = None;
        self.applied = Some(AppliedKnowledgeRevision {
            knowledge_revision,
            at,
        });
        self.status = KnowledgeRevisionStatus::Applied;
        self.updated_at = at;
        self.touch();
        self.validate()
    }

    pub fn finish_no_change(&mut self, at: DateTime<Utc>) -> Result<()> {
        ensure!(
            self.status == KnowledgeRevisionStatus::Proposed,
            "Only a proposed knowledge revision can finish without changes"
        );
        ensure!(
            self.all_decided(),
            "Every proposed change needs a decision before finishing"
        );
        self.pending = None;
        self.applied = None;
        self.status = KnowledgeRevisionStatus::NoChange;
        self.updated_at = at;
        self.touch();
        self.validate()
    }

    /// Abandon a mid-publication intent when the knowledge file moved underneath it. The
    /// proposal returns to `Proposed`; nothing is silently overwritten.
    pub fn cancel_apply(&mut self, at: DateTime<Utc>) -> Result<()> {
        ensure!(
            self.status == KnowledgeRevisionStatus::Applying,
            "Only an applying knowledge revision can be cancelled"
        );
        self.pending = None;
        self.status = KnowledgeRevisionStatus::Proposed;
        self.updated_at = at;
        self.touch();
        self.validate()
    }

    pub fn note_reconciliation(
        &mut self,
        note: KnowledgeReconciliation,
        at: DateTime<Utc>,
    ) -> Result<()> {
        ensure!(
            !self.finished(),
            "A finished knowledge revision cannot be reconciled"
        );
        self.reconciled = Some(note);
        self.updated_at = at;
        self.touch();
        self.validate()
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.format_version == KNOWLEDGE_REVISION_FORMAT_VERSION,
            "Unsupported knowledge revision format {}; this build understands {}",
            self.format_version,
            KNOWLEDGE_REVISION_FORMAT_VERSION
        );
        ensure!(
            !self.revision.is_nil(),
            "Knowledge revision record revision must not be nil"
        );
        ensure!(
            !self.operation.is_nil(),
            "Knowledge revision needs an operation"
        );
        ensure!(
            !self.edition_id.is_nil(),
            "Knowledge revision needs an edition"
        );
        ensure!(!self.chapter.is_nil(), "Knowledge revision needs a chapter");
        ensure!(
            !self.acceptance.is_nil(),
            "Knowledge revision needs an acceptance"
        );
        self.baseline.validate()?;
        self.baseline_knowledge.validate()?;
        ensure!(
            self.baseline_knowledge.edition_id == self.edition_id,
            "Knowledge baseline belongs to a different edition"
        );
        match (
            self.baseline.knowledge_revision,
            self.baseline.knowledge.as_ref(),
            self.baseline_knowledge.entries.is_empty(),
        ) {
            (None, None, true) => {}
            (Some(revision), Some(_), _) => {
                ensure!(
                    revision == self.baseline_knowledge.revision,
                    "Knowledge baseline revision and file disagree"
                );
            }
            _ => anyhow::bail!(
                "A knowledge baseline must name both its revision and snapshot, or neither"
            ),
        }
        ensure!(
            self.updated_at >= self.created_at,
            "A knowledge revision cannot be updated before it was created"
        );

        let mut ids = HashSet::new();
        for change in &self.changes {
            ensure!(
                ids.insert(change.id),
                "A proposal contains the same change twice"
            );
            change.validate_against(&self.baseline_knowledge)?;
        }
        let mut decisions = HashSet::new();
        for decision in &self.decisions {
            ensure!(
                decisions.insert(decision.change),
                "A knowledge change was decided twice"
            );
            ensure!(
                self.changes
                    .iter()
                    .any(|change| change.id == decision.change),
                "A decision names an item outside the proposal"
            );
        }

        match self.status {
            KnowledgeRevisionStatus::Draft => {
                ensure!(
                    self.changes.is_empty() && self.decisions.is_empty(),
                    "A draft knowledge revision has no proposal or decisions"
                );
                ensure!(
                    self.pending.is_none() && self.applied.is_none(),
                    "A draft knowledge revision has no publication state"
                );
            }
            KnowledgeRevisionStatus::Proposed => {
                ensure!(
                    self.pending.is_none() && self.applied.is_none(),
                    "A proposed knowledge revision has no publication state"
                );
            }
            KnowledgeRevisionStatus::Applying => {
                let pending = self
                    .pending
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("An applying revision needs a pending file"))?;
                ensure!(
                    self.all_decided(),
                    "An applying revision needs every item decided"
                );
                ensure!(
                    pending.next.edition_id == self.edition_id,
                    "Pending knowledge belongs to a different edition"
                );
                ensure!(
                    self.applied.is_none(),
                    "An applying revision cannot already be applied"
                );
            }
            KnowledgeRevisionStatus::Applied => {
                ensure!(
                    self.pending.is_none(),
                    "An applied knowledge revision cannot still be pending"
                );
                let applied = self
                    .applied
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("An applied revision needs its result"))?;
                ensure!(
                    !applied.knowledge_revision.is_nil(),
                    "An applied knowledge revision needs a real revision"
                );
                ensure!(
                    self.all_decided(),
                    "An applied revision needs every item decided"
                );
                ensure!(
                    self.decisions.iter().any(|vote| vote.accepted),
                    "An applied revision needs at least one accepted item"
                );
            }
            KnowledgeRevisionStatus::NoChange => {
                ensure!(
                    self.pending.is_none() && self.applied.is_none(),
                    "A no-change revision has no publication state"
                );
                ensure!(
                    self.all_decided(),
                    "A finished no-change review needs every item decided"
                );
            }
        }
        Ok(())
    }

    fn touch(&mut self) {
        self.revision = Uuid::new_v4();
    }
}

#[cfg(test)]
mod tests {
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
}
