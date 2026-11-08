//! Durable chapter operations: the planned batches, their write-ahead dispatch markers,
//! their immutable outputs, and the explicit regeneration history.
//!
//! This is deliberately separate from editorial chapter status. An operation records
//! attempted model work and its durable outcomes; editorial state records wording.
//!
//! The spine — identity, revision, lifecycle, batch outcomes, acknowledgement, supersession
//! and resume matching — is shared by every kind of AI work a chapter can undergo. What
//! differs per kind is the evidence the work was planned against (`OperationWork`), because
//! that is the part whose reasons for change differ. Translation arrived first; assessment
//! and knowledge revision join it in M4 without copying this lifecycle.

use crate::utilities::{
    editorial::SnapshotId,
    hash::Sha256Digest,
    source_evolution::SourceChangeSet,
    translation::{EditionId, LanguageTag},
    translation_chapters::ChapterId,
};
use anyhow::{Result, ensure};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Pre-release: this number is **not stable** until the translation feature is sealed. Adding a
/// required field or changing a field's meaning must bump it, so an incompatible record is
/// refused by version with a clear message rather than failing as a schema error. An optional
/// field with a serde default does not bump it: older records stay readable, which is the only
/// direction that matters while the format is pre-release. `deny_unknown_fields` is a corruption
/// guard, never the compatibility mechanism.
///
/// **The default of a newly added field must be the value that cannot invalidate existing
/// records.** `reasoning_effort` defaults to `None`, the effort that spends the least: an old plan
/// therefore resumes asking for no more reasoning than its reservation allowed. A default of
/// `High` would make every pre-existing plan demand reasoning its reservation never budgeted, and
/// the failure would be a paid truncation rather than a schema error.
///
/// Version 2 (M4.1) makes the record kind-tagged so assessment and knowledge revision can share
/// the lifecycle. `passage_start`/`passage_end` became a typed `BatchScope`, and the translation
/// inputs and segmentation identity moved into `OperationWork`. Version 1 records are refused
/// explicitly: the format is pre-release, and guessing a migration would invent evidence.
pub const CHAPTER_OPERATION_FORMAT_VERSION: u32 = 2;

/// How much internal reasoning a request asks the model to spend.
///
/// Lives here because four layers need the same vocabulary: the connection declares it, the
/// budget policy consumes it, the plan records it, and the adapter renders it. Everything else
/// would make one layer import another's types upward.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ReasoningEffort {
    /// No deliberate reasoning. The safe default for translation: reasoning is spent from the
    /// same output reservation as the answer.
    #[default]
    None,
    Minimal,
    Low,
    Medium,
    High,
}

impl ReasoningEffort {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

impl std::str::FromStr for ReasoningEffort {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "none" => Ok(Self::None),
            "minimal" => Ok(Self::Minimal),
            "low" => Ok(Self::Low),
            "medium" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            other => anyhow::bail!(
                "Unknown reasoning effort {other:?}; expected none, minimal, low, medium or high"
            ),
        }
    }
}

/// Stable operation identity. Never derived from a chapter, path, or dispatch order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct OperationId(Uuid);

impl OperationId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn is_nil(self) -> bool {
        self.0.is_nil()
    }
}

impl Default for OperationId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for OperationId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl TryFrom<&str> for OperationId {
    type Error = anyhow::Error;

    fn try_from(value: &str) -> Result<Self> {
        let id = Uuid::parse_str(value)
            .map_err(|_| anyhow::anyhow!("Invalid operation identity: {value:?}"))?;
        ensure!(!id.is_nil(), "Operation identity must not be nil");
        Ok(Self(id))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationKind {
    TranslateChapter,
    AssessChapter,
    ReviseKnowledge,
    SourceUpdate,
}

/// Coarse operation lifecycle. Editorial chapter status is a different axis: an
/// operation may be complete while its chapter is still unaccepted, or the reverse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationStatus {
    Planned,
    Running,
    CancelRequested,
    Incomplete,
    Completed,
    Superseded,
}

/// Whether a resume is honest against the work a caller would send now. The two failure
/// kinds stay distinct because they mean different things to a person: the evidence moved,
/// or the same evidence would be divided differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResumeVerdict {
    Matches,
    EvidenceChanged,
    PartitionChanged,
    /// The build would select knowledge differently for the same frozen evidence. Refuse
    /// rather than silently send a different block.
    KnowledgeSelectionChanged,
}

/// The one resume rule, applied per kind by `resume_verdict`. Order is meaningful: changed
/// evidence outranks a changed selector, which outranks changed boundaries. Each kind supplies
/// its own fields, but the rule itself has one home.
fn same_work(inputs_match: bool, selector_matches: bool, partition_matches: bool) -> ResumeVerdict {
    if !inputs_match {
        ResumeVerdict::EvidenceChanged
    } else if !selector_matches {
        ResumeVerdict::KnowledgeSelectionChanged
    } else if !partition_matches {
        ResumeVerdict::PartitionChanged
    } else {
        ResumeVerdict::Matches
    }
}

/// The same ordering for kinds that carry explicit evidence and no selectable knowledge block.
/// Encoding "no selector half" in the signature keeps a boolean constant out of the call site.
fn same_work_without_selector(inputs_match: bool, partition_matches: bool) -> ResumeVerdict {
    if !inputs_match {
        ResumeVerdict::EvidenceChanged
    } else if !partition_matches {
        ResumeVerdict::PartitionChanged
    } else {
        ResumeVerdict::Matches
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenUsage {
    pub input_tokens: u32,
    pub output_tokens: u32,
}

/// Durable per-batch state. `Dispatched` is persisted before the request leaves, so a
/// crash can always be recognised as "outcome unknown" rather than "never ran".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum BatchOutcome {
    Planned,
    Dispatched {
        started_at: DateTime<Utc>,
        request_digest: String,
    },
    Completed {
        output: SnapshotId,
        usage: Option<TokenUsage>,
    },
    Failed {
        detail: String,
        /// A rejected response is retained for inspection or explicit retry rather than
        /// discarded. Absent for provider failures that produced no text.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output: Option<SnapshotId>,
    },
    OutcomeUnknown {
        started_at: DateTime<Utc>,
        request_digest: String,
    },
    Cancelled,
}

/// What part of the captured input a batch covers. The scope is kind-specific because the same
/// numbers mean different things per kind: a translation batch covers source passages, while an
/// assessment or knowledge-revision batch will cover a bounded pair of source and translation
/// spans. One shared `start`/`end` pair would silently reinterpret itself per kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scope", rename_all = "snake_case")]
pub enum BatchScope {
    /// Half-open passage range inside the captured chapter source.
    SourcePassages { start: u32, end: u32 },
    /// Half-open passage range covered on both sides of an assessment or knowledge-revision
    /// pair. The kind decides which texts the pair names.
    PairedPassages { start: u32, end: u32 },
    /// Half-open range of ordered source changes covered by one update batch.
    ChangeClusters { start: u32, end: u32 },
}

impl BatchScope {
    pub fn source_passages(start: u32, end: u32) -> Self {
        Self::SourcePassages { start, end }
    }

    pub fn paired_passages(start: u32, end: u32) -> Self {
        Self::PairedPassages { start, end }
    }

    pub fn change_clusters(start: u32, end: u32) -> Self {
        Self::ChangeClusters { start, end }
    }

    /// The passage range, when this batch is a translation batch. Callers that need
    /// translation-specific numbers ask for them rather than assuming every batch has them.
    pub fn as_source_passages(&self) -> Option<(u32, u32)> {
        match self {
            Self::SourcePassages { start, end } => Some((*start, *end)),
            Self::PairedPassages { .. } | Self::ChangeClusters { .. } => None,
        }
    }

    /// The passage range, when this batch is an assessment batch.
    pub fn as_paired_passages(&self) -> Option<(u32, u32)> {
        match self {
            Self::PairedPassages { start, end } => Some((*start, *end)),
            Self::SourcePassages { .. } | Self::ChangeClusters { .. } => None,
        }
    }

    /// The change range, when this batch is a source-update batch.
    pub fn as_change_clusters(&self) -> Option<(u32, u32)> {
        match self {
            Self::ChangeClusters { start, end } => Some((*start, *end)),
            Self::SourcePassages { .. } | Self::PairedPassages { .. } => None,
        }
    }

    fn validate(&self) -> Result<()> {
        match self {
            Self::SourcePassages { start, end }
            | Self::PairedPassages { start, end }
            | Self::ChangeClusters { start, end } => {
                ensure!(
                    end > start,
                    "A batch must cover at least one passage or source change"
                );
            }
        }
        Ok(())
    }
}

/// What the selection chose for one batch, frozen with it. Counts only: the text itself lives
/// in the batch's knowledge snapshot, so a preview never has to parse prose to report facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchKnowledge {
    /// Tokens of the exact frozen block.
    pub selected_tokens: u32,
    pub terminology_included: u32,
    /// Relevant to this batch but did not fit the allowance.
    pub terminology_omitted: u32,
    /// Active terminology that does not occur in this batch.
    pub terminology_irrelevant: u32,
}

/// Plan-level knowledge facts: the cap and the population the selection was drawn from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanKnowledge {
    pub allowance_tokens: u32,
    pub guidance_entries: u32,
    pub active_terminology: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannedBatch {
    pub index: u32,
    pub scope: BatchScope,
    pub estimated_input_tokens: u32,
    pub reserved_output_tokens: u32,
    /// The exact knowledge block this batch was planned to send, when the plan used any.
    /// The text is frozen here so the record says *what* was selected, not merely how to
    /// re-derive it. Optional so a record that used no knowledge stays readable.
    #[serde(default)]
    pub knowledge: Option<SnapshotId>,
    /// The selection's counts, frozen beside the text. Optional for the same reason.
    #[serde(default)]
    pub knowledge_facts: Option<BatchKnowledge>,
    pub outcome: BatchOutcome,
}

