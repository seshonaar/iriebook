//! Deterministic context assembly and budgeting.
//!
//! Essential material (frozen instructions, the batch's own source passages, the accepted
//! baseline a revision is derived from) is never truncated. Elastic material (surrounding
//! chapters) is included only as far as it fits, and what was left out is reported in the
//! safe operation summary rather than silently dropped.

use crate::engines::traits::TranslationContextEngine;
use crate::engines::translation::packing::{PackUnit, single_units};
use crate::utilities::chapter_operations::ReasoningEffort;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

/// Stateless engine implementation; every plan is a pure function of its request.
#[derive(Debug, Default, Clone, Copy)]
pub struct ContextBudgetEngine;

impl TranslationContextEngine for ContextBudgetEngine {
    fn segmenter(&self) -> &'static str {
        "blank_line_paragraphs/v1"
    }

    fn estimator(&self) -> &'static str {
        ESTIMATOR
    }

    fn segment<'a>(&self, source: &'a str) -> Vec<Passage<'a>> {
        passages(source)
    }

    fn assemble(&self, request: &ContextRequest<'_>) -> Result<Assembly> {
        Ok(assemble(request))
    }

    fn assemble_generation(
        &self,
        request: &ContextRequest<'_>,
        effort: ReasoningEffort,
    ) -> Result<Assembly> {
        let units = single_units(request.chapter_source);
        let source_limit = request
            .budget
            .answerable_input(effort, ContextBudget::OUTPUT_TO_INPUT_PERCENT);
        Ok(pack_units(request, &units, source_limit))
    }

    fn assemble_units(
        &self,
        request: &ContextRequest<'_>,
        units: &[crate::engines::translation::packing::PackUnit<'_>],
    ) -> Result<Assembly> {
        Ok(super::super::translation::context_budget::assemble_units(
            request, units,
        ))
    }
}

/// Conservative, script-agnostic estimate: UTF-8 bytes divided by three, rounded up.
///
/// Latin text uses roughly one token per four bytes, so this over-estimates by about a
/// third; CJK text is three bytes per character and about one to two tokens per character,
/// so it stays conservative there too. Plan §15 gate 3 requires re-measuring this against
/// representative real models before the number is treated as settled.
pub const ESTIMATOR: &str = "utf8_bytes/3_round_up";

pub fn estimate_tokens(text: &str) -> u32 {
    let bytes = text.len();
    u32::try_from(bytes.div_ceil(3).max(1)).unwrap_or(u32::MAX)
}

/// Model limits for one operation. Output capacity and headroom are reserved before any
/// input is packed, so a plan can never consume the space it needs to answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextBudget {
    pub context_window: u32,
    pub reserved_output: u32,
    pub safety_headroom: u32,
    /// Fixed per-batch cost of the protocol wrapper (role instructions, schema scaffolding).
    pub protocol_overhead: u32,
}

impl ContextBudget {
    /// The window assumed when a connection declares none. It is a fallback, not a claim about
    /// any model: a connection that knows its window declares it and this never applies.
    ///
    /// Chosen for translation quality rather than frugality. A window this size keeps a whole
    /// chapter in a handful of batches, so the model sees long stretches of continuous prose
    /// instead of translating paragraph groups in isolation. It is deliberately far below what
    /// current long-context models advertise: one request stays bounded, a timeout costs one
    /// batch rather than a chapter, and a connection that genuinely has more can say so.
    pub const FALLBACK_CONTEXT_WINDOW: u32 = 128_000;

    /// Fixed per-batch protocol cost, independent of window size: role instructions and frame
    /// scaffolding do not grow with the model. This also owns the fixed label that introduces a
    /// non-empty knowledge block ("Learned knowledge from this edition..."), which is prompt
    /// scaffolding rather than selected knowledge: the knowledge reserve bounds the selected
    /// text alone.
    pub const PROTOCOL_OVERHEAD: u32 = 512;

    /// Translation output length relative to the source it translates, in percent.
    ///
    /// Measured, not guessed: English → Romanian on a real batch used ~148 output tokens per 100
    /// source tokens, because the target language tokenizes worse than the source. 160 leaves a
    /// margin for languages that expand further. A reservation below the true ratio truncates the
    /// answer and the batch is then rejected structurally — after it has been paid for.
    pub const OUTPUT_TO_INPUT_PERCENT: u32 = 160;

