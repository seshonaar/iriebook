//! Prompt policy for reviewed knowledge consolidation.
//!
//! The model sees the source, the accepted editorial result, the AI proposal that informed it
//! (when retained), the frozen manual instructions and the exact knowledge baseline. It may only
//! propose semantic changes in the schema below; identities, baseline revisions and decisions
//! belong to the engine and the reviewer.

use crate::{
    resource_access::translation_provider::{Message, MessageRole},
    utilities::translation_knowledge::{
        KnowledgeEntry, KnowledgeFile, KnowledgeKind, KnowledgeStatus,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnowledgeRevisionPrompt<'a> {
    pub source_language: &'a str,
    pub target_language: &'a str,
    pub review_language: &'a str,
    pub instructions: &'a str,
    pub knowledge: &'a KnowledgeFile,
    pub source: &'a str,
    pub proposal: Option<&'a str>,
    pub accepted: &'a str,
}

pub fn messages(prompt: &KnowledgeRevisionPrompt<'_>) -> Vec<Message> {
    let mut system = String::from(
        "You consolidate the learned knowledge of one literary translation edition. You are \
         given the source passage, the accepted translation after editorial review, the AI \
         proposal the editor began from when one was retained, the binding manual instructions, \
         and the current knowledge entries.\n\n\
         Rules:\n\
         - Propose only knowledge that will improve future chapters of this edition.\n\
         - Preserve meaning, voice, setting and cultural identity; never propose substantive \
           adaptation.\n\
         - Manual instructions are binding and are never rewritten or contradicted. If they \
           conflict with the existing knowledge, propose a knowledge change that resolves the \
           conflict in their favour.\n\
         - Prefer revising or merging an existing entry over adding a near-duplicate.\n\
         - Remove an entry only when the accepted result shows it is obsolete or wrong.\n\
         - Do not turn a one-off wording preference into a universal rule unless the accepted \
           result makes the reason clear.\n\
         - It is valid to return no changes. Do not invent work.\n\
         - Write rationales in ",
    );
    system.push_str(prompt.review_language);
    system.push_str(".\n\
         - Return only the JSON schema below, with no prose or Markdown fences.\n\n\
         Schema:\n\
         {\"changes\":[\
         {\"action\":\"add\",\"kind\":{\"category\":\"authorial_voice|world_fact|edition_guidance\",\"text\":\"...\"},\"rationale\":\"...\"},\
         {\"action\":\"add\",\"kind\":{\"category\":\"terminology\",\"source\":\"...\",\"preferred\":\"...\"},\"rationale\":\"...\"},\
         {\"action\":\"revise\",\"target\":\"<entry id>\",\"kind\":{...},\"rationale\":\"...\"},\
         {\"action\":\"merge\",\"keep\":\"<entry id>\",\"remove\":[\"<entry id>\"],\"kind\":{...},\"rationale\":\"...\"},\
         {\"action\":\"remove\",\"target\":\"<entry id>\",\"rationale\":\"...\"}\
         ]}\n\
         Every target, keep and remove id must be copied exactly from the existing knowledge \
         list. Do not target the same entry in more than one change.");

    if !prompt.instructions.trim().is_empty() {
        system.push_str("\n\nManual instructions (binding, verbatim):\n");
        system.push_str(prompt.instructions);
    }

    let mut user = String::new();
    user.push_str("Source language: ");
    user.push_str(prompt.source_language);
    user.push_str("\nTarget language: ");
    user.push_str(prompt.target_language);
    user.push_str("\n\nExisting knowledge entries:\n");
    if prompt.knowledge.entries.is_empty() {
        user.push_str("(none)\n");
    } else {
        for entry in &prompt.knowledge.entries {
            user.push_str(&render_entry(entry));
        }
    }

    user.push_str("\n\nSource passage:\n<<<SOURCE\n");
    user.push_str(prompt.source);
    if !prompt.source.ends_with('\n') {
        user.push('\n');
    }
    user.push_str("SOURCE>>>\n");

    match prompt
        .proposal
        .filter(|proposal| !proposal.trim().is_empty())
    {
        Some(proposal) => {
            user.push_str("\nAI proposal the editor began from (not binding):\n<<<PROPOSAL\n");
            user.push_str(proposal);
            if !proposal.ends_with('\n') {
                user.push('\n');
            }
            user.push_str("PROPOSAL>>>\n");
        }
        None => {
            user.push_str(
                "\nNo generated proposal was retained; learn from the accepted text and source.\n",
            );
        }
    }

    user.push_str("\nAccepted editorial translation (authoritative):\n<<<ACCEPTED\n");
    user.push_str(prompt.accepted);
    if !prompt.accepted.ends_with('\n') {
        user.push('\n');
    }
    user.push_str("ACCEPTED>>>\n");
    user.push_str(
        "\nReturn the consolidated change set as JSON. An empty changes array is a complete and \
         valid answer.\n",
    );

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

fn render_entry(entry: &KnowledgeEntry) -> String {
    let status = match entry.status {
        KnowledgeStatus::Active => "active",
        KnowledgeStatus::Disabled => "disabled",
    };
    let mut text = format!("- id: {}\n  status: {status}\n", entry.id);
    match &entry.kind {
        KnowledgeKind::AuthorialVoice(guidance) => {
            text.push_str("  category: authorial_voice\n  text: ");
            text.push_str(&guidance.text);
            text.push('\n');
        }
        KnowledgeKind::WorldFact(guidance) => {
            text.push_str("  category: world_fact\n  text: ");
            text.push_str(&guidance.text);
            text.push('\n');
        }
        KnowledgeKind::EditionGuidance(guidance) => {
            text.push_str("  category: edition_guidance\n  text: ");
            text.push_str(&guidance.text);
            text.push('\n');
        }
        KnowledgeKind::Terminology(terminology) => {
            text.push_str("  category: terminology\n  source: ");
            text.push_str(&terminology.source);
            text.push_str("\n  preferred: ");
            text.push_str(&terminology.preferred);
            text.push('\n');
        }
    }
    text.push_str("  rationale: ");
    text.push_str(&entry.rationale);
    text.push('\n');
    text
}

/// Safe, inspectable shape for a plan preview. Counts and characters only, never entry text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnowledgeRevisionPromptSummary {
    pub knowledge_entries: u32,
    pub active_entries: u32,
    pub instructions_chars: u32,
    pub source_chars: u32,
    pub proposal_chars: u32,
    pub accepted_chars: u32,
}

pub fn summary(prompt: &KnowledgeRevisionPrompt<'_>) -> KnowledgeRevisionPromptSummary {
    KnowledgeRevisionPromptSummary {
        knowledge_entries: prompt.knowledge.entries.len() as u32,
        active_entries: prompt.knowledge.active().count() as u32,
        instructions_chars: prompt.instructions.chars().count() as u32,
        source_chars: prompt.source.chars().count() as u32,
        proposal_chars: prompt
            .proposal
            .map(|text| text.chars().count() as u32)
            .unwrap_or(0),
        accepted_chars: prompt.accepted.chars().count() as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utilities::{translation::EditionId, translation_knowledge::Guidance};
    use chrono::Utc;

    fn entry(kind: KnowledgeKind) -> KnowledgeEntry {
        KnowledgeEntry::new(kind, "reviewed", Utc::now()).unwrap()
    }

    #[test]
    fn the_prompt_carries_entries_ids_and_both_texts() {
        let mut knowledge = KnowledgeFile::empty(EditionId::new());
        let voice = entry(KnowledgeKind::AuthorialVoice(Guidance {
            text: "Dry wit.".into(),
        }));
        knowledge.entries.push(voice.clone());
        let messages = messages(&KnowledgeRevisionPrompt {
            source_language: "ro",
            target_language: "en",
            review_language: "en",
            instructions: "Keep irony.",
            knowledge: &knowledge,
            source: "Sursă.",
            proposal: Some("Proposal."),
            accepted: "Accepted.",
        });
        assert!(messages[0].content.contains("Keep irony."));
        assert!(messages[0].content.contains("Manual instructions"));
        assert!(messages[1].content.contains(&voice.id.to_string()));
        assert!(messages[1].content.contains("Sursă."));
        assert!(messages[1].content.contains("Proposal."));
        assert!(messages[1].content.contains("Accepted."));
        assert!(messages[0].content.contains("\"changes\""));
    }

    #[test]
    fn an_empty_selection_is_a_complete_answer_and_omitted_proposal_is_named() {
        let knowledge = KnowledgeFile::empty(EditionId::new());
        let messages = messages(&KnowledgeRevisionPrompt {
            source_language: "ro",
            target_language: "en",
            review_language: "en",
            instructions: "",
            knowledge: &knowledge,
            source: "Sursă.",
            proposal: None,
            accepted: "Accepted.",
        });
        assert!(messages[1].content.contains("No generated proposal"));
        assert!(messages[1].content.contains("empty changes array"));
        assert!(
            !messages[0]
                .content
                .contains("Manual instructions (binding, verbatim):")
        );
    }

    #[test]
    fn disabled_entries_are_visible_without_becoming_binding() {
        let mut disabled = entry(KnowledgeKind::WorldFact(Guidance {
            text: "Old fact.".into(),
        }));
        disabled.status = KnowledgeStatus::Disabled;
        let mut knowledge = KnowledgeFile::empty(EditionId::new());
        knowledge.entries.push(disabled);
        let messages = messages(&KnowledgeRevisionPrompt {
            source_language: "ro",
            target_language: "en",
            review_language: "en",
            instructions: "",
            knowledge: &knowledge,
            source: "Sursă.",
            proposal: None,
            accepted: "Accepted.",
        });
        assert!(messages[1].content.contains("status: disabled"));
        assert_eq!(
            summary(&KnowledgeRevisionPrompt {
                source_language: "ro",
                target_language: "en",
                review_language: "en",
                instructions: "",
                knowledge: &knowledge,
                source: "Sursă.",
                proposal: None,
                accepted: "Accepted.",
            })
            .knowledge_entries,
            1
        );
    }
}
