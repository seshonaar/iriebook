//! Prompt assembly: editorial policy rendered above the provider boundary.
//!
//! Adapters receive transport-neutral messages and render them into their own wire format.
//! Keeping assembly here means a new vendor needs no prompt knowledge, and improving the
//! prompt never touches an adapter.

use crate::{
    engines::traits::TranslationPromptEngine,
    engines::translation::protocol,
    resource_access::translation_provider::{Message, MessageRole},
};
use serde::{Deserialize, Serialize};

/// Everything one batch needs to be asked for. Frozen instructions and the accepted
/// baseline are included verbatim; nothing here is ever trimmed to fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatchPrompt<'a> {
    pub instructions: &'a str,
    /// Knowledge selected for this batch, already bounded by the plan's reserve. Bind, like
    /// instructions; empty means the plan selected none.
    pub knowledge: &'a str,
    pub source_language: &'a str,
    pub target_language: &'a str,
    pub previous_accepted: Option<&'a str>,
    pub neighbours: &'a [&'a str],
    pub passages: &'a [&'a str],
}

/// Stateless engine implementation.
#[derive(Debug, Default, Clone, Copy)]
pub struct PromptAssembler;

impl TranslationPromptEngine for PromptAssembler {
    fn messages(&self, prompt: &BatchPrompt<'_>) -> Vec<Message> {
        messages(prompt)
    }
}

/// Deterministic, vendor-neutral messages for one batch.
pub fn messages(prompt: &BatchPrompt<'_>) -> Vec<Message> {
    let mut system =
        String::from("You are a literary translator. Translate the supplied source passages into ");
    system.push_str(prompt.target_language);
    system.push_str(" from ");
    system.push_str(prompt.source_language);
    system.push_str(
        ".\n\nRules:\n\
         - Write idiomatic prose in the target language. Avoid copying source-language syntax or \
           idioms when they sound unnatural in the target language.\n\
         - Preserve meaning, voice, tone, setting and cultural identity. Recast phrasing and \
           sentence rhythm within each source line to recreate its effect on the reader, including \
           humor, tension, tenderness or surprise. Match shifts in register: let reflective or \
           philosophical passages retain their formal cadence and weight when the source reaches \
           for them. Do not flatten elevated diction into casual speech. Preserve deliberate \
           awkwardness or strangeness when it contributes to the effect.\n\
         - Keep the facts and events unchanged. Preserve what is implied, ambiguous or left unsaid.\n\
         - Keep Markdown structure, headings, lists, emphasis, links and image references intact.\n\
         - Never translate or alter URLs, identifiers, code, or footnotes' reference labels.\n\
         - Do not add, omit, explain, summarize or annotate anything.\n\
         - Translate each nonblank source line onto exactly one line. Do not wrap, split or merge \
           paragraph lines. Keep blank lines only where the source has them; they can mark scene breaks.",
    );
    if !prompt.instructions.trim().is_empty() {
        system.push_str("\n\nAuthorial guidance (binding, apply consistently):\n");
        system.push_str(prompt.instructions);
    }
    if !prompt.knowledge.trim().is_empty() {
        // Fixed prompt scaffolding, emitted only when a block exists. Its cost is owned by
        // ContextBudget::PROTOCOL_OVERHEAD, not by the knowledge reserve; the reserve bounds
        // the selected text alone.
        system.push_str("\n\nLearned knowledge from this edition (binding, apply consistently):\n");
        system.push_str(prompt.knowledge);
    }

    let mut user = String::new();
    if !prompt.neighbours.is_empty() {
        user.push_str("Surrounding material for context only (do not translate, do not repeat):\n");
        for neighbour in prompt.neighbours {
            user.push_str("---\n");
            user.push_str(neighbour);
            if !neighbour.ends_with('\n') {
                user.push('\n');
            }
        }
        user.push('\n');
    }
    if let Some(accepted) = prompt
        .previous_accepted
        .filter(|accepted| !accepted.trim().is_empty())
    {
        user.push_str(
            "Previously accepted wording for consistency (revise it, do not repeat it):\n---\n",
        );
        user.push_str(accepted);
        if !accepted.ends_with('\n') {
            user.push('\n');
        }
        user.push('\n');
    }
    user.push_str(&format!(
        "Translate each passage below. Return only the translated passages, keeping every {} \
         marker exactly where it is.\n",
        protocol::described()
    ));
    for (index, passage) in prompt.passages.iter().enumerate() {
        let number = index as u32 + 1;
        user.push('\n');
        user.push_str(&protocol::open(number));
        user.push('\n');
        user.push_str(passage);
        if !passage.ends_with('\n') {
            user.push('\n');
        }
        user.push_str(&protocol::close(number));
        user.push('\n');
    }

    vec![
        Message {
            role: MessageRole::System,
            content: system,
        },
        Message {
            role: MessageRole::User,
            content: user,
        },
    ]
}