    /// How much of the output reservation reasoning is expected to consume before the answer
    /// starts, by declared effort. Measured behaviour, not a vendor claim: at `high` on a real
    /// endpoint, 13.3k of a 16.4k reservation went to reasoning and the answer was truncated.
    ///
    /// `None` still keeps a small share, because a model may reason even when not asked to.
    pub fn reasoning_share_percent(effort: ReasoningEffort) -> u32 {
        match effort {
            ReasoningEffort::None => 5,
            ReasoningEffort::Minimal => 15,
            ReasoningEffort::Low => 50,
            ReasoningEffort::Medium => 65,
            ReasoningEffort::High => 75,
        }
    }

    /// Build a budget for a declared window (or the fallback).
    ///
    /// The input capacity is derived from the OUTPUT reservation, not from the raw window. A
    /// large window that packed itself full of source would produce an answer far longer than
    /// the reservation allows, and the batch would be truncated and structurally rejected — a
    /// failure the plan could have avoided. So the planning window is the largest one whose
    /// batch can actually be answered: `input + answer + reasoning + headroom + overhead`.
    ///
    /// The effect worth knowing: a declared 1 000 000-token window does not produce a
    /// million-token batch. It produces the largest batch this policy can answer honestly.
    pub fn for_window(window: Option<u32>, effort: ReasoningEffort) -> Self {
        Self::with_output_ratio(window, effort, Self::OUTPUT_TO_INPUT_PERCENT)
    }

    /// Assessment reads both texts but returns findings with short quotes and optional
    /// corrections, rather than generating a full translation. Keep half the paired
    /// input as a planning allowance for the visible report, in addition to reasoning.
    pub fn for_assessment_window(window: Option<u32>, effort: ReasoningEffort) -> Self {
        const FINDINGS_TO_PAIRED_INPUT_PERCENT: u32 = 50;
        Self::with_output_ratio(window, effort, FINDINGS_TO_PAIRED_INPUT_PERCENT)
    }

    /// Knowledge review reads the whole chapter source, the accepted translation and the
    /// before draft in one call, then answers with a compact change set. Its answer does not
    /// grow with the reading, so the declared window stays usable for input and only a bounded
    /// answer reserve is withheld.
    ///
    /// A proportional output ratio is wrong for this shape: at `medium` effort the reserve is
    /// mostly reasoning, and deriving the usable window from that reserve shrank a
    /// million-token connection to a few thousand input tokens, refusing ordinary chapters.
    pub fn for_knowledge_review_window(window: Option<u32>, effort: ReasoningEffort) -> Self {
        /// Answer room after reasoning, enough for a chapter's consolidated change set.
        const ANSWER_TOKENS: u32 = 4_096;

        let declared = window.unwrap_or(Self::FALLBACK_CONTEXT_WINDOW);
        let answer = ANSWER_TOKENS.min(declared / 4).max(256);
        let reserved_output = answer
            .saturating_mul(100)
            .saturating_div(100 - Self::reasoning_share_percent(effort))
            .min(declared / 4);
        Self {
            context_window: declared,
            reserved_output,
            safety_headroom: (declared / 16).clamp(256, 8_192),
            protocol_overhead: Self::PROTOCOL_OVERHEAD,
        }
    }

    /// Generation sends the accepted translation as reference input. It needs room in the
    /// model window but does not consume the answer budget for translating new source.
    pub fn for_generation_window(window: Option<u32>) -> Self {
        let declared = window.unwrap_or(Self::FALLBACK_CONTEXT_WINDOW);
        Self {
            context_window: declared,
            reserved_output: (declared / 4).clamp(1_024, 32_768),
            safety_headroom: (declared / 16).clamp(256, 8_192),
            protocol_overhead: Self::PROTOCOL_OVERHEAD,
        }
    }

    fn with_output_ratio(
        window: Option<u32>,
        effort: ReasoningEffort,
        output_to_input: u32,
    ) -> Self {
        let mut budget = Self::for_generation_window(window);
        budget.context_window = budget.context_window.min(
            budget
                .answerable_input(effort, output_to_input)
                .saturating_add(budget.reserved_output)
                .saturating_add(budget.safety_headroom)
                .saturating_add(budget.protocol_overhead),
        );
        budget
    }