impl BatchOutcome {
    /// The only way to construct a failure, so the non-empty-detail invariant belongs to the
    /// variant rather than to whichever transition happens to build it.
    fn failed(detail: impl Into<String>, output: Option<SnapshotId>) -> Result<Self> {
        let detail = detail.into();
        ensure!(
            !detail.trim().is_empty(),
            "A failed batch needs a safe, non-empty detail"
        );
        Ok(Self::Failed { detail, output })
    }
}

impl PlannedBatch {
    pub fn planned(
        index: u32,
        passage_start: u32,
        passage_end: u32,
        estimated_input_tokens: u32,
        reserved_output_tokens: u32,
    ) -> Self {
        Self {
            index,
            scope: BatchScope::source_passages(passage_start, passage_end),
            estimated_input_tokens,
            reserved_output_tokens,
            knowledge: None,
            knowledge_facts: None,
            outcome: BatchOutcome::Planned,
        }
    }

    /// Attach the frozen selection this batch will send. A batch with no selected knowledge
    /// keeps `None`, which is the one representation of "nothing".
    pub fn with_knowledge(mut self, knowledge: Option<SnapshotId>) -> Self {
        self.knowledge = knowledge;
        self
    }

    pub fn with_knowledge_facts(mut self, facts: Option<BatchKnowledge>) -> Self {
        self.knowledge_facts = facts;
        self
    }

    /// Replace the scope. The scope variant must match the operation kind; validation refuses
    /// a mismatch rather than letting a batch describe work its record cannot do.
    pub fn with_scope(mut self, scope: BatchScope) -> Self {
        self.scope = scope;
        self
    }
}

/// Safe provenance recorded with the work. Never contains endpoints, headers or secrets;
/// connection configuration stays machine-local and out of the repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelProvenance {
    pub provider: String,
    pub model: String,
}

impl ModelProvenance {
    pub fn new(provider: impl Into<String>, model: impl Into<String>) -> Result<Self> {
        let provenance = Self {
            provider: provider.into(),
            model: model.into(),
        };
        provenance.validate()?;
        Ok(provenance)
    }

    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            !self.provider.trim().is_empty() && !self.model.trim().is_empty(),
            "Model provenance needs a provider and a model"
        );
        // Provenance is committed and shared, so it carries names a reader could
        // reproduce, never the machine-local way this machine reaches a service.
        for (label, value) in [("provider", &self.provider), ("model", &self.model)] {
            ensure!(
                !value.contains("://"),
                "Model provenance must name a {label}, not an endpoint URL"
            );
            ensure!(
                value.len() <= 200 && !value.chars().any(char::is_control),
                "Model provenance {label} is not a safe name"
            );
        }
        Ok(())
    }
}

/// Identity of the algorithm that divided the work into batches, and the boundaries it
/// produced. A resume by a build that would divide the same input differently must refuse:
/// the batches are only meaningful against the partition they were planned from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Partition {
    pub algorithm: String,
    pub digest: String,
}

impl Partition {
    pub fn new(algorithm: impl Into<String>, digest: impl Into<String>) -> Result<Self> {
        let partition = Self {
            algorithm: algorithm.into(),
            digest: digest.into(),
        };
        partition.validate()?;
        Ok(partition)
    }

    fn validate(&self) -> Result<()> {
        ensure!(
            !self.algorithm.trim().is_empty() && !self.digest.trim().is_empty(),
            "An operation must record how its input was partitioned"
        );
        Ok(())
    }
}

/// Immutable evidence a translation attempt was computed against. Resume is allowed only when
/// all of it still matches, so changed context always needs an explicit new attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranslationInputs {
    pub source_manuscript: SnapshotId,
    pub chapter_source: SnapshotId,
    pub previous_source: Option<SnapshotId>,
    pub previous_accepted: Option<SnapshotId>,
    pub instructions: Option<SnapshotId>,
    pub knowledge: Option<SnapshotId>,
    /// The framing this attempt was planned under. Optional only for records written before the
    /// pair was frozen; a new plan always fills both. A resume treats `None` as a legacy wildcard
    /// for these two fields, never for any source or partition fact.
    #[serde(default)]
    pub source_language: Option<String>,
    #[serde(default)]
    pub target_language: Option<String>,
}

impl TranslationInputs {
    /// Resume comparison for translation evidence. Normalize only the legacy language pair,
    /// then use the derived equality: every other fact, including a field added later, remains
    /// structural rather than being listed by hand here.
    pub fn resume_matches(&self, current: &Self) -> bool {
        let mut normalized = self.clone();
        if normalized.source_language.is_none() {
            normalized.source_language = current.source_language.clone();
        }
        if normalized.target_language.is_none() {
            normalized.target_language = current.target_language.clone();
        }
        normalized == *current
    }
}

/// Everything a translation attempt was planned against, beyond the shared spine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranslationWork {
    pub inputs: TranslationInputs,
    pub partition: Partition,
    /// Identity of the knowledge selection rules this work was planned under. Absent when the
    /// plan used no knowledge. Optional so a field added after format 2 does not invalidate
    /// records that honestly have no selector.
    #[serde(default)]
    pub knowledge_selector: Option<String>,
    /// The cap and population the selection was drawn from, frozen with the plan. Optional for
    /// the same reason as the selector.
    #[serde(default)]
    pub knowledge_facts: Option<PlanKnowledge>,
}

/// Immutable evidence an assessment was computed against. Its own shape, not translation
/// inputs renamed: an assessment reads a captured source against a working translation, and
/// owns no "previous accepted" or "previous source" concept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssessmentInputs {
    pub source_manuscript: SnapshotId,
    pub chapter_source: SnapshotId,
    /// The working translation this assessment reads.
    pub translation: SnapshotId,
    pub instructions: Option<SnapshotId>,
    pub knowledge: Option<SnapshotId>,
    /// The framing the prompt and the report were planned under. Frozen here rather than read
    /// from the manifest at report time: a language edit after planning must refuse a resume, and
    /// a report must name the languages its findings were actually produced under. Staleness
    /// deliberately stays about text (D5), so these are work identity, not staleness facts.
    pub source_language: String,
    pub target_language: String,
    pub review_language: String,
}

/// Everything an assessment attempt was planned against, beyond the shared spine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssessmentWork {
    pub inputs: AssessmentInputs,
    pub partition: Partition,
    /// Identity of the knowledge selection rules used, when knowledge was selected.
    #[serde(default)]
    pub knowledge_selector: Option<String>,
}

/// Immutable evidence a knowledge revision was computed against. The revision is being
/// consolidated against the accepted chapter and whatever AI proposal informed it, not against
/// today's working text; the current working text may have moved on without invalidating the
/// lesson. The knowledge snapshot and revision are both present exactly when a file existed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeRevisionInputs {
    pub source_manuscript: SnapshotId,
    pub chapter_source: SnapshotId,
    /// The acceptance whose editorial result is being learned from.
    pub acceptance: Uuid,
    pub accepted: SnapshotId,
    /// The AI proposal the editor began from, when one was retained.
    pub proposal: Option<SnapshotId>,
    pub instructions: Option<SnapshotId>,
    pub knowledge: Option<SnapshotId>,
    pub knowledge_revision: Option<Uuid>,
    pub source_language: String,
    pub target_language: String,
    pub review_language: String,
}

/// Everything a knowledge revision attempt was planned against, beyond the shared spine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeRevisionWork {
    pub inputs: KnowledgeRevisionInputs,
    pub partition: Partition,
}

impl TranslationWork {
    fn validate(&self) -> Result<()> {
        self.partition.validate()?;
        ensure!(
            self.inputs.source_language.is_some() == self.inputs.target_language.is_some(),
            "Translation languages are frozen as a pair: both or neither"
        );
        for (label, language) in [
            ("source", &self.inputs.source_language),
            ("target", &self.inputs.target_language),
        ] {
            if let Some(language) = language {
                LanguageTag::parse(language)
                    .map_err(|error| anyhow::anyhow!("Translation {label} language: {error}"))?;
            }
        }
        ensure_selector_explains_knowledge(
            self.inputs.knowledge.is_some(),
            &self.knowledge_selector,
        )
    }
}

impl AssessmentWork {
    fn validate(&self) -> Result<()> {
        self.partition.validate()?;
        for (label, language) in [
            ("source", &self.inputs.source_language),
            ("target", &self.inputs.target_language),
            ("review", &self.inputs.review_language),
        ] {
            LanguageTag::parse(language)
                .map_err(|error| anyhow::anyhow!("Assessment {label} language: {error}"))?;
        }
        ensure_selector_explains_knowledge(
            self.inputs.knowledge.is_some(),
            &self.knowledge_selector,
        )
    }
}

impl KnowledgeRevisionWork {
    fn validate(&self) -> Result<()> {
        self.partition.validate()?;
        ensure!(
            !self.inputs.acceptance.is_nil(),
            "A knowledge revision needs a real acceptance"
        );
        ensure!(
            self.inputs.knowledge_revision.is_some() == self.inputs.knowledge.is_some(),
            "A knowledge revision names both its knowledge snapshot and revision, or neither"
        );
        for (label, language) in [
            ("source", &self.inputs.source_language),
            ("target", &self.inputs.target_language),
            ("review", &self.inputs.review_language),
        ] {
            LanguageTag::parse(language)
                .map_err(|error| anyhow::anyhow!("Knowledge revision {label} language: {error}"))?;
        }
        Ok(())
    }
}

