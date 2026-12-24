//! The assessment reviewer reads Markdown passages. Its policy must say so explicitly,
//! otherwise the model treats valid Markdown backslash escapes as stray characters.

use iriebook::engines::translation::assessment_prompt::{AssessmentPrompt, messages};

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
fn the_reviewer_is_told_that_both_passages_are_markdown() {
    let messages = messages(&prompt(&["Un nume."], &["A name."]));
    let system = &messages[0].content;
    let lowered = system.to_lowercase();
    assert!(
        lowered.contains("both the source and the translation are markdown"),
        "assessment policy should name the input format: {system}"
    );
    assert!(
        lowered.contains("backslash") && lowered.contains("escape"),
        "assessment policy should explain Markdown backslash escapes: {system}"
    );
    assert!(
        lowered.contains("not errors") && lowered.contains("do not report"),
        "assessment policy should forbid flagging valid Markdown escapes: {system}"
    );
}

#[test]
fn markdown_escapes_are_quoted_verbatim_for_the_reviewer() {
    let source = "Un text cu \\*nume\\* și \\[notă\\].";
    let translation = "A text with \\*name\\* and \\[note\\].";
    let messages = messages(&prompt(&[source], &[translation]));
    let user = &messages[1].content;
    assert!(user.contains(source));
    assert!(user.contains(translation));
}