    fn answerable_input(&self, effort: ReasoningEffort, output_to_input: u32) -> u32 {
        let answer_tokens = self
            .reserved_output
            .saturating_mul(100 - Self::reasoning_share_percent(effort))
            / 100;
        answer_tokens.saturating_mul(100) / output_to_input
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.reserved_output > 0,
            "A plan must reserve output capacity"
        );
        ensure!(
            self.safety_headroom > 0,
            "A plan must reserve safety headroom"
        );
        let reserved = self
            .reserved_output
            .saturating_add(self.safety_headroom)
            .saturating_add(self.protocol_overhead);
        ensure!(
            self.context_window > reserved,
            "Model window {} cannot hold {} reserved tokens; choose a larger model",
            self.context_window,
            reserved
        );
        Ok(())
    }

    /// Input capacity left for context in every batch.
    pub fn available_input(&self) -> u32 {
        self.context_window
            .saturating_sub(self.reserved_output)
            .saturating_sub(self.safety_headroom)
            .saturating_sub(self.protocol_overhead)
    }
}

/// One paragraph of the chapter source. Paragraph boundaries are the smallest unit a batch
/// may split at: a passage is never cut, because a half sentence translates badly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage<'a> {
    pub index: u32,
    /// Byte range inside the captured chapter source.
    pub start: usize,
    pub end: usize,
    pub text: &'a str,
    pub estimated_tokens: u32,
}

