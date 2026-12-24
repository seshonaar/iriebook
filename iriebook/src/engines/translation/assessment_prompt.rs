//! Assessment prompt: the reviewer's policy rendered above the provider boundary.
//!
//! The model is asked only for findings. It never sees or supplies a snapshot, a span, a verdict
//! or coverage; those are the engine's facts. The prompt keeps the paired passages adjacent so a
//! finding can be about a real difference rather than a recalled one.

use crate::resource_access::translation_provider::{Message, MessageRole};

pub use crate::utilities::assessment::ASSESSMENT_PROMPT;

/// One batch to assess. Source and translation are aligned by position: item `n` of each slice is
/// the same passage, established before this prompt exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssessmentPrompt<'a> {
    pub source_language: &'a str,
    pub target_language: &'a str,
    /// Language the rationale must be written in, independent of the target language.
    pub review_language: &'a str,
    pub instructions: &'a str,
    pub knowledge: &'a str,
    pub source: &'a [&'a str],
    pub translation: &'a [&'a str],
}

/// Deterministic, vendor-neutral messages for one assessment batch.
pub fn messages(prompt: &AssessmentPrompt<'_>) -> Vec<Message> {
    let mut system = format!(
        "You are an independent reviewer of a literary translation from {} into {}. Assess the \
         translation against its source. You do not rewrite the text.\n\nRules:\n\
         - Both the source and the translation are Markdown. Assess the prose represented by \
           the Markdown: markup and valid backslash escapes (such as `\\*`, `\\_`, `\\[`, `\\]` \
           and `\\\\`) are formatting, not prose, and are not errors. Do not report valid \
           Markdown syntax or escapes, or suggest removing them, unless the escape changes the \
           meaning or is malformed.\n\
         - Quote the target exactly as it appears in the translation, and only text that occurs \
           exactly once in the batch. If you cannot quote a unique target, omit the finding.\n\
         - One finding per issue. Do not repeat the same issue for different passages.\n\
         - Categories: meaning (the sense changed), omission (source content missing), addition \
           (content not in the source), voice (authorial voice weakened or altered), terminology \
           (inconsistent with the supplied terminology), phrasing (unnatural target-language \
           wording).\n\
         - Severity: minor (polish), major (meaning or voice noticeably affected), critical \
           (serious mistranslation or lost content).\n\
         - Write the rationale in {}.\n\
         - Return strict JSON only, no prose and no code fences: \
           {{\"findings\":[{{\"category\":\"meaning\",\"severity\":\"major\",\"target\":\"exact \
           quoted text\",\"rationale\":\"why\",\"suggestion\":\"optional corrected text\"}}]}}.\n\
         - If there is nothing to report, return {{\"findings\":[]}}. Never return a verdict, a \
           coverage state, a snapshot, or a span; those are recorded by the system.",
        prompt.source_language, prompt.target_language, prompt.review_language
    );
    if !prompt.instructions.trim().is_empty() {
        system.push_str("\n\nAuthorial guidance (binding, assess against it):\n");
        system.push_str(prompt.instructions);
    }
    if !prompt.knowledge.trim().is_empty() {
        system.push_str("\n\nLearned knowledge from this edition (binding, assess against it):\n");
        system.push_str(prompt.knowledge);
    }

    let mut user = String::from("Assess each source/translation pair below.\n");
    for (index, (source, translation)) in prompt.source.iter().zip(prompt.translation).enumerate() {
        let number = index + 1;
        user.push_str(&format!("\nPassage {number} source:\n{source}"));
        if !source.ends_with('\n') {
            user.push('\n');
        }
        user.push_str(&format!("Passage {number} translation:\n{translation}"));
        if !translation.ends_with('\n') {
            user.push('\n');
        }
    }
    user.push_str(
        "\nReturn only the JSON object described in the system message. Quote targets from the \
         translation text above.",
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

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt<'a>(source: &'a [&'a str], translation: &'a [&'a str]) -> AssessmentPrompt<'a> {
        AssessmentPrompt {
            source_language: "ro",
            target_language: "en",
            review_language: "en",
            instructions: "",
            knowledge: "",
            source,
            translation,
        }
    }

    #[test]
    fn pairs_are_adjacent_and_both_sides_are_present() {
        let messages = messages(&prompt(&["Unu.\n", "Doi.\n"], &["One.\n", "Two.\n"]));
        let user = &messages[1].content;
        let one = user.find("Passage 1 source:\nUnu.").unwrap();
        let one_translation = user.find("Passage 1 translation:\nOne.").unwrap();
        let two = user.find("Passage 2 source:\nDoi.").unwrap();
        assert!(one < one_translation && one_translation < two);
    }

    #[test]
    fn the_system_asks_for_json_and_never_for_a_verdict() {
        let messages = messages(&prompt(&["Unu."], &["One."]));
        let system = &messages[0].content;
        assert!(system.contains("strict JSON"));
        assert!(system.contains("\"findings\""));
        assert!(system.contains("Never return a verdict"));
        assert!(system.contains("exactly once"));
    }

    #[test]
    fn guidance_and_knowledge_are_binding_and_omitted_when_empty() {
        let base = messages(&prompt(&["Unu."], &["One."]));
        assert!(!base[0].content.contains("Authorial guidance"));
        assert!(!base[0].content.contains("Learned knowledge"));

        let mut with = prompt(&["Unu."], &["One."]);
        with.instructions = "Keep the irony.";
        with.knowledge = "Authorial voice:\n- Dry wit.\n";
        let messages = messages(&with);
        assert!(messages[0].content.contains("Keep the irony."));
        assert!(messages[0].content.contains("Dry wit."));
    }

    #[test]
    fn assembly_is_deterministic() {
        assert_eq!(
            messages(&prompt(&["Unu."], &["One."])),
            messages(&prompt(&["Unu."], &["One."]))
        );
    }
}