/// Immutable evidence a narrow source update was computed against. The covered source is
/// what the current translation is accepted against; the observed source is the new
/// explicit observation. The current working text is essential because the update must
/// preserve newer manual edits rather than resetting to the accepted baseline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceUpdateInputs {
    /// The observed full manuscript, for lineage and evidence.
    pub observed_manuscript: SnapshotId,
    pub covered_source: SnapshotId,
    pub observed_source: SnapshotId,
    pub previous_accepted: Option<SnapshotId>,
    /// The current working translation the proposal must edit, not replace wholesale.
    pub working: SnapshotId,
    pub instructions: Option<SnapshotId>,
    pub knowledge: Option<SnapshotId>,
    pub source_language: String,
    pub target_language: String,
    pub review_language: String,
    /// Identity of the exact source-change set this update was planned against.
    pub change_algorithm: String,
    pub change_digest: Sha256Digest,
    pub change_count: u32,
}

impl SourceUpdateInputs {
    /// Construct the evidence from the exact change set, so the algorithm, digest and
    /// count cannot be invented independently of the changes the plan will send.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        observed_manuscript: SnapshotId,
        covered_source: SnapshotId,
        observed_source: SnapshotId,
        previous_accepted: Option<SnapshotId>,
        working: SnapshotId,
        instructions: Option<SnapshotId>,
        knowledge: Option<SnapshotId>,
        source_language: impl Into<String>,
        target_language: impl Into<String>,
        review_language: impl Into<String>,
        changes: &SourceChangeSet,
    ) -> Result<Self> {
        changes.validate()?;
        let inputs = Self {
            observed_manuscript,
            covered_source,
            observed_source,
            previous_accepted,
            working,
            instructions,
            knowledge,
            source_language: source_language.into(),
            target_language: target_language.into(),
            review_language: review_language.into(),
            change_algorithm: changes.algorithm.clone(),
            change_digest: changes.digest.clone(),
            change_count: u32::try_from(changes.changes.len())
                .map_err(|_| anyhow::anyhow!("Too many source changes for one update"))?,
        };
        inputs.validate()?;
        Ok(inputs)
    }

    /// Compare the frozen change evidence against a freshly recomputed change set. A parsed
    /// digest is shape-valid, not self-verifying; resume callers must re-run the diff engine
    /// and call this rather than trusting the stored digest.
    pub fn change_evidence_matches(&self, changes: &SourceChangeSet) -> bool {
        self.change_algorithm == changes.algorithm
            && self.change_digest == changes.digest
            && usize::try_from(self.change_count).is_ok_and(|count| count == changes.changes.len())
    }

    fn validate(&self) -> Result<()> {
        ensure!(
            self.covered_source != self.observed_source,
            "A source update needs an observed source that differs from the covered source"
        );
        ensure!(
            self.change_count > 0,
            "A source update needs at least one source change"
        );
        ensure!(
            !self.change_algorithm.trim().is_empty(),
            "A source update must name its change algorithm"
        );
        for (label, language) in [
            ("source", &self.source_language),
            ("target", &self.target_language),
            ("review", &self.review_language),
        ] {
            LanguageTag::parse(language)
                .map_err(|error| anyhow::anyhow!("Source update {label} language: {error}"))?;
        }
        Ok(())
    }
}

/// Everything a source-update attempt was planned against, beyond the shared spine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceUpdateWork {
    pub inputs: SourceUpdateInputs,
    pub partition: Partition,
    /// Identity of the knowledge selection rules used, when knowledge was selected.
    #[serde(default)]
    pub knowledge_selector: Option<String>,
    /// The cap and population the selection was drawn from, frozen with the plan.
    #[serde(default)]
    pub knowledge_facts: Option<PlanKnowledge>,
}

impl SourceUpdateWork {
    fn validate(&self) -> Result<()> {
        self.partition.validate()?;
        self.inputs.validate()?;
        ensure_selector_explains_knowledge(
            self.inputs.knowledge.is_some(),
            &self.knowledge_selector,
        )
    }
}

/// Shared spine invariant: a record carries a knowledge selector exactly when it used
/// knowledge. A record that cannot explain how its frozen knowledge was chosen is wrong for
/// every kind, not just assessment.
fn ensure_selector_explains_knowledge(
    has_knowledge: bool,
    selector: &Option<String>,
) -> Result<()> {
    ensure!(
        has_knowledge == selector.is_some(),
        "A record must carry a knowledge selector exactly when it used knowledge"
    );
    Ok(())
}

/// The kind-specific evidence an operation names. New kinds are added as variants beside their
/// own evidence, so a kind can never be read with another kind's fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OperationWork {
    TranslateChapter(TranslationWork),
    AssessChapter(AssessmentWork),
    ReviseKnowledge(KnowledgeRevisionWork),
    SourceUpdate(SourceUpdateWork),
}

impl OperationWork {
    pub fn kind(&self) -> OperationKind {
        match self {
            Self::TranslateChapter(_) => OperationKind::TranslateChapter,
            Self::AssessChapter(_) => OperationKind::AssessChapter,
            Self::ReviseKnowledge(_) => OperationKind::ReviseKnowledge,
            Self::SourceUpdate(_) => OperationKind::SourceUpdate,
        }
    }

    fn validate(&self) -> Result<()> {
        match self {
            Self::TranslateChapter(work) => work.validate(),
            Self::AssessChapter(work) => work.validate(),
            Self::ReviseKnowledge(work) => work.validate(),
            Self::SourceUpdate(work) => work.validate(),
        }
    }
}

/// Durable form of the model budget a plan was made against. Deliberately its own shape so
/// the portable format never depends on an engine type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationBudget {
    pub context_window: u32,
    pub reserved_output: u32,
    pub safety_headroom: u32,
    pub protocol_overhead: u32,
    /// The reasoning allowance this plan was made under. Recorded because the effort decides how
    /// much of the reservation survives to become an answer: resuming under a different effort
    /// would silently under-reserve. Version 1 records did not carry it and default to `None`.
    #[serde(default)]
    pub reasoning_effort: ReasoningEffort,
}

impl OperationBudget {
    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            self.context_window
                > self
                    .reserved_output
                    .saturating_add(self.safety_headroom)
                    .saturating_add(self.protocol_overhead),
            "Operation budget window cannot hold its reservations"
        );
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChapterOperation {
    pub format_version: u32,
    pub id: OperationId,
    pub edition_id: EditionId,
    pub chapter: ChapterId,
    /// 1 for the first attempt; every explicit regeneration increments it.
    pub attempt: u32,
    /// The attempt this one regenerates, retained rather than replaced.
    pub supersedes: Option<OperationId>,
    /// Durability identity of this record, rotated on every persisted transition.
    pub revision: Uuid,
    pub model: ModelProvenance,
    pub budget: OperationBudget,
    pub status: OperationStatus,
    /// Estimator label active when the plan was made. Persisted token numbers are
    /// plan-time snapshots and are not comparable across estimator revisions.
    pub estimator: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Batches the user explicitly accepted as possibly billed despite an unknown
    /// outcome. Empty until a human acknowledges one.
    pub acknowledged_unknown: Vec<u32>,
    pub batches: Vec<PlannedBatch>,
    /// The kind of work and the evidence it was planned against. The kind is carried by this
    /// value rather than beside it, so a record cannot name one kind while holding another
    /// kind's inputs.
    pub work: OperationWork,
}

/// Everything the plan step must supply to create a durable translation attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslationPlan {
    pub edition_id: EditionId,
    pub chapter: ChapterId,
    pub attempt: u32,
    pub supersedes: Option<OperationId>,
    pub model: ModelProvenance,
    pub budget: OperationBudget,
    pub inputs: TranslationInputs,
    pub batches: Vec<PlannedBatch>,
    pub estimator: String,
    pub partition: Partition,
    /// Identity of the selection rules this attempt was planned under; `None` when it used no
    /// knowledge. A resume by a build with a different selector refuses.
    pub knowledge_selector: Option<String>,
    /// The cap and population the selection was drawn from; `None` when it used no knowledge.
    pub knowledge_facts: Option<PlanKnowledge>,
}

/// Everything the plan step must supply to create a durable assessment attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssessmentPlan {
    pub edition_id: EditionId,
    pub chapter: ChapterId,
    pub attempt: u32,
    pub supersedes: Option<OperationId>,
    pub model: ModelProvenance,
    pub budget: OperationBudget,
    pub inputs: AssessmentInputs,
    pub batches: Vec<PlannedBatch>,
    pub estimator: String,
    pub partition: Partition,
    pub knowledge_selector: Option<String>,
}

/// Everything the plan step must supply to create a durable knowledge-revision attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeRevisionPlan {
    pub edition_id: EditionId,
    pub chapter: ChapterId,
    pub attempt: u32,
    pub supersedes: Option<OperationId>,
    pub model: ModelProvenance,
    pub budget: OperationBudget,
    pub inputs: KnowledgeRevisionInputs,
    pub batches: Vec<PlannedBatch>,
    pub estimator: String,
    pub partition: Partition,
}

/// Everything the plan step must supply to create a durable narrow source-update attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceUpdatePlan {
    pub edition_id: EditionId,
    pub chapter: ChapterId,
    pub attempt: u32,
    pub supersedes: Option<OperationId>,
    pub model: ModelProvenance,
    pub budget: OperationBudget,
    pub inputs: SourceUpdateInputs,
    pub batches: Vec<PlannedBatch>,
    pub estimator: String,
    pub partition: Partition,
    pub knowledge_selector: Option<String>,
    pub knowledge_facts: Option<PlanKnowledge>,
}