/// Identity of how a source was divided. A plan resumed by a build whose segmenter
/// produces different boundaries must refuse rather than send different text.
pub fn segmentation_digest(passages: &[Passage<'_>]) -> String {
    let mut material = passages.len().to_string();
    for passage in passages {
        material.push_str(&format!("|{}:{}", passage.start, passage.end));
    }
    format!(
        "sha256:{}",
        crate::utilities::editorial::SnapshotId::for_text(&material).as_str()
    )
}

/// Segment on blank lines, preserving every byte of the source.
pub fn passages(source: &str) -> Vec<Passage<'_>> {
    let mut passages = Vec::new();
    let mut index = 0u32;
    let mut start = 0usize;
    let bytes = source.as_bytes();
    let mut position = 0usize;
    while position < bytes.len() {
        if bytes[position] == b'\n' {
            // A blank line is a paragraph boundary.
            let mut lookahead = position + 1;
            if lookahead < bytes.len() && bytes[lookahead] == b'\r' {
                lookahead += 1;
            }
            if lookahead < bytes.len() && bytes[lookahead] == b'\n' {
                let end = lookahead + 1;
                if start < end {
                    passages.push(Passage {
                        index,
                        start,
                        end,
                        text: &source[start..end],
                        estimated_tokens: estimate_tokens(&source[start..end]),
                    });
                    index += 1;
                }
                start = end;
                position = end;
                continue;
            }
        }
        position += 1;
    }
    if start < source.len() {
        passages.push(Passage {
            index,
            start,
            end: source.len(),
            text: &source[start..],
            estimated_tokens: estimate_tokens(&source[start..]),
        });
    }
    passages
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchSummary {
    pub index: u32,
    pub passage_start: u32,
    pub passage_end: u32,
    pub estimated_input_tokens: u32,
    pub reserved_output_tokens: u32,
}

/// Safe, inspectable account of what an operation would send. Counts and identities only:
/// no prompt text, no endpoints, no credentials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContextSummary {
    pub estimator: String,
    pub context_window: u32,
    pub reserved_output_per_batch: u32,
    pub safety_headroom: u32,
    pub protocol_overhead: u32,
    pub available_input: u32,
    pub instructions_tokens: u32,
    pub previous_accepted_tokens: u32,
    /// Input space the plan reserved for per-batch knowledge. A cap, decided before packing.
    pub knowledge_reserve_tokens: u32,
    pub passage_count: u32,
    pub included_neighbour_tokens: u32,
    pub omitted_neighbour_count: u32,
    pub batches: Vec<BatchSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum RefusalReason {
    /// Instructions or a required baseline alone exceed the input capacity.
    EssentialContextExceedsBudget {
        essential_tokens: u32,
        available_input: u32,
    },
    /// One paragraph cannot fit a whole batch.
    PassageExceedsBudget {
        passage: u32,
        passage_tokens: u32,
        available_input: u32,
    },
    /// The window leaves no room for context at all.
    WindowTooSmall { context_window: u32, reserved: u32 },
    /// Required context plus the declared knowledge reserve leaves no room for source.
    KnowledgeReserveExceedsBudget {
        required_tokens: u32,
        available_input: u32,
    },
    /// Active guidance alone needs more than one batch's knowledge allowance.
    KnowledgeExceedsReserve {
        knowledge_tokens: u32,
        allowance_tokens: u32,
    },
    /// The chapter has no translatable passages.
    EmptyChapter,
}

/// A refusal is a first-class outcome, never an error string the caller may ignore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContextRefusal {
    pub message: String,
    pub reason: RefusalReason,
    pub summary: ContextSummary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextRequest<'a> {
    pub budget: ContextBudget,
    /// Aim for this total input per batch. A larger unit may still fit on its own.
    pub preferred_input_tokens: Option<u32>,
    /// Frozen authorial instructions. Essential: never truncated.
    pub instructions: &'a str,
    /// The chapter source being translated. Essential, batched by passage.
    pub chapter_source: &'a str,
    /// The accepted baseline this work revises. Essential when present.
    pub previous_accepted: Option<&'a str>,
    /// Surrounding material, most relevant first. Elastic: included only as it fits.
    pub neighbours: &'a [&'a str],
    /// Input space reserved for the batch's selected knowledge. Elastic material with a
    /// declared cap: packing accounts for it before source, so selection can never overflow.
    pub knowledge_reserve_tokens: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedBatch {
    pub index: u32,
    pub passage_start: u32,
    pub passage_end: u32,
    pub estimated_input_tokens: u32,
    pub reserved_output_tokens: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextPlan {
    pub batches: Vec<PlannedBatch>,
    /// Neighbour text actually selected, in request order.
    pub selected_neighbours: Vec<usize>,
    pub summary: ContextSummary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assembly {
    Fits(ContextPlan),
    Refused(ContextRefusal),
}

/// Pack one text into batches. The translation planner's entry point; assessment supplies
/// aligned units to [`assemble_units`] instead.
pub fn assemble(request: &ContextRequest<'_>) -> Assembly {
    let units = single_units(request.chapter_source);
    assemble_units(request, &units)
}

/// Pack units into batches without ever splitting one or exceeding capacity. The packer never
/// learns which shape a unit holds: the rule is identical for single text and aligned pairs.
///
/// Units must be contiguous and ascending by [`PackUnit::index`]; the public constructors
/// (`single_units`, `aligned_units`) produce exactly that. A future producer that cannot promise
/// it must add an ascending check here rather than hand the packer a range that describes nothing.
pub fn assemble_units(request: &ContextRequest<'_>, units: &[PackUnit<'_>]) -> Assembly {
    pack_units(request, units, u32::MAX)
}

fn pack_units(request: &ContextRequest<'_>, units: &[PackUnit<'_>], source_limit: u32) -> Assembly {
    let budget = request.budget;
    if let Err(error) = budget.validate() {
        return Assembly::Refused(ContextRefusal {
            message: format!("{error:#}"),
            reason: RefusalReason::WindowTooSmall {
                context_window: budget.context_window,
                reserved: budget
                    .reserved_output
                    .saturating_add(budget.safety_headroom)
                    .saturating_add(budget.protocol_overhead),
            },
            summary: empty_summary(budget, request, units.len() as u32),
        });
    }

    let available = budget.available_input();
    let instructions_tokens = if request.instructions.trim().is_empty() {
        0
    } else {
        estimate_tokens(request.instructions)
    };
    let previous_tokens = request
        .previous_accepted
        .filter(|text| !text.trim().is_empty())
        .map(estimate_tokens)
        .unwrap_or(0);
    let essential = instructions_tokens.saturating_add(previous_tokens);

    // Knowledge is reserved before neighbours and source so the selector can never be handed
    // more space than the request has left.
    let knowledge_reserve = request.knowledge_reserve_tokens;
    let (selected_neighbours, included_neighbour_tokens) = select_neighbours(
        request.neighbours,
        available
            .saturating_sub(essential)
            .saturating_sub(knowledge_reserve),
    );
    let neighbour_tokens = included_neighbour_tokens;

    if units.is_empty() {
        return Assembly::Refused(ContextRefusal {
            message: "This chapter has no translatable passages; nothing was sent.".into(),
            reason: RefusalReason::EmptyChapter,
            summary: ContextSummary {
                included_neighbour_tokens: neighbour_tokens,
                omitted_neighbour_count: request.neighbours.len() as u32,
                ..empty_summary(budget, request, units.len() as u32)
            },
        });
    }

    let per_batch_essential = essential.saturating_add(neighbour_tokens);
    if per_batch_essential >= available {
        return Assembly::Refused(ContextRefusal {
            message: format!(
                "Frozen instructions and required baseline need {per_batch_essential} tokens but \
                 only {available} fit. Nothing is truncated automatically: shorten the \
                 instructions, or choose a model with a larger window."
            ),
            reason: RefusalReason::EssentialContextExceedsBudget {
                essential_tokens: per_batch_essential,
                available_input: available,
            },
            summary: ContextSummary {
                included_neighbour_tokens: neighbour_tokens,
                omitted_neighbour_count: (request.neighbours.len() - selected_neighbours.len())
                    as u32,
                ..empty_summary(budget, request, units.len() as u32)
            },
        });
    }

    let with_reserve = per_batch_essential.saturating_add(knowledge_reserve);
    if with_reserve >= available {
        return Assembly::Refused(ContextRefusal {
            message: format!(
                "Frozen instructions, required baseline and the {knowledge_reserve}-token \
                 knowledge reserve need {with_reserve} tokens but only {available} fit. Disable \
                 knowledge entries, shorten the instructions, or choose a model with a larger \
                 window; nothing is shortened automatically."
            ),
            reason: RefusalReason::KnowledgeReserveExceedsBudget {
                required_tokens: with_reserve,
                available_input: available,
            },
            summary: ContextSummary {
                included_neighbour_tokens: neighbour_tokens,
                omitted_neighbour_count: (request.neighbours.len() - selected_neighbours.len())
                    as u32,
                ..empty_summary(budget, request, units.len() as u32)
            },
        });
    }

    // Every accepted batch also pays the protocol overhead, and that cost is part of the
    // available input. Reserving it here is what keeps a plan from being accepted at the
    // input ceiling and then overflowing the answer budget by exactly one protocol header.
    let fixed_input = with_reserve.saturating_add(budget.protocol_overhead);
    let capacity = available.saturating_sub(fixed_input).min(source_limit);
    let preferred_capacity = request
        .preferred_input_tokens
        .unwrap_or(available)
        .min(available)
        .saturating_sub(fixed_input)
        .min(capacity);
    let mut batches: Vec<PlannedBatch> = Vec::new();
    let mut current_start = 0u32;
    let mut current_tokens = 0u32;

    for unit in units {
        if unit.estimated_tokens() > capacity {
            return Assembly::Refused(ContextRefusal {
                message: format!(
                    "Passage {} needs {} tokens but a batch has only {} left after required \
                     context. Nothing is split or dropped automatically: split the paragraph in \
                     the source, or choose a model with a larger window.",
                    unit.index(),
                    unit.estimated_tokens(),
                    capacity
                ),
                reason: RefusalReason::PassageExceedsBudget {
                    passage: unit.index(),
                    passage_tokens: unit.estimated_tokens(),
                    available_input: capacity,
                },
                summary: ContextSummary {
                    passage_count: units.len() as u32,
                    included_neighbour_tokens: neighbour_tokens,
                    omitted_neighbour_count: (request.neighbours.len() - selected_neighbours.len())
                        as u32,
                    ..empty_summary(budget, request, units.len() as u32)
                },
            });
        }
        if current_tokens.saturating_add(unit.estimated_tokens()) > preferred_capacity
            && unit.index() > current_start
        {
            batches.push(batch(
                current_start,
                unit.index(),
                current_tokens,
                with_reserve,
                budget,
            ));
            current_start = unit.index();
            current_tokens = 0;
        }
        current_tokens = current_tokens.saturating_add(unit.estimated_tokens());
    }
    batches.push(batch(
        current_start,
        units.len() as u32,
        current_tokens,
        with_reserve,
        budget,
    ));

    for (index, planned) in batches.iter_mut().enumerate() {
        planned.index = index as u32;
    }

    let summary = ContextSummary {
        estimator: ESTIMATOR.into(),
        context_window: budget.context_window,
        reserved_output_per_batch: budget.reserved_output,
        safety_headroom: budget.safety_headroom,
        protocol_overhead: budget.protocol_overhead,
        available_input: available,
        instructions_tokens,
        previous_accepted_tokens: previous_tokens,
        knowledge_reserve_tokens: knowledge_reserve,
        passage_count: units.len() as u32,
        included_neighbour_tokens: neighbour_tokens,
        omitted_neighbour_count: (request.neighbours.len() - selected_neighbours.len()) as u32,
        batches: batches
            .iter()
            .map(|batch| BatchSummary {
                index: batch.index,
                passage_start: batch.passage_start,
                passage_end: batch.passage_end,
                estimated_input_tokens: batch.estimated_input_tokens,
                reserved_output_tokens: batch.reserved_output_tokens,
            })
            .collect(),
    };

    Assembly::Fits(ContextPlan {
        batches,
        selected_neighbours,
        summary,
    })
}

