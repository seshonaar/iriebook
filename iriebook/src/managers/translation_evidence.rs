//! The one canonical read of durable guidance and knowledge before planning.
//!
//! Translation and assessment send the same frozen context, so the snapshot forms must not be
//! reconstructed independently: instructions are snapshotted as the **composed** guidance text,
//! and knowledge as compact `serde_json::to_string` of the durable file. A second reader that
//! hashed the pretty bytes on disk, or composed guidance with different labels, would record a
//! different id for identical content and make every report read as stale.
//!
//! Planning freezes these forms; staleness hashes the same forms. Selection stays an engine
//! concern; this module only owns the text identity and the per-batch freeze.

use crate::{
    engines::translation::{context_budget::ContextBudget, knowledge_selection},
    managers::{
        translation_guidance::TranslationGuidanceManager,
        translation_knowledge::TranslationKnowledgeManager,
    },
    resource_access::chapter_operations::OperationLease,
    utilities::{
        chapter_operations::{BatchKnowledge, PlanKnowledge},
        editorial::SnapshotId,
        translation_knowledge::{KnowledgeEntry, KnowledgeKind},
    },
};
use anyhow::{Context, Result};
use std::path::Path;

/// Durable context as it reads today, before any snapshot exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextSources {
    /// Composed guidance text. Empty when neither home has content; still the canonical form.
    pub instructions: String,
    /// Compact JSON of the whole durable knowledge file, when it has active entries. The
    /// selection later reads `active`; the file is frozen because the plan names a revision.
    pub knowledge_text: Option<String>,
    pub active: Vec<KnowledgeEntry>,
}

impl ContextSources {
    pub fn allowance(&self, budget: ContextBudget) -> u32 {
        knowledge_selection::allowance(budget.available_input(), &self.active)
    }

    pub fn guidance_tokens(&self) -> u32 {
        knowledge_selection::guidance_tokens(&self.active)
    }

    pub fn plan_knowledge(&self, allowance_tokens: u32) -> Option<PlanKnowledge> {
        if self.active.is_empty() {
            return None;
        }
        let guidance_entries = self
            .active
            .iter()
            .filter(|entry| !matches!(entry.kind, KnowledgeKind::Terminology(_)))
            .count() as u32;
        Some(PlanKnowledge {
            allowance_tokens,
            guidance_entries,
            active_terminology: self.active.len() as u32 - guidance_entries,
        })
    }

    pub fn selector(&self, estimator: &str) -> Option<String> {
        selector_identity(self.knowledge_text.is_some(), estimator)
    }

    /// The snapshot id the planner would assign to today's guidance.
    pub fn instructions_snapshot(&self) -> Option<SnapshotId> {
        if self.instructions.trim().is_empty() {
            None
        } else {
            Some(SnapshotId::for_text(&self.instructions))
        }
    }

    /// The snapshot id the planner would assign to today's knowledge revision.
    pub fn knowledge_snapshot(&self) -> Option<SnapshotId> {
        self.knowledge_text
            .as_ref()
            .map(|text| SnapshotId::for_text(text))
    }
}

/// Read both durable homes now. Both planners call this and nothing else: a later edit changes
/// the next attempt, never a plan that already froze these forms.
pub fn read(edition: &Path, source: &Path) -> Result<ContextSources> {
    let guidance = TranslationGuidanceManager.read(source, edition)?;
    let knowledge = TranslationKnowledgeManager.read(edition)?;
    let active: Vec<KnowledgeEntry> = knowledge
        .as_ref()
        .map(|file| file.active().cloned().collect())
        .unwrap_or_default();
    // Only active knowledge is worth freezing: a file whose entries are all disabled selects
    // nothing, and "nothing" has one representation.
    let knowledge_text = if active.is_empty() {
        None
    } else {
        let file = knowledge
            .as_ref()
            .context("Active knowledge has no file to freeze")?;
        Some(serde_json::to_string(file)?)
    };
    Ok(ContextSources {
        instructions: guidance.composed.text,
        knowledge_text,
        active,
    })
}

/// The one expression of "a record carries a selector exactly when it used knowledge". The
/// spine refuses the biconditional; planners and resumes should not restate it in two shapes.
pub fn selector_identity(has_knowledge: bool, estimator: &str) -> Option<String> {
    has_knowledge.then(|| knowledge_selection::selector_identity(estimator))
}

/// The immutable ids a plan records for the context it read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrozenContext {
    pub instructions: Option<SnapshotId>,
    pub knowledge: Option<SnapshotId>,
}