impl ChapterOperation {
    /// Create a durable translation attempt. The only constructor for this kind, so a record
    /// cannot be built with another kind's evidence.
    pub fn translate(plan: TranslationPlan, at: DateTime<Utc>) -> Result<Self> {
        let operation = Self {
            format_version: CHAPTER_OPERATION_FORMAT_VERSION,
            id: OperationId::new(),
            edition_id: plan.edition_id,
            chapter: plan.chapter,
            attempt: plan.attempt,
            supersedes: plan.supersedes,
            revision: Uuid::new_v4(),
            model: plan.model,
            budget: plan.budget,
            status: OperationStatus::Planned,
            estimator: plan.estimator,
            created_at: at,
            updated_at: at,
            acknowledged_unknown: Vec::new(),
            batches: plan.batches,
            work: OperationWork::TranslateChapter(TranslationWork {
                inputs: plan.inputs,
                partition: plan.partition,
                knowledge_selector: plan.knowledge_selector,
                knowledge_facts: plan.knowledge_facts,
            }),
        };
        operation.validate()?;
        Ok(operation)
    }

    /// Create a durable assessment attempt. The only constructor for this kind, so an
    /// assessment cannot be built out of translation evidence.
    pub fn assess(plan: AssessmentPlan, at: DateTime<Utc>) -> Result<Self> {
        let operation = Self {
            format_version: CHAPTER_OPERATION_FORMAT_VERSION,
            id: OperationId::new(),
            edition_id: plan.edition_id,
            chapter: plan.chapter,
            attempt: plan.attempt,
            supersedes: plan.supersedes,
            revision: Uuid::new_v4(),
            model: plan.model,
            budget: plan.budget,
            status: OperationStatus::Planned,
            estimator: plan.estimator,
            created_at: at,
            updated_at: at,
            acknowledged_unknown: Vec::new(),
            batches: plan.batches,
            work: OperationWork::AssessChapter(AssessmentWork {
                inputs: plan.inputs,
                partition: plan.partition,
                knowledge_selector: plan.knowledge_selector,
            }),
        };
        operation.validate()?;
        Ok(operation)
    }

    /// Create a durable knowledge-revision attempt. The only constructor for this kind, so a
    /// proposal cannot be built out of another kind's evidence.
    pub fn revise_knowledge(plan: KnowledgeRevisionPlan, at: DateTime<Utc>) -> Result<Self> {
        let operation = Self {
            format_version: CHAPTER_OPERATION_FORMAT_VERSION,
            id: OperationId::new(),
            edition_id: plan.edition_id,
            chapter: plan.chapter,
            attempt: plan.attempt,
            supersedes: plan.supersedes,
            revision: Uuid::new_v4(),
            model: plan.model,
            budget: plan.budget,
            status: OperationStatus::Planned,
            estimator: plan.estimator,
            created_at: at,
            updated_at: at,
            acknowledged_unknown: Vec::new(),
            batches: plan.batches,
            work: OperationWork::ReviseKnowledge(KnowledgeRevisionWork {
                inputs: plan.inputs,
                partition: plan.partition,
            }),
        };
        operation.validate()?;
        Ok(operation)
    }

    /// Create a durable narrow source-update attempt. The only constructor for this kind,
    /// so a proposal cannot be built out of another kind's evidence.
    pub fn update_source(plan: SourceUpdatePlan, at: DateTime<Utc>) -> Result<Self> {
        let operation = Self {
            format_version: CHAPTER_OPERATION_FORMAT_VERSION,
            id: OperationId::new(),
            edition_id: plan.edition_id,
            chapter: plan.chapter,
            attempt: plan.attempt,
            supersedes: plan.supersedes,
            revision: Uuid::new_v4(),
            model: plan.model,
            budget: plan.budget,
            status: OperationStatus::Planned,
            estimator: plan.estimator,
            created_at: at,
            updated_at: at,
            acknowledged_unknown: Vec::new(),
            batches: plan.batches,
            work: OperationWork::SourceUpdate(SourceUpdateWork {
                inputs: plan.inputs,
                partition: plan.partition,
                knowledge_selector: plan.knowledge_selector,
                knowledge_facts: plan.knowledge_facts,
            }),
        };
        operation.validate()?;
        Ok(operation)
    }

    pub fn kind(&self) -> OperationKind {
        self.work.kind()
    }

    /// The translation evidence, or an error when this record is another kind. Callers that
    /// need translation-specific facts ask rather than assume.
    pub fn translation(&self) -> Result<&TranslationWork> {
        match &self.work {
            OperationWork::TranslateChapter(work) => Ok(work),
            OperationWork::AssessChapter(_)
            | OperationWork::ReviseKnowledge(_)
            | OperationWork::SourceUpdate(_) => {
                anyhow::bail!("This operation is not a translation")
            }
        }
    }

    /// The assessment evidence, or an error when this record is another kind.
    pub fn assessment(&self) -> Result<&AssessmentWork> {
        match &self.work {
            OperationWork::AssessChapter(work) => Ok(work),
            OperationWork::TranslateChapter(_)
            | OperationWork::ReviseKnowledge(_)
            | OperationWork::SourceUpdate(_) => {
                anyhow::bail!("This operation is not an assessment")
            }
        }
    }

    /// The knowledge-revision evidence, or an error when this record is another kind.
    pub fn knowledge_revision(&self) -> Result<&KnowledgeRevisionWork> {
        match &self.work {
            OperationWork::ReviseKnowledge(work) => Ok(work),
            OperationWork::TranslateChapter(_)
            | OperationWork::AssessChapter(_)
            | OperationWork::SourceUpdate(_) => {
                anyhow::bail!("This operation is a knowledge revision, not the requested kind")
            }
        }
    }