fn batch(
    start: u32,
    end: u32,
    passage_tokens: u32,
    per_batch_essential: u32,
    budget: ContextBudget,
) -> PlannedBatch {
    PlannedBatch {
        index: 0,
        passage_start: start,
        passage_end: end,
        estimated_input_tokens: per_batch_essential
            .saturating_add(passage_tokens)
            .saturating_add(budget.protocol_overhead),
        reserved_output_tokens: budget.reserved_output,
    }
}

fn empty_summary(
    budget: ContextBudget,
    request: &ContextRequest<'_>,
    unit_count: u32,
) -> ContextSummary {
    ContextSummary {
        estimator: ESTIMATOR.into(),
        context_window: budget.context_window,
        reserved_output_per_batch: budget.reserved_output,
        safety_headroom: budget.safety_headroom,
        protocol_overhead: budget.protocol_overhead,
        available_input: budget.available_input(),
        instructions_tokens: if request.instructions.trim().is_empty() {
            0
        } else {
            estimate_tokens(request.instructions)
        },
        previous_accepted_tokens: request
            .previous_accepted
            .filter(|text| !text.trim().is_empty())
            .map(estimate_tokens)
            .unwrap_or(0),
        knowledge_reserve_tokens: request.knowledge_reserve_tokens,
        passage_count: unit_count,
        included_neighbour_tokens: 0,
        omitted_neighbour_count: request.neighbours.len() as u32,
        batches: Vec::new(),
    }
}