pub fn freeze(lease: &OperationLease<'_>, sources: &ContextSources) -> Result<FrozenContext> {
    Ok(FrozenContext {
        instructions: match sources.instructions_snapshot() {
            Some(_) => Some(lease.store_snapshot(&sources.instructions)?),
            None => None,
        },
        knowledge: match &sources.knowledge_text {
            Some(text) => {
                lease.store_snapshot(text)?;
                sources.knowledge_snapshot()
            }
            None => None,
        },
    })
}

/// One batch's frozen selection: the exact block and the counts a preview discloses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrozenBatch {
    pub knowledge: Option<SnapshotId>,
    pub facts: Option<BatchKnowledge>,
}

pub fn freeze_batch(
    lease: &OperationLease<'_>,
    sources: &ContextSources,
    allowance_tokens: u32,
    source_passages: &[&str],
) -> Result<FrozenBatch> {
    let selected = knowledge_selection::select(&sources.active, source_passages, allowance_tokens)
        .map_err(|refusal| {
            anyhow::anyhow!(
                "The planned knowledge needs {} tokens but one batch allows {}; the plan \
                     should have refused earlier",
                refusal.guidance_tokens,
                refusal.allowance_tokens
            )
        })?;
    let knowledge = if selected.text.is_empty() {
        None
    } else {
        Some(lease.store_snapshot(&selected.text)?)
    };
    let facts = BatchKnowledge {
        selected_tokens: selected.rendered_tokens,
        terminology_included: selected.terminology_included,
        terminology_omitted: selected.terminology_omitted,
        terminology_irrelevant: selected.terminology_irrelevant,
    };
    Ok(FrozenBatch {
        knowledge,
        facts: (!sources.active.is_empty()).then_some(facts),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utilities::translation_knowledge::{
        KnowledgeFile, KnowledgeId, KnowledgeStatus, Terminology,
    };
    use chrono::Utc;
    use uuid::Uuid;

    fn terminology(term: &str) -> KnowledgeEntry {
        KnowledgeEntry {
            id: KnowledgeId::new(),
            kind: KnowledgeKind::Terminology(Terminology {
                source: term.into(),
                preferred: "target".into(),
            }),
            status: KnowledgeStatus::Active,
            rationale: "reviewed".into(),
            evidence: Vec::new(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    fn sources(text: Option<&str>, active: Vec<KnowledgeEntry>) -> ContextSources {
        ContextSources {
            instructions: "Keep the irony.".into(),
            knowledge_text: text.map(str::to_string),
            active,
        }
    }

    #[test]
    fn snapshot_ids_are_the_canonical_text_hashes() {
        let sources = sources(Some("{\"entries\":[]}"), vec![terminology("village")]);
        assert_eq!(
            sources.instructions_snapshot(),
            Some(SnapshotId::for_text("Keep the irony."))
        );
        assert_eq!(
            sources.knowledge_snapshot(),
            Some(SnapshotId::for_text("{\"entries\":[]}"))
        );
        assert_eq!(
            sources.selector("estimate/v1"),
            Some(knowledge_selection::selector_identity("estimate/v1"))
        );
    }

    #[test]
    fn empty_guidance_and_empty_knowledge_have_one_representation() {
        let sources = sources(None, Vec::new());
        let empty = ContextSources {
            instructions: "  \n".into(),
            knowledge_text: None,
            active: Vec::new(),
        };
        assert_eq!(
            sources.instructions_snapshot(),
            Some(SnapshotId::for_text("Keep the irony."))
        );
        assert_eq!(empty.instructions_snapshot(), None);
        assert_eq!(empty.knowledge_snapshot(), None);
        assert_eq!(empty.selector("estimate/v1"), None);
        assert_eq!(empty.plan_knowledge(100), None);
    }

    #[test]
    fn plan_facts_separate_guidance_from_terminology() {
        let sources = sources(
            Some("{}"),
            vec![terminology("village"), terminology("church")],
        );
        let facts = sources.plan_knowledge(80).unwrap();
        assert_eq!(facts.allowance_tokens, 80);
        assert_eq!(facts.guidance_entries, 0);
        assert_eq!(facts.active_terminology, 2);
    }

    #[test]
    fn the_compact_file_text_is_what_gets_hashed() {
        let file = KnowledgeFile {
            format_version: 1,
            edition_id: crate::utilities::translation::EditionId::new(),
            revision: Uuid::new_v4(),
            entries: vec![terminology("village")],
        };
        let compact = serde_json::to_string(&file).unwrap();
        assert!(!compact.contains('\n'));
        let sources = sources(Some(&compact), file.active().cloned().collect());
        assert_eq!(
            sources.knowledge_snapshot(),
            Some(SnapshotId::for_text(&compact))
        );
    }
}