/// Safe, inspectable description of what a batch prompt contains. Counts only, never text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromptSummary {
    pub passage_count: u32,
    pub instructions_chars: u32,
    pub knowledge_chars: u32,
    pub previous_accepted_chars: u32,
    pub neighbour_count: u32,
}

pub fn summary(prompt: &BatchPrompt<'_>) -> PromptSummary {
    PromptSummary {
        passage_count: prompt.passages.len() as u32,
        instructions_chars: prompt.instructions.chars().count() as u32,
        knowledge_chars: prompt.knowledge.chars().count() as u32,
        previous_accepted_chars: prompt
            .previous_accepted
            .map(|text| text.chars().count() as u32)
            .unwrap_or(0),
        neighbour_count: prompt.neighbours.len() as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt<'a>(passages: &'a [&'a str]) -> BatchPrompt<'a> {
        BatchPrompt {
            instructions: "Keep the narrator's irony.",
            knowledge: "",
            source_language: "ro",
            target_language: "en",
            previous_accepted: None,
            neighbours: &[],
            passages,
        }
    }

    #[test]
    fn passages_are_carried_verbatim_and_in_order() {
        let first = "Prima frază.\n";
        let second = "A doua **frază**.";
        let messages = messages(&prompt(&[first, second]));
        let user = &messages[1].content;
        let first_at = user.find(first.trim_end()).unwrap();
        let second_at = user.find(second).unwrap();
        assert!(first_at < second_at);
        assert!(user.contains("<<<PASSAGE 1>>>"));
        assert!(user.contains("<<<END PASSAGE 2>>>"));
    }

    #[test]
    fn guidance_and_baseline_are_included_verbatim() {
        let accepted = "Accepted wording.";
        let messages = messages(&BatchPrompt {
            previous_accepted: Some(accepted),
            ..prompt(&["Source."])
        });
        assert!(messages[0].content.contains("Keep the narrator's irony."));
        assert!(messages[1].content.contains(accepted));
    }

    #[test]
    fn knowledge_is_rendered_as_binding_and_never_when_empty() {
        let with = messages(&BatchPrompt {
            knowledge: "Authorial voice:\n- Dry wit.\n",
            ..prompt(&["Source."])
        });
        assert!(
            with[0]
                .content
                .contains("Learned knowledge from this edition (binding, apply consistently):")
        );
        assert!(with[0].content.contains("Dry wit."));
        let without = messages(&prompt(&["Source."]));
        assert!(!without[0].content.contains("Learned knowledge"));
    }

    #[test]
    fn assembly_is_deterministic() {
        let first = messages(&prompt(&["A.", "B."]));
        let second = messages(&prompt(&["A.", "B."]));
        assert_eq!(first, second);
    }

    #[test]
    fn the_summary_reports_shape_without_text() {
        let summary = summary(&BatchPrompt {
            previous_accepted: Some("abc"),
            ..prompt(&["A.", "B."])
        });
        assert_eq!(summary.passage_count, 2);
        assert_eq!(summary.previous_accepted_chars, 3);
        assert_eq!(summary.instructions_chars, 26);
        assert_eq!(summary.knowledge_chars, 0);
    }
}
