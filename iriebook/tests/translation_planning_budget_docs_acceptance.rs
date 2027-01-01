//! Docs contract acceptance for translation planning budgets.

use std::{fs, path::Path};

fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn planning_budget_docs_document_reasoning_allowance_and_source_refusal() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let docs = collapsed(
        &fs::read_to_string(root.join("docs/translation-planning-budget.md"))
            .expect("read docs/translation-planning-budget.md"),
    );
    for expected in [
        "Reasoning effort is added on top of the useful answer reservation as an allowance, as a percentage of that reservation: `none` adds 5%, `minimal` adds 15%, `low` adds 50%, `medium` adds 65% and `high` adds 75%.",
        "The total completion reservation — useful answer plus reasoning allowance — is what the provider receives as `max_tokens`.",
        "Reasoning therefore consumes extra completion capacity and context-window room without shrinking the useful answer or the source a batch can carry.",
        "Paragraphs are never split by the planner: a passage ends only at a blank line.",
        "The limit comes from the useful answer reservation and output ratio, so choosing a model with a larger context window does not raise it; split the oversized paragraph in the source or choose a plan that reserves more useful output.",
        "Records written before the reasoning allowance was recorded load with a zero allowance; their recorded output reservation and planned batches are reused unchanged.",
    ] {
        assert!(
            docs.contains(expected),
            "docs/translation-planning-budget.md must document {expected:?}"
        );
    }
}
