//! Prompt policy for narrow source updates.
//!
//! The model sees only the listed source changes, the current working translation, and the
//! frozen guidance. It may propose edits that quote exact text from the working translation;
//! it never sees or supplies snapshots, spans, proposal identities, or coverage decisions.

use crate::{
    engines::translation::context_budget::estimate_tokens,
    resource_access::translation_provider::{Message, MessageRole},
    utilities::source_evolution::SourceChange,
};

pub use crate::utilities::source_update_proposal::SOURCE_UPDATE_PROMPT;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceUpdatePrompt<'a> {
    pub source_language: &'a str,
    pub target_language: &'a str,
    pub review_language: &'a str,
    pub instructions: &'a str,
    pub knowledge: &'a str,
    pub accepted: Option<&'a str>,
    pub working: &'a str,
    pub changes: &'a [SourceChange],
}

/// Counts the planner needs, derived from the exact prompt inputs rather than guessed.
/// Essential context excludes protocol overhead because `available_input()` already
/// subtracts it; the planner adds protocol overhead back into its per-batch estimate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceUpdateBudgetCounts {
    pub essential_input_tokens: u32,
    /// The prompt includes each change's own old/new text, which the planner counts as
    /// change tokens. There is no extra per-change surrounding context in this policy.
    pub per_change_context_tokens: u32,
}

pub fn budget_counts(prompt: &SourceUpdatePrompt<'_>) -> SourceUpdateBudgetCounts {
    let tokens = |text: &str| {
        if text.trim().is_empty() {
            0
        } else {
            estimate_tokens(text)
        }
    };
    SourceUpdateBudgetCounts {
        essential_input_tokens: tokens(prompt.instructions)
            .saturating_add(tokens(prompt.knowledge))
            .saturating_add(tokens(prompt.accepted.unwrap_or("")))
            .saturating_add(tokens(prompt.working)),
        per_change_context_tokens: 0,
    }
}

pub fn messages(prompt: &SourceUpdatePrompt<'_>) -> Vec<Message> {
    let mut system = format!(
        "You update an existing literary translation from {} into {} after its source changed. \
         Update only the affected translation spans and preserve everything unrelated.\n\nRules:\n\
         - Preserve meaning, voice, tone, setting and cultural identity. Translate idiomatically.\n\
         - Touch only text affected by the listed source changes. Do not rewrite unrelated text.\n\
         - Quote `target` exactly from the current working translation, and only text that \
           occurs exactly once there. If you cannot quote a unique target, omit that edit.\n\
         - Actions: `insert_before` or `insert_after` inserts `replacement` next to `target`; \
           `replace` replaces `target` with `replacement`; `delete` removes `target` and carries \
           no replacement.\n\
         - Use only the listed change ids. A change may be left unaddressed; never invent work \
           or force an edit.\n\
         - Write rationales in {}.\n\
         - Return strict JSON only, no prose and no code fences: \
           {{\"edits\":[{{\"change\":\"<listed change id>\",\"action\":\"insert_before|insert_after|replace|delete\",\
           \"target\":\"exact text from current working translation\",\"replacement\":\"inserted or replacement text\",\
           \"rationale\":\"why\"}}]}}. Omit `replacement` for `delete`.",
        prompt.source_language, prompt.target_language, prompt.review_language
    );
    if !prompt.instructions.trim().is_empty() {
        system.push_str("\n\nAuthorial guidance (binding, apply consistently):\n");
        system.push_str(prompt.instructions);
    }
    if !prompt.knowledge.trim().is_empty() {
        system.push_str("\n\nLearned knowledge from this edition (binding, apply consistently):\n");
        system.push_str(prompt.knowledge);
    }

    let mut user = String::new();
    user.push_str("Source language: ");
    user.push_str(prompt.source_language);
    user.push_str("\nTarget language: ");
    user.push_str(prompt.target_language);
    user.push_str("\n\nSource changes:\n");
    for change in prompt.changes {
        user.push_str(&format!(
            "\n[change {}] kind={}\n",
            change.id,
            change.kind.as_str()
        ));
        user.push_str("old source:\n<<<OLD\n");
        if change.old.text.is_empty() {
            user.push_str("(none)\n");
        } else {
            user.push_str(&change.old.text);
            if !change.old.text.ends_with('\n') {
                user.push('\n');
            }
        }
        user.push_str("OLD>>>\nnew source:\n<<<NEW\n");
        if change.new.text.is_empty() {
            user.push_str("(none)\n");
        } else {
            user.push_str(&change.new.text);
            if !change.new.text.ends_with('\n') {
                user.push('\n');
            }
        }
        user.push_str("NEW>>>\n");
    }

    user.push_str(
        "\nCurrent working translation (authoritative target for exact quotes):\n<<<WORKING\n",
    );
    user.push_str(prompt.working);
    if !prompt.working.ends_with('\n') {
        user.push('\n');
    }
    user.push_str("WORKING>>>\n");
    if let Some(accepted) = prompt.accepted.filter(|text| !text.trim().is_empty()) {
        user.push_str(
            "\nPreviously accepted translation (consistency only; quote the working text, not \
             this):\n<<<ACCEPTED\n",
        );
        user.push_str(accepted);
        if !accepted.ends_with('\n') {
            user.push('\n');
        }
        user.push_str("ACCEPTED>>>\n");
    }
    user.push_str(
        "\nReturn only the JSON object described in the system message. Quote `target` from the \
         current working translation above.",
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
