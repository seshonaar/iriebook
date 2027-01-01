//! Bounded planning for narrow source updates.
//!
//! A source change is the smallest unit that may enter a batch. The planner never splits
//! a change across requests, never drops one, and refuses rather than truncating essential
//! context or an oversized change. It records the cluster boundaries as a partition so a
//! resume by a build that would divide the same changes differently refuses explicitly.

use crate::{
    engines::translation::context_budget::{ContextBudget, estimate_tokens},
    utilities::{
        chapter_operations::Partition, hash::sha256_hex, source_evolution::SourceChangeId,
        source_evolution::SourceChangeSet,
    },
};
use anyhow::{Result, ensure};

/// Identity of the change-cluster planner. Recorded with every source-update plan.
pub const SOURCE_UPDATE_PLANNER: &str = "source_update_clusters/v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceUpdatePlanningRequest<'a> {
    pub changes: &'a SourceChangeSet,
    pub budget: ContextBudget,
    /// Tokens required by context that every batch must carry: instructions, accepted
    /// wording, and current working text. It excludes `protocol_overhead`, which
    /// `available_input()` already subtracts; the planner adds that overhead back into the
    /// per-batch estimate for disclosure. The caller computes this from the exact prompt
    /// inputs; the planner never sees or guesses text.
    pub essential_input_tokens: u32,
    /// Tokens of surrounding source/translation context required by every individual change.
    /// Like essential context, this excludes protocol overhead.
    pub per_change_context_tokens: u32,
    /// Identity of the token estimator used for the change sizes and essential context.
    pub estimator: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceUpdateBatch {
    pub index: u32,
    pub change_start: u32,
    pub change_end: u32,
    pub estimated_input_tokens: u32,
    pub reserved_output_tokens: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceUpdatePacking {
    pub batches: Vec<SourceUpdateBatch>,
    pub partition: Partition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceUpdatePlanOutcome {
    Planned(SourceUpdatePacking),
    NoChanges,
    Refused(SourceUpdateRefusal),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceUpdateRefusal {
    pub message: String,
    pub reason: SourceUpdateRefusalReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceUpdateRefusalReason {
    EssentialContextExceedsBudget {
        essential_tokens: u32,
        available_input: u32,
    },
    ChangeExceedsBudget {
        change: SourceChangeId,
        change_tokens: u32,
        available_after_essential: u32,
    },
}

pub fn plan(request: &SourceUpdatePlanningRequest<'_>) -> Result<SourceUpdatePlanOutcome> {
    request.budget.validate()?;
    ensure!(
        !request.estimator.trim().is_empty(),
        "A source-update plan must name its token estimator"
    );
    if request.changes.is_empty() {
        return Ok(SourceUpdatePlanOutcome::NoChanges);
    }
    let available = request.budget.available_input();
    if request.essential_input_tokens >= available {
        return Ok(SourceUpdatePlanOutcome::Refused(SourceUpdateRefusal {
            message: format!(
                "Essential source-update context needs {} tokens but one batch has {} available. \
                 Guidance, accepted wording, and current working text are never truncated.",
                request.essential_input_tokens, available
            ),
            reason: SourceUpdateRefusalReason::EssentialContextExceedsBudget {
                essential_tokens: request.essential_input_tokens,
                available_input: available,
            },
        }));
    }
    let capacity = available - request.essential_input_tokens;

    let mut batches = Vec::new();
    let mut start = 0usize;
    let mut change_tokens = 0u32;
    let mut new_tokens = 0u32;
    for (index, change) in request.changes.changes.iter().enumerate() {
        let old_tokens = tokens(&change.old.text);
        let new = tokens(&change.new.text);
        let required = old_tokens
            .saturating_add(new)
            .saturating_add(request.per_change_context_tokens);
        if required > capacity {
            return Ok(SourceUpdatePlanOutcome::Refused(SourceUpdateRefusal {
                message: format!(
                    "Source change {} needs {} tokens but one batch has {} available after \
                     essential context.",
                    change.id, required, capacity
                ),
                reason: SourceUpdateRefusalReason::ChangeExceedsBudget {
                    change: change.id.clone(),
                    change_tokens: required,
                    available_after_essential: capacity,
                },
            }));
        }
        if index > start && change_tokens.saturating_add(required) > capacity {
            push_batch(
                &mut batches,
                start..index,
                change_tokens,
                new_tokens,
                request.essential_input_tokens,
                request.budget.useful_output(),
                request.budget.reserved_reasoning,
                request.budget.protocol_overhead,
            )?;
            start = index;
            change_tokens = 0;
            new_tokens = 0;
        }
        change_tokens = change_tokens.saturating_add(required);
        new_tokens = new_tokens.saturating_add(new);
    }
    push_batch(
        &mut batches,
        start..request.changes.changes.len(),
        change_tokens,
        new_tokens,
        request.essential_input_tokens,
        request.budget.useful_output(),
        request.budget.reserved_reasoning,
        request.budget.protocol_overhead,
    )?;

    let partition = partition(request, &batches)?;
    Ok(SourceUpdatePlanOutcome::Planned(SourceUpdatePacking {
        batches,
        partition,
    }))
}

fn tokens(text: &str) -> u32 {
    if text.is_empty() {
        0
    } else {
        estimate_tokens(text)
    }
}

fn push_batch(
    batches: &mut Vec<SourceUpdateBatch>,
    range: std::ops::Range<usize>,
    change_tokens: u32,
    new_tokens: u32,
    essential_input_tokens: u32,
    useful_output_cap: u32,
    reasoning_allowance: u32,
    protocol_overhead: u32,
) -> Result<()> {
    ensure!(
        range.end > range.start,
        "A source-update batch must cover a change"
    );
    let index = u32::try_from(batches.len())
        .map_err(|_| anyhow::anyhow!("Too many source-update batches"))?;
    let change_start =
        u32::try_from(range.start).map_err(|_| anyhow::anyhow!("Too many source changes"))?;
    let change_end =
        u32::try_from(range.end).map_err(|_| anyhow::anyhow!("Too many source changes"))?;
    let estimated_input_tokens = essential_input_tokens
        .saturating_add(change_tokens)
        .saturating_add(protocol_overhead)
        .max(1);
    // A source update answers only for the changed spans, so its useful answer is reserved
    // in proportion to the new source text rather than the flat per-batch cap translation
    // uses. Both policies share OUTPUT_TO_INPUT_PERCENT; unify them if a third appears.
    // The effort's reasoning allowance is added on top so hidden reasoning cannot consume
    // the useful answer reservation.
    let useful_output = new_tokens.saturating_mul(ContextBudget::OUTPUT_TO_INPUT_PERCENT) / 100;
    let useful_output = useful_output.max(1).min(useful_output_cap);
    let reserved_output_tokens = useful_output.saturating_add(reasoning_allowance);
    batches.push(SourceUpdateBatch {
        index,
        change_start,
        change_end,
        estimated_input_tokens,
        reserved_output_tokens,
    });
    Ok(())
}

fn partition(
    request: &SourceUpdatePlanningRequest<'_>,
    batches: &[SourceUpdateBatch],
) -> Result<Partition> {
    let material = format!(
        "{SOURCE_UPDATE_PLANNER}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1e}{}",
        request.estimator,
        request.changes.algorithm,
        request.changes.digest,
        request.essential_input_tokens,
        request.per_change_context_tokens,
        request.budget.protocol_overhead,
        batches
            .iter()
            .map(|batch| format!(
                "{}:{}:{}:{}",
                batch.change_start,
                batch.change_end,
                batch.estimated_input_tokens,
                batch.reserved_output_tokens
            ))
            .collect::<Vec<_>>()
            .join("\u{1f}")
    );
    Partition::new(
        SOURCE_UPDATE_PLANNER,
        format!("sha256:{}", sha256_hex(&material)),
    )
}