    /// The source-update evidence, or an error when this record is another kind.
    pub fn source_update(&self) -> Result<&SourceUpdateWork> {
        match &self.work {
            OperationWork::SourceUpdate(work) => Ok(work),
            OperationWork::TranslateChapter(_)
            | OperationWork::AssessChapter(_)
            | OperationWork::ReviseKnowledge(_) => {
                anyhow::bail!("This operation is not a source update")
            }
        }
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.format_version == CHAPTER_OPERATION_FORMAT_VERSION,
            "Unsupported chapter operation format {}; this build understands {}",
            self.format_version,
            CHAPTER_OPERATION_FORMAT_VERSION
        );
        ensure!(!self.id.is_nil(), "Operation identity must not be nil");
        ensure!(!self.chapter.is_nil(), "Operation chapter must not be nil");
        ensure!(self.attempt >= 1, "Operation attempts start at one");
        ensure!(
            self.supersedes != Some(self.id),
            "An operation cannot supersede itself"
        );
        ensure!(
            !self.revision.is_nil(),
            "Operation revision must not be nil"
        );
        ensure!(
            !self.estimator.trim().is_empty(),
            "An operation must record the estimator its token numbers came from"
        );
        self.work.validate()?;
        self.model.validate()?;
        self.budget.validate()?;
        ensure!(
            !self.batches.is_empty(),
            "An operation needs at least one batch"
        );
        for (position, batch) in self.batches.iter().enumerate() {
            ensure!(
                batch.index as usize == position,
                "Batch indexes must be contiguous from zero"
            );
            batch.scope.validate()?;
            // The scope names the kind's own geometry. A translation batch that claimed to
            // cover both sides, or an assessment batch that claimed only the source, would
            // describe work the record cannot do.
            let scope_matches_kind = matches!(
                (self.kind(), &batch.scope),
                (
                    OperationKind::TranslateChapter,
                    BatchScope::SourcePassages { .. }
                ) | (
                    OperationKind::AssessChapter,
                    BatchScope::PairedPassages { .. }
                ) | (
                    OperationKind::ReviseKnowledge,
                    BatchScope::PairedPassages { .. }
                ) | (
                    OperationKind::SourceUpdate,
                    BatchScope::ChangeClusters { .. }
                )
            );
            ensure!(
                scope_matches_kind,
                "Batch {} scope does not match the operation kind",
                batch.index
            );
            ensure!(
                batch.estimated_input_tokens > 0 && batch.reserved_output_tokens > 0,
                "Batch {} needs a positive token budget",
                batch.index
            );
        }
        if let OperationWork::SourceUpdate(work) = &self.work {
            let mut next = 0;
            for batch in &self.batches {
                let Some((start, end)) = batch.scope.as_change_clusters() else {
                    anyhow::bail!("A source-update batch must cover change clusters");
                };
                ensure!(
                    start == next,
                    "Source-update batches must cover every change once, in order"
                );
                next = end;
            }
            ensure!(
                next == work.inputs.change_count,
                "Source-update batches must cover the planned change count"
            );
        }
        for index in &self.acknowledged_unknown {
            ensure!(
                (*index as usize) < self.batches.len(),
                "Acknowledged batch index {index} does not exist"
            );
        }
        Ok(())
    }

    pub fn batch(&self, index: u32) -> Result<&PlannedBatch> {
        ensure!(
            (index as usize) < self.batches.len(),
            "Batch {index} does not exist"
        );
        Ok(&self.batches[index as usize])
    }

    fn batch_mut(&mut self, index: u32) -> Result<&mut PlannedBatch> {
        ensure!(
            (index as usize) < self.batches.len(),
            "Batch {index} does not exist"
        );
        Ok(&mut self.batches[index as usize])
    }

    fn touch(&mut self, at: DateTime<Utc>) {
        self.revision = Uuid::new_v4();
        self.updated_at = at;
    }

    pub fn mark_running(&mut self, at: DateTime<Utc>) -> Result<()> {
        ensure!(
            self.status == OperationStatus::Planned,
            "Only a planned operation can start running"
        );
        self.status = OperationStatus::Running;
        self.touch(at);
        Ok(())
    }

    /// Record the intent to dispatch *before* the request leaves. The caller persists
    /// this transition first, so a crash afterwards is recoverable as an unknown
    /// outcome instead of a silent retry.
    pub fn dispatch(
        &mut self,
        index: u32,
        request_digest: impl Into<String>,
        at: DateTime<Utc>,
    ) -> Result<()> {
        ensure!(
            self.status != OperationStatus::CancelRequested,
            "Cancellation was requested; no new batch may be dispatched"
        );
        ensure!(
            matches!(
                self.status,
                OperationStatus::Planned | OperationStatus::Running
            ),
            "Operation {index} is not dispatchable in state {:?}",
            self.status
        );
        let request_digest = request_digest.into();
        ensure!(
            !request_digest.trim().is_empty(),
            "A dispatch marker needs a request digest"
        );
        let batch = self.batch_mut(index)?;
        ensure!(
            batch.outcome == BatchOutcome::Planned,
            "Only a planned batch may be dispatched"
        );
        batch.outcome = BatchOutcome::Dispatched {
            started_at: at,
            request_digest,
        };
        self.status = OperationStatus::Running;
        self.touch(at);
        Ok(())
    }

    pub fn complete_batch(
        &mut self,
        index: u32,
        output: SnapshotId,
        usage: Option<TokenUsage>,
        at: DateTime<Utc>,
    ) -> Result<()> {
        let batch = self.batch_mut(index)?;
        ensure!(
            matches!(batch.outcome, BatchOutcome::Dispatched { .. }),
            "Only a dispatched batch can complete"
        );
        batch.outcome = BatchOutcome::Completed { output, usage };
        self.status = OperationStatus::Running;
        self.touch(at);
        Ok(())
    }

    pub fn fail_batch(
        &mut self,
        index: u32,
        detail: impl Into<String>,
        at: DateTime<Utc>,
    ) -> Result<()> {
        let failure = BatchOutcome::failed(detail, None)?;
        let batch = self.batch_mut(index)?;
        ensure!(
            matches!(
                batch.outcome,
                BatchOutcome::Dispatched { .. } | BatchOutcome::Planned
            ),
            "Only an unfinished batch can fail"
        );
        batch.outcome = failure;
        self.status = OperationStatus::Incomplete;
        self.touch(at);
        Ok(())
    }

    /// Recovered after a crash: the request may already have been executed and billed.
    pub fn recover_unknown(&mut self, index: u32, at: DateTime<Utc>) -> Result<()> {
        let batch = self.batch_mut(index)?;
        let BatchOutcome::Dispatched {
            started_at,
            request_digest,
        } = batch.outcome.clone()
        else {
            return Ok(());
        };
        batch.outcome = BatchOutcome::OutcomeUnknown {
            started_at,
            request_digest,
        };
        self.status = OperationStatus::Incomplete;
        self.touch(at);
        Ok(())
    }

    /// A structurally rejected response: retained as evidence, blocking completion, and
    /// retryable only by explicit request.
    pub fn reject_batch(
        &mut self,
        index: u32,
        output: SnapshotId,
        detail: impl Into<String>,
        at: DateTime<Utc>,
    ) -> Result<()> {
        let failure = BatchOutcome::failed(detail, Some(output))?;
        let batch = self.batch_mut(index)?;
        ensure!(
            matches!(batch.outcome, BatchOutcome::Dispatched { .. }),
            "Only a dispatched batch can be rejected"
        );
        batch.outcome = failure;
        self.status = OperationStatus::Incomplete;
        self.touch(at);
        Ok(())
    }

    pub fn request_cancel(&mut self, at: DateTime<Utc>) -> Result<()> {
        ensure!(
            matches!(
                self.status,
                OperationStatus::Planned | OperationStatus::Running | OperationStatus::Incomplete
            ),
            "This operation cannot be cancelled in state {:?}",
            self.status
        );
        self.status = OperationStatus::CancelRequested;
        self.touch(at);
        Ok(())
    }

    /// A human accepted that this batch may already have run and been billed.
    pub fn acknowledge_unknown(&mut self, index: u32, at: DateTime<Utc>) -> Result<()> {
        let batch = self.batch(index)?;
        ensure!(
            matches!(batch.outcome, BatchOutcome::OutcomeUnknown { .. }),
            "Only an unknown outcome needs acknowledgement"
        );
        if !self.acknowledged_unknown.contains(&index) {
            self.acknowledged_unknown.push(index);
        }
        self.touch(at);
        Ok(())
    }

    pub fn retry_allowed(&self, index: u32) -> bool {
        match self.batch(index).map(|batch| &batch.outcome) {
            Ok(BatchOutcome::Failed { .. }) => true,
            Ok(BatchOutcome::OutcomeUnknown { .. }) => self.acknowledged_unknown.contains(&index),
            _ => false,
        }
    }

    /// Make an unfinished batch planned again. Never implicit: a failed batch needs an
    /// explicit retry, and an unknown outcome needs an explicit acknowledgement first.
    pub fn reset_for_retry(&mut self, index: u32, at: DateTime<Utc>) -> Result<()> {
        ensure!(
            self.retry_allowed(index),
            "Batch {index} cannot be retried without explicit acknowledgement"
        );
        self.batch_mut(index)?.outcome = BatchOutcome::Planned;
        self.acknowledged_unknown.retain(|value| *value != index);
        self.status = OperationStatus::Planned;
        self.touch(at);
        Ok(())
    }

    /// Stop the operation and derive its durable outcome from the batches it holds.
    pub fn settle(&mut self, at: DateTime<Utc>) -> Result<()> {
        ensure!(
            self.status != OperationStatus::Superseded,
            "A superseded operation cannot be settled"
        );
        let complete = self
            .batches
            .iter()
            .all(|batch| matches!(batch.outcome, BatchOutcome::Completed { .. }));
        self.status = if complete {
            OperationStatus::Completed
        } else {
            OperationStatus::Incomplete
        };
        self.touch(at);
        Ok(())
    }

    /// Aggregate policy: what may supersede what. Single expression, so a caller cannot
    /// invent a second opinion about whether regeneration is allowed.
    pub fn ensure_regenerable(&self) -> Result<()> {
        ensure!(
            self.status != OperationStatus::Superseded,
            "This attempt has already been superseded; regenerate the current attempt instead"
        );
        let unknown = self.unacknowledged_unknown();
        ensure!(
            unknown.is_empty(),
            "Batches {unknown:?} have an unknown outcome and may already have run and been              billed. Acknowledge them before regenerating; regeneration is not a way around              that acknowledgement"
        );
        Ok(())
    }

    /// The attempt number a regeneration of this operation would take.
    pub fn regeneration_attempt(&self) -> Result<u32> {
        self.ensure_regenerable()?;
        self.attempt
            .checked_add(1)
            .ok_or_else(|| anyhow::anyhow!("Operation attempt number is exhausted"))
    }

    /// Cross-record rule: a regeneration must stay inside one chapter's history. Takes the
    /// prior record explicitly because `&self` alone cannot see it.
    pub fn ensure_supersedes(successor: &Self, prior: &Self) -> Result<()> {
        ensure!(
            successor.supersedes == Some(prior.id),
            "A successor must name the attempt it supersedes"
        );
        // A chain is chapter history of one kind. Assessment cannot supersede a translation
        // attempt, even if the ids and attempts line up: the retained history would then
        // describe two different jobs as one lineage.
        ensure!(
            successor.kind() == prior.kind(),
            "A successor must be the same kind of work as the attempt it supersedes"
        );
        ensure!(
            successor.edition_id == prior.edition_id && successor.chapter == prior.chapter,
            "A regeneration must stay within the same edition and chapter as the attempt it              supersedes"
        );
        ensure!(
            successor.attempt > prior.attempt,
            "A successor must carry a later attempt number than the attempt it supersedes"
        );
        Ok(())
    }

    /// Cross-record rule: at most one successor per attempt, live or already superseded.
    ///
    /// Filtering to live successors looked lenient but was a fork: after a crash the parent
    /// stays live, and once the child was itself superseded the parent became regenerable
    /// again, producing a second child with the same attempt number. Any successor therefore
    /// blocks, and the refusal names the current tip of the chain.
    pub fn ensure_no_successor(operations: &[Self], prior: OperationId) -> Result<()> {
        if operations
            .iter()
            .any(|operation| operation.supersedes == Some(prior))
        {
            let advice = match Self::live_tip(operations, prior) {
                Some(tip) => format!("regenerate attempt {} ({}) instead", tip.attempt, tip.id),
                None => "there is no live tip to continue from".to_string(),
            };
            anyhow::bail!(
                "This attempt already has a successor; {advice} rather than superseding this \
                 attempt twice"
            );
        }
        Ok(())
    }

    /// Follow successor links from `prior` to the newest attempt that is still in play.
    pub fn live_tip(operations: &[Self], prior: OperationId) -> Option<&Self> {
        let mut current = prior;
        loop {
            let next = operations
                .iter()
                .filter(|operation| operation.supersedes == Some(current))
                .max_by_key(|operation| operation.attempt);
            match next {
                // A terminal attempt that is itself superseded is not a tip to continue from.
                None => {
                    return operations
                        .iter()
                        .find(|operation| operation.id == current)
                        .filter(|operation| operation.status != OperationStatus::Superseded);
                }
                Some(next) if next.status == OperationStatus::Superseded => {
                    // The chain moved past this child; keep walking from it.
                    current = next.id;
                }
                Some(next) => return Some(next),
            }
        }
    }

    /// Complete a supersede whose status write was lost to a crash. The successor already
    /// exists, so the parent is superseded in fact; this only makes the record say so.
    /// Deliberately not gated by the acknowledgement rule: it sends nothing.
    pub fn reconcile_supersession(&mut self, successor: &Self, at: DateTime<Utc>) -> Result<()> {
        ensure!(
            successor.supersedes == Some(self.id),
            "Only this attempt's own successor can reconcile its supersession"
        );
        ensure!(
            self.status != OperationStatus::Superseded,
            "This attempt is already superseded"
        );
        self.status = OperationStatus::Superseded;
        self.touch(at);
        Ok(())
    }

    /// Retain this attempt by identity and mark it superseded. The record and all of its
    /// outputs stay on disk: history is superseded, never rewritten.
    pub fn supersede(&mut self, at: DateTime<Utc>) -> Result<()> {
        self.ensure_regenerable()?;
        self.status = OperationStatus::Superseded;
        self.touch(at);
        Ok(())
    }

    /// Resume is honest only against exactly the evidence the plan was made from. The
    /// comparison covers the whole work — inputs *and* partition — because a resume that
    /// sends the same text divided differently is a different request. It lives here, over
    /// the kind-exhaustive pair, so a new kind must write this rule once rather than each
    /// manager comparing half of it.
    pub fn resume_verdict(&self, work: &OperationWork) -> ResumeVerdict {
        match (&self.work, work) {
            (
                OperationWork::TranslateChapter(planned),
                OperationWork::TranslateChapter(current),
            ) => same_work(
                planned.inputs.resume_matches(&current.inputs),
                planned.knowledge_selector == current.knowledge_selector,
                planned.partition == current.partition,
            ),
            (OperationWork::AssessChapter(planned), OperationWork::AssessChapter(current)) => {
                same_work(
                    planned.inputs == current.inputs,
                    planned.knowledge_selector == current.knowledge_selector,
                    planned.partition == current.partition,
                )
            }
            (OperationWork::ReviseKnowledge(planned), OperationWork::ReviseKnowledge(current)) => {
                same_work_without_selector(
                    planned.inputs == current.inputs,
                    planned.partition == current.partition,
                )
            }
            (OperationWork::SourceUpdate(planned), OperationWork::SourceUpdate(current)) => {
                same_work(
                    planned.inputs == current.inputs,
                    planned.knowledge_selector == current.knowledge_selector,
                    planned.partition == current.partition,
                )
            }
            // A different kind is never the same work, whatever its fields say. The cross-kind
            // pairs stay explicit rather than wildcarded: a fourth kind will leave a pair
            // uncovered, so the compiler forces its rule instead of silently refusing forever.
            (OperationWork::TranslateChapter(_), OperationWork::AssessChapter(_))
            | (OperationWork::AssessChapter(_), OperationWork::TranslateChapter(_))
            | (OperationWork::TranslateChapter(_), OperationWork::ReviseKnowledge(_))
            | (OperationWork::ReviseKnowledge(_), OperationWork::TranslateChapter(_))
            | (OperationWork::AssessChapter(_), OperationWork::ReviseKnowledge(_))
            | (OperationWork::ReviseKnowledge(_), OperationWork::AssessChapter(_))
            | (OperationWork::SourceUpdate(_), OperationWork::TranslateChapter(_))
            | (OperationWork::SourceUpdate(_), OperationWork::AssessChapter(_))
            | (OperationWork::SourceUpdate(_), OperationWork::ReviseKnowledge(_))
            | (OperationWork::TranslateChapter(_), OperationWork::SourceUpdate(_))
            | (OperationWork::AssessChapter(_), OperationWork::SourceUpdate(_))
            | (OperationWork::ReviseKnowledge(_), OperationWork::SourceUpdate(_)) => {
                ResumeVerdict::EvidenceChanged
            }
        }
    }

    /// Batches whose outcome is unknown and which a human has not yet acknowledged. This is
    /// the single expression of the acknowledgement rule; callers consume it.
    pub fn unacknowledged_unknown(&self) -> Vec<u32> {
        self.batches
            .iter()
            .filter(|batch| matches!(batch.outcome, BatchOutcome::OutcomeUnknown { .. }))
            .filter(|batch| !self.acknowledged_unknown.contains(&batch.index))
            .map(|batch| batch.index)
            .collect()
    }

    /// Whether a resume would return this batch to `Planned` before dispatching it.
    pub fn needs_reset(&self, index: u32) -> bool {
        self.batch(index)
            .map(|batch| batch.outcome != BatchOutcome::Planned && self.retry_allowed(index))
            .unwrap_or(false)
    }

    /// Batches that a resume would actually dispatch: never a completed one, and never an
    /// unknown outcome without explicit acknowledgement.
    pub fn resumable_batches(&self) -> Vec<u32> {
        self.batches
            .iter()
            .filter(|batch| {
                matches!(batch.outcome, BatchOutcome::Planned) || self.retry_allowed(batch.index)
            })
            .map(|batch| batch.index)
            .collect()
    }

    pub fn completed_outputs(&self) -> Vec<(u32, SnapshotId)> {
        self.batches
            .iter()
            .filter_map(|batch| match &batch.outcome {
                BatchOutcome::Completed { output, .. } => Some((batch.index, output.clone())),
                _ => None,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(tag: u8) -> TranslationInputs {
        TranslationInputs {
            source_manuscript: SnapshotId::for_text(&format!("manuscript {tag}")),
            chapter_source: SnapshotId::for_text(&format!("chapter {tag}")),
            previous_source: None,
            previous_accepted: None,
            instructions: None,
            knowledge: None,
            source_language: Some("ro".into()),
            target_language: Some("en".into()),
        }
    }

    fn budget() -> OperationBudget {
        OperationBudget {
            context_window: 8192,
            reserved_output: 400,
            safety_headroom: 200,
            protocol_overhead: 50,
            reasoning_effort: ReasoningEffort::None,
        }
    }

    fn plan_of(batches: Vec<PlannedBatch>, inputs: TranslationInputs) -> Result<ChapterOperation> {
        ChapterOperation::translate(
            TranslationPlan {
                edition_id: EditionId::new(),
                chapter: ChapterId::new(),
                attempt: 1,
                supersedes: None,
                model: ModelProvenance::new("openrouter", "example/model").unwrap(),
                budget: budget(),
                inputs,
                batches,
                estimator: "test-estimator".into(),
                partition: Partition::new("blank_line_paragraphs/v1", "sha256:test").unwrap(),
                knowledge_selector: None,
                knowledge_facts: None,
            },
            Utc::now(),
        )
    }

    fn translation_plan_with(
        inputs: TranslationInputs,
        knowledge_selector: Option<String>,
    ) -> Result<ChapterOperation> {
        ChapterOperation::translate(
            TranslationPlan {
                edition_id: EditionId::new(),
                chapter: ChapterId::new(),
                attempt: 1,
                supersedes: None,
                model: ModelProvenance::new("openrouter", "example/model").unwrap(),
                budget: budget(),
                inputs,
                batches: vec![PlannedBatch::planned(0, 0, 1, 100, 200)],
                estimator: "test-estimator".into(),
                partition: Partition::new("blank_line_paragraphs/v1", "sha256:test").unwrap(),
                knowledge_selector,
                knowledge_facts: None,
            },
            Utc::now(),
        )
    }

    fn operation() -> ChapterOperation {
        plan_of(vec![PlannedBatch::planned(0, 0, 3, 120, 400)], inputs(1)).unwrap()
    }

    #[test]
    fn a_plan_must_be_contiguous_and_non_empty() {
        let error = plan_of(Vec::new(), inputs(1)).unwrap_err();
        assert!(error.to_string().contains("at least one batch"));
    }

    fn work_of(tag: u8, algorithm: &str, digest: &str) -> OperationWork {
        OperationWork::TranslateChapter(TranslationWork {
            inputs: inputs(tag),
            partition: Partition::new(algorithm, digest).unwrap(),
            knowledge_selector: None,
            knowledge_facts: None,
        })
    }

    #[test]
    fn resume_compares_the_whole_work() {
        let operation = operation();
        assert_eq!(
            operation.resume_verdict(&work_of(1, "blank_line_paragraphs/v1", "sha256:test")),
            ResumeVerdict::Matches
        );
        assert_eq!(
            operation.resume_verdict(&work_of(2, "blank_line_paragraphs/v1", "sha256:test")),
            ResumeVerdict::EvidenceChanged
        );
        // The partition is a pair: neither the algorithm nor the boundaries may drift.
        assert_eq!(
            operation.resume_verdict(&work_of(1, "blank_line_paragraphs/v2", "sha256:test")),
            ResumeVerdict::PartitionChanged
        );
        assert_eq!(
            operation.resume_verdict(&work_of(1, "blank_line_paragraphs/v1", "sha256:other")),
            ResumeVerdict::PartitionChanged
        );
    }

    #[test]
    fn a_changed_translation_language_refuses_resume() {
        let operation = operation();
        let mut current = operation.translation().unwrap().clone();
        current.inputs.target_language = Some("fr".into());
        assert_eq!(
            operation.resume_verdict(&OperationWork::TranslateChapter(current)),
            ResumeVerdict::EvidenceChanged
        );
    }

    #[test]
    fn a_half_filled_language_pair_is_refused() {
        let mut inputs = inputs(1);
        inputs.target_language = None;
        let error = plan_of(vec![PlannedBatch::planned(0, 0, 3, 120, 400)], inputs).unwrap_err();
        assert!(error.to_string().contains("both or neither"));
    }

    #[test]
    fn a_legacy_translation_without_languages_stays_resumable() {
        let mut legacy = inputs(1);
        legacy.source_language = None;
        legacy.target_language = None;
        let operation = plan_of(vec![PlannedBatch::planned(0, 0, 3, 120, 400)], legacy).unwrap();
        assert_eq!(
            operation.resume_verdict(&work_of(1, "blank_line_paragraphs/v1", "sha256:test")),
            ResumeVerdict::Matches
        );
    }

    #[test]
    fn a_different_knowledge_selector_is_not_the_same_work() {
        let operation = operation();
        let mut current = operation.translation().unwrap().clone();
        current.knowledge_selector = Some("knowledge_selection/v2".into());
        assert_eq!(
            operation.resume_verdict(&OperationWork::TranslateChapter(current)),
            ResumeVerdict::KnowledgeSelectionChanged
        );
    }

    #[test]
    fn an_unknown_outcome_blocks_retry_until_acknowledged() {
        let mut operation = operation();
        let at = Utc::now();
        operation.dispatch(0, "digest", at).unwrap();
        operation.recover_unknown(0, at).unwrap();
        assert_eq!(operation.status, OperationStatus::Incomplete);
        assert!(!operation.retry_allowed(0));
        assert!(operation.resumable_batches().is_empty());
        operation.acknowledge_unknown(0, at).unwrap();
        assert!(operation.retry_allowed(0));
        assert_eq!(operation.resumable_batches(), vec![0]);
        operation.reset_for_retry(0, at).unwrap();
        assert_eq!(operation.batches[0].outcome, BatchOutcome::Planned);
        assert!(operation.acknowledged_unknown.is_empty());
    }

    fn successor_of(prior: &ChapterOperation, chapter: ChapterId) -> ChapterOperation {
        ChapterOperation::translate(
            TranslationPlan {
                edition_id: prior.edition_id,
                chapter,
                attempt: prior.attempt + 1,
                supersedes: Some(prior.id),
                model: prior.model.clone(),
                budget: prior.budget,
                inputs: prior.translation().unwrap().inputs.clone(),
                batches: prior.batches.clone(),
                estimator: prior.estimator.clone(),
                partition: prior.translation().unwrap().partition.clone(),
                knowledge_selector: None,
                knowledge_facts: None,
            },
            Utc::now(),
        )
        .unwrap()
    }

    #[test]
    fn a_regeneration_cannot_cross_into_another_chapter() {
        let prior = operation();
        let successor = successor_of(&prior, ChapterId::new());
        let error = ChapterOperation::ensure_supersedes(&successor, &prior).unwrap_err();
        assert!(
            error.to_string().contains("same edition and chapter"),
            "{error}"
        );
        let same = successor_of(&prior, prior.chapter);
        assert!(ChapterOperation::ensure_supersedes(&same, &prior).is_ok());
    }

    #[test]
    fn a_superseded_successor_still_blocks_a_second_child() {
        let prior = operation();
        let first = successor_of(&prior, prior.chapter);
        assert!(
            ChapterOperation::ensure_no_successor(&[prior.clone(), first.clone()], prior.id)
                .is_err()
        );
        // Even once the child is itself superseded, the parent may not gain a second child:
        // that was the fork reachable by following the refusal message.
        let mut historical = first.clone();
        historical.supersede(Utc::now()).unwrap();
        let error =
            ChapterOperation::ensure_no_successor(&[prior.clone(), historical.clone()], prior.id)
                .unwrap_err();
        assert!(
            error.to_string().contains("already has a successor"),
            "{error}"
        );
        // With no live attempt after it, the advice says so rather than pointing nowhere.
        assert!(error.to_string().contains("no live tip"), "{error}");
    }

    #[test]
    fn the_live_tip_of_a_chain_is_the_newest_attempt_still_in_play() {
        let prior = operation();
        let child = successor_of(&prior, prior.chapter);
        let grandchild = successor_of(&child, prior.chapter);
        let mut superseded_child = child.clone();
        superseded_child.supersede(Utc::now()).unwrap();
        let operations = vec![prior.clone(), superseded_child, grandchild.clone()];
        let tip = ChapterOperation::live_tip(&operations, prior.id).unwrap();
        assert_eq!(tip.id, grandchild.id);
    }

    #[test]
    fn reconciling_a_lost_supersede_makes_the_record_tell_the_truth() {
        let prior = operation();
        let child = successor_of(&prior, prior.chapter);
        let mut healed = prior.clone();
        healed.reconcile_supersession(&child, Utc::now()).unwrap();
        assert_eq!(healed.status, OperationStatus::Superseded);
        // Only this attempt's own successor may reconcile it, and only once.
        assert!(healed.reconcile_supersession(&child, Utc::now()).is_err());
        let mut unrelated = operation();
        assert!(
            unrelated
                .reconcile_supersession(&child, Utc::now())
                .is_err()
        );
    }

    #[test]
    fn a_superseded_attempt_cannot_be_superseded_or_regenerated_again() {
        let mut operation = operation();
        let at = Utc::now();
        assert_eq!(operation.regeneration_attempt().unwrap(), 2);
        operation.supersede(at).unwrap();
        assert_eq!(operation.status, OperationStatus::Superseded);
        assert!(operation.supersede(at).is_err());
        assert!(operation.ensure_regenerable().is_err());
        assert!(operation.regeneration_attempt().is_err());
    }

    #[test]
    fn completed_batches_are_never_resumed() {
        let mut operation = operation();
        let at = Utc::now();
        operation.dispatch(0, "digest", at).unwrap();
        operation
            .complete_batch(0, SnapshotId::for_text("out"), None, at)
            .unwrap();
        operation.settle(at).unwrap();
        assert_eq!(operation.status, OperationStatus::Completed);
        assert!(operation.resumable_batches().is_empty());
        assert!(operation.dispatch(0, "again", at).is_err());
    }
    fn assessment_inputs(tag: u8) -> AssessmentInputs {
        AssessmentInputs {
            source_manuscript: SnapshotId::for_text(&format!("assessment manuscript {tag}")),
            chapter_source: SnapshotId::for_text(&format!("assessment chapter {tag}")),
            translation: SnapshotId::for_text(&format!("assessment translation {tag}")),
            instructions: None,
            knowledge: None,
            source_language: "ro".into(),
            target_language: "en".into(),
            review_language: "en".into(),
        }
    }

    fn assessment_plan_with(
        supersedes: Option<OperationId>,
        attempt: u32,
        inputs: AssessmentInputs,
        knowledge_selector: Option<String>,
    ) -> Result<ChapterOperation> {
        ChapterOperation::assess(
            AssessmentPlan {
                edition_id: EditionId::new(),
                chapter: ChapterId::new(),
                attempt,
                supersedes,
                model: ModelProvenance::new("openrouter", "example/model").unwrap(),
                budget: budget(),
                inputs,
                batches: vec![
                    PlannedBatch::planned(0, 0, 2, 100, 400)
                        .with_scope(BatchScope::paired_passages(0, 2)),
                ],
                estimator: "test-estimator".into(),
                partition: Partition::new("blank_line_paragraphs/v1", "sha256:assess").unwrap(),
                knowledge_selector,
            },
            Utc::now(),
        )
    }

    fn assessment_operation() -> ChapterOperation {
        assessment_plan_with(None, 1, assessment_inputs(1), None).unwrap()
    }

    fn assessment_work(tag: u8) -> OperationWork {
        OperationWork::AssessChapter(AssessmentWork {
            inputs: assessment_inputs(tag),
            partition: Partition::new("blank_line_paragraphs/v1", "sha256:assess").unwrap(),
            knowledge_selector: None,
        })
    }

    #[test]
    fn an_assessment_carries_its_own_evidence_and_cannot_be_read_as_translation() {
        let operation = assessment_operation();
        assert_eq!(operation.kind(), OperationKind::AssessChapter);
        assert!(operation.translation().is_err());
        assert_eq!(
            operation.assessment().unwrap().inputs.translation,
            assessment_inputs(1).translation
        );
        assert_eq!(
            assessment_operation().resume_verdict(&assessment_work(1)),
            ResumeVerdict::Matches
        );
        assert_eq!(
            assessment_operation().resume_verdict(&assessment_work(2)),
            ResumeVerdict::EvidenceChanged
        );
    }

    #[test]
    fn a_cross_kind_work_value_is_evidence_changed_specifically() {
        // Both directions pin the exact verdict, not merely "not Matches": a future arm
        // returning a different refusal would give the user the wrong reason while passing
        // a negative assertion.
        let assessment = assessment_operation();
        assert_eq!(
            assessment.resume_verdict(&work_of(1, "blank_line_paragraphs/v1", "sha256:assess")),
            ResumeVerdict::EvidenceChanged
        );
        let translation = operation();
        assert_eq!(
            translation.resume_verdict(&assessment_work(1)),
            ResumeVerdict::EvidenceChanged
        );
    }

    #[test]
    fn a_batch_scope_must_match_the_operation_kind() {
        let wrong_for_assessment = ChapterOperation::assess(
            AssessmentPlan {
                edition_id: EditionId::new(),
                chapter: ChapterId::new(),
                attempt: 1,
                supersedes: None,
                model: ModelProvenance::new("openrouter", "example/model").unwrap(),
                budget: budget(),
                inputs: assessment_inputs(1),
                batches: vec![PlannedBatch::planned(0, 0, 1, 100, 200)],
                estimator: "test-estimator".into(),
                partition: Partition::new("blank_line_paragraphs/v1", "sha256:assess").unwrap(),
                knowledge_selector: None,
            },
            Utc::now(),
        )
        .unwrap_err();
        assert!(
            wrong_for_assessment
                .to_string()
                .contains("scope does not match"),
            "{wrong_for_assessment}"
        );

        let wrong_for_translation = plan_of(
            vec![
                PlannedBatch::planned(0, 0, 1, 100, 200)
                    .with_scope(BatchScope::paired_passages(0, 1)),
            ],
            inputs(1),
        )
        .unwrap_err();
        assert!(
            wrong_for_translation
                .to_string()
                .contains("scope does not match"),
            "{wrong_for_translation}"
        );
    }

    #[test]
    fn a_translation_selector_must_match_its_knowledge_snapshot() {
        let selector = Some("knowledge_selection/v1/test".to_string());
        let mut with_knowledge = inputs(1);
        with_knowledge.knowledge = Some(SnapshotId::for_text("frozen knowledge"));

        let error = translation_plan_with(inputs(1), selector.clone()).unwrap_err();
        assert!(error.to_string().contains("knowledge selector"), "{error}");
        let error = translation_plan_with(with_knowledge.clone(), None).unwrap_err();
        assert!(error.to_string().contains("knowledge selector"), "{error}");
        translation_plan_with(with_knowledge, selector).unwrap();
    }

    #[test]
    fn a_knowledge_revision_owns_its_evidence_and_its_paired_scope() {
        let operation = ChapterOperation::revise_knowledge(
            KnowledgeRevisionPlan {
                edition_id: EditionId::new(),
                chapter: ChapterId::new(),
                attempt: 1,
                supersedes: None,
                model: ModelProvenance::new("openrouter", "example/model").unwrap(),
                budget: budget(),
                inputs: KnowledgeRevisionInputs {
                    source_manuscript: SnapshotId::for_text("manuscript"),
                    chapter_source: SnapshotId::for_text("chapter"),
                    acceptance: Uuid::new_v4(),
                    accepted: SnapshotId::for_text("accepted"),
                    proposal: Some(SnapshotId::for_text("proposal")),
                    instructions: None,
                    knowledge: None,
                    knowledge_revision: None,
                    source_language: "ro".into(),
                    target_language: "en".into(),
                    review_language: "en".into(),
                },
                batches: vec![
                    PlannedBatch::planned(0, 0, 2, 100, 200)
                        .with_scope(BatchScope::paired_passages(0, 2)),
                ],
                estimator: "test-estimator".into(),
                partition: Partition::new("blank_line_paragraphs/v1", "sha256:test").unwrap(),
            },
            Utc::now(),
        )
        .unwrap();
        assert_eq!(operation.kind(), OperationKind::ReviseKnowledge);
        assert!(operation.knowledge_revision().is_ok());
        assert!(operation.assessment().is_err());
        assert!(operation.translation().is_err());
        assert_eq!(
            operation.batches[0].scope.as_paired_passages(),
            Some((0, 2))
        );

        let mut wrong_scope = operation.clone();
        wrong_scope.batches[0].scope = BatchScope::source_passages(0, 2);
        assert!(wrong_scope.validate().is_err());
    }

    #[test]
    fn a_knowledge_revision_resume_prefers_evidence_over_partition() {
        let operation = ChapterOperation::revise_knowledge(
            KnowledgeRevisionPlan {
                edition_id: EditionId::new(),
                chapter: ChapterId::new(),
                attempt: 1,
                supersedes: None,
                model: ModelProvenance::new("openrouter", "example/model").unwrap(),
                budget: budget(),
                inputs: KnowledgeRevisionInputs {
                    source_manuscript: SnapshotId::for_text("manuscript"),
                    chapter_source: SnapshotId::for_text("chapter"),
                    acceptance: Uuid::new_v4(),
                    accepted: SnapshotId::for_text("accepted"),
                    proposal: None,
                    instructions: None,
                    knowledge: None,
                    knowledge_revision: None,
                    source_language: "ro".into(),
                    target_language: "en".into(),
                    review_language: "en".into(),
                },
                batches: vec![
                    PlannedBatch::planned(0, 0, 1, 100, 200)
                        .with_scope(BatchScope::paired_passages(0, 1)),
                ],
                estimator: "test-estimator".into(),
                partition: Partition::new("blank_line_paragraphs/v1", "sha256:test").unwrap(),
            },
            Utc::now(),
        )
        .unwrap();
        let mut changed = operation.knowledge_revision().unwrap().clone();
        changed.inputs.proposal = Some(SnapshotId::for_text("another proposal"));
        changed.partition = Partition::new("blank_line_paragraphs/v2", "sha256:test").unwrap();
        // Evidence outranks partition in both resume helpers. If the shared prefix drifts, this
        // names the ordering failure instead of presenting it as a boundary change.
        assert_eq!(
            operation.resume_verdict(&OperationWork::ReviseKnowledge(changed)),
            ResumeVerdict::EvidenceChanged
        );
    }

    #[test]
    fn a_knowledge_revision_resume_compares_its_partition() {
        let operation = ChapterOperation::revise_knowledge(
            KnowledgeRevisionPlan {
                edition_id: EditionId::new(),
                chapter: ChapterId::new(),
                attempt: 1,
                supersedes: None,
                model: ModelProvenance::new("openrouter", "example/model").unwrap(),
                budget: budget(),
                inputs: KnowledgeRevisionInputs {
                    source_manuscript: SnapshotId::for_text("manuscript"),
                    chapter_source: SnapshotId::for_text("chapter"),
                    acceptance: Uuid::new_v4(),
                    accepted: SnapshotId::for_text("accepted"),
                    proposal: None,
                    instructions: None,
                    knowledge: None,
                    knowledge_revision: None,
                    source_language: "ro".into(),
                    target_language: "en".into(),
                    review_language: "en".into(),
                },
                batches: vec![
                    PlannedBatch::planned(0, 0, 1, 100, 200)
                        .with_scope(BatchScope::paired_passages(0, 1)),
                ],
                estimator: "test-estimator".into(),
                partition: Partition::new("blank_line_paragraphs/v1", "sha256:test").unwrap(),
            },
            Utc::now(),
        )
        .unwrap();
        let work = operation.knowledge_revision().unwrap();
        assert_eq!(
            operation.resume_verdict(&OperationWork::ReviseKnowledge(work.clone())),
            ResumeVerdict::Matches
        );
        let mut changed = work.clone();
        changed.partition = Partition::new("blank_line_paragraphs/v2", "sha256:test").unwrap();
        assert_eq!(
            operation.resume_verdict(&OperationWork::ReviseKnowledge(changed)),
            ResumeVerdict::PartitionChanged
        );
    }

    #[test]
    fn an_assessment_selector_must_match_its_knowledge_snapshot() {
        let selector = Some("knowledge_selection/v1/test".to_string());
        let error =
            assessment_plan_with(None, 1, assessment_inputs(1), selector.clone()).unwrap_err();
        assert!(error.to_string().contains("knowledge selector"), "{error}");

        let mut with_knowledge = assessment_inputs(2);
        with_knowledge.knowledge = Some(SnapshotId::for_text("frozen knowledge"));
        let error = assessment_plan_with(None, 1, with_knowledge.clone(), None).unwrap_err();
        assert!(error.to_string().contains("knowledge selector"), "{error}");
        assessment_plan_with(None, 1, with_knowledge, selector).unwrap();
    }

    #[test]
    fn an_assessment_cannot_supersede_a_translation_and_the_reverse() {
        let translation = operation();
        let assessment =
            assessment_plan_with(Some(translation.id), 2, assessment_inputs(1), None).unwrap();
        let error = ChapterOperation::ensure_supersedes(&assessment, &translation).unwrap_err();
        assert!(error.to_string().contains("same kind"), "{error}");

        let translation_successor = ChapterOperation::translate(
            TranslationPlan {
                edition_id: assessment.edition_id,
                chapter: assessment.chapter,
                attempt: 2,
                supersedes: Some(assessment.id),
                model: ModelProvenance::new("openrouter", "example/model").unwrap(),
                budget: budget(),
                inputs: inputs(1),
                batches: vec![PlannedBatch::planned(0, 0, 1, 100, 200)],
                estimator: "test-estimator".into(),
                partition: Partition::new("blank_line_paragraphs/v1", "sha256:test").unwrap(),
                knowledge_selector: None,
                knowledge_facts: None,
            },
            Utc::now(),
        )
        .unwrap();
        let error =
            ChapterOperation::ensure_supersedes(&translation_successor, &assessment).unwrap_err();
        assert!(error.to_string().contains("same kind"), "{error}");
    }
}

#[cfg(test)]
mod provenance_tests {
    use super::*;

    #[test]
    fn provenance_names_a_model_and_rejects_an_endpoint() {
        assert!(ModelProvenance::new("openrouter", "anthropic/claude").is_ok());
        let error = ModelProvenance::new("openrouter", "https://api.example.com/v1").unwrap_err();
        assert!(error.to_string().contains("not an endpoint"), "{error}");
        let error = ModelProvenance::new("http://localhost:1234", "local-model").unwrap_err();
        assert!(error.to_string().contains("not an endpoint"), "{error}");
    }

    fn operation_fixture() -> ChapterOperation {
        ChapterOperation::translate(
            TranslationPlan {
                edition_id: EditionId::new(),
                chapter: ChapterId::new(),
                attempt: 1,
                supersedes: None,
                model: ModelProvenance::new("fake", "deterministic/echo").unwrap(),
                budget: OperationBudget {
                    context_window: 8192,
                    reserved_output: 400,
                    safety_headroom: 200,
                    protocol_overhead: 50,
                    reasoning_effort: ReasoningEffort::None,
                },
                inputs: TranslationInputs {
                    source_manuscript: SnapshotId::for_text("manuscript"),
                    chapter_source: SnapshotId::for_text("chapter"),
                    previous_source: None,
                    previous_accepted: None,
                    instructions: None,
                    knowledge: None,
                    source_language: None,
                    target_language: None,
                },
                batches: vec![PlannedBatch::planned(0, 0, 1, 100, 200)],
                estimator: "utf8_bytes/3_round_up".into(),
                partition: Partition::new("blank_line_paragraphs/v1", "sha256:test").unwrap(),
                knowledge_selector: None,
                knowledge_facts: None,
            },
            Utc::now(),
        )
        .unwrap()
    }

    #[test]
    fn a_plan_without_an_estimator_label_is_rejected() {
        let mut operation = operation_fixture();
        operation.estimator = "   ".into();
        let error = operation.validate().unwrap_err();
        assert!(error.to_string().contains("estimator"), "{error}");
    }
}