/// Elastic material is selected greedily in request order until nothing else fits. The
/// caller supplies relevance order; this function never decides literary relevance.
fn select_neighbours(neighbours: &[&str], capacity: u32) -> (Vec<usize>, u32) {
    let mut selected = Vec::new();
    let mut used = 0u32;
    for (index, text) in neighbours.iter().enumerate() {
        if text.trim().is_empty() {
            continue;
        }
        let tokens = estimate_tokens(text);
        if used.saturating_add(tokens) > capacity {
            break;
        }
        used = used.saturating_add(tokens);
        selected.push(index);
    }
    (selected, used)
}

#[cfg(test)]
mod budget_policy_tests {
    use super::*;

    #[test]
    fn a_knowledge_review_keeps_the_declared_window_for_input() {
        for effort in [
            ReasoningEffort::None,
            ReasoningEffort::Low,
            ReasoningEffort::Medium,
            ReasoningEffort::High,
        ] {
            let budget = ContextBudget::for_knowledge_review_window(Some(1_000_000), effort);
            assert_eq!(budget.context_window, 1_000_000);
            assert!(
                budget.available_input() > 900_000,
                "{effort:?} review left only {} input tokens",
                budget.available_input()
            );
            let answer = budget.reserved_output
                * (100 - ContextBudget::reasoning_share_percent(effort))
                / 100;
            assert!(
                answer >= 4_000,
                "{effort:?} review left only {answer} answer tokens"
            );
        }
    }

    #[test]
    fn a_declared_window_never_packs_more_input_than_the_output_reservation_can_answer() {
        for declared in [4_000, 8_000, 16_384, 128_000, 1_000_000] {
            let budget = ContextBudget::for_window(Some(declared), ReasoningEffort::None);
            budget.validate().unwrap();
            assert!(
                budget.context_window <= declared,
                "a budget must never claim more window than the model declares"
            );
            let answer_tokens = budget.reserved_output
                * (100 - ContextBudget::reasoning_share_percent(ReasoningEffort::None))
                / 100;
            assert!(
                budget.available_input() * ContextBudget::OUTPUT_TO_INPUT_PERCENT / 100
                    <= answer_tokens,
                "declared {declared}: input {} needs more answer room than {answer_tokens}",
                budget.available_input()
            );
        }
    }

    #[test]
    fn a_million_token_window_does_not_produce_a_million_token_batch() {
        let budget = ContextBudget::for_window(Some(1_000_000), ReasoningEffort::High);
        assert_eq!(budget.reserved_output, 32_768);
        assert!(
            budget.available_input() < 25_000,
            "the batch is bounded by what can be answered, not by the window: {}",
            budget.available_input()
        );
        // Still a large batch — a long chapter in a handful of pieces — just not a million tokens.
        assert!(budget.available_input() > 4_000);
    }

    #[test]
    fn an_undeclared_window_uses_the_documented_fallback() {
        let budget = ContextBudget::for_window(None, ReasoningEffort::None);
        assert_eq!(budget.context_window, budget.context_window.min(128_000));
        assert!(budget.available_input() > 0);
        budget.validate().unwrap();
    }
}
