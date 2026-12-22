use iriebook::engines::text_processing::markdown_transform::MarkdownTransformer;
use iriebook::engines::traits::MarkdownTransformEngine;

fn transform(input: &str) -> String {
    MarkdownTransformer.transform(input).unwrap()
}

#[test]
fn h2_h3_pair_becomes_chapter_subtitle() {
    let result = transform("## Chapter 1\n\n### The Beginning\n\nFirst paragraph.");

    assert!(result.contains("# Chapter 1"));
    assert!(result.contains("<p class=\"subtitle\">The Beginning</p>"));
    assert!(!result.contains("### The Beginning"));
    assert!(!result.contains("dedication"));
}

#[test]
fn italic_h3_pair_becomes_subtitle_not_dedication() {
    let result = transform("## CHAPTER ONE\n\n### *NORTHLAKE*\n\nRain rattled.");

    assert!(result.contains("# CHAPTER ONE"));
    assert!(result.contains("<p class=\"subtitle\">NORTHLAKE</p>"));
    assert!(!result.contains("<em>NORTHLAKE</em>"));
    assert!(!result.contains("dedication"));
    assert!(!result.contains("### *NORTHLAKE*"));
}

#[test]
fn standalone_italic_h3_still_becomes_dedication() {
    let result = transform("### *For my family*\n\n## Chapter 1\n\nText.");

    assert!(result.contains("# {.dedication-page .unnumbered .unlisted}"));
    assert!(result.contains("<em>For my family</em>"));
    assert!(!result.contains("<p class=\"subtitle\">For my family</p>"));
}

#[test]
fn only_the_first_immediate_h3_is_the_subtitle() {
    let result = transform(
        "## Chapter 1\n\n### The Beginning\n\nFirst paragraph.\n\n### Later Section\n\nMore text.",
    );

    assert!(result.contains("<p class=\"subtitle\">The Beginning</p>"));
    assert!(result.contains("### Later Section"));
    assert_eq!(result.matches("<p class=\"subtitle\">").count(), 1);
}

#[test]
fn anchored_h3_after_h2_stays_structural() {
    let result =
        transform("## []{#ch1}ONE\n\n### THE RISE OF AUTOMATION {#ch1_rise}\n\nFirst paragraph.");

    assert!(!result.contains("<p class=\"subtitle\">"));
    assert!(result.contains("### THE RISE OF AUTOMATION {#ch1_rise}"));
}

#[test]
fn inline_anchored_h3_after_h2_stays_structural() {
    let result =
        transform("## []{#ch2}TWO\n\n### []{#ch2_rise}THE RISE OF AUTOMATION\n\nFirst paragraph.");

    assert!(!result.contains("<p class=\"subtitle\">"));
    assert!(result.contains("### []{#ch2_rise}THE RISE OF AUTOMATION"));
}

#[test]
fn dash_subtitle_takes_precedence_over_a_following_h3() {
    let result =
        transform("## Chapter 1 - The Beginning\n\n### Nearby Section\n\nFirst paragraph.");

    assert!(result.contains("<p class=\"subtitle\">The Beginning</p>"));
    assert!(result.contains("### Nearby Section"));
    assert_eq!(result.matches("<p class=\"subtitle\">").count(), 1);
}

#[test]
fn h3_subtitle_allows_sentence_punctuation() {
    let result = transform("## Chapter 1\n\n### The Beginning, Part One\n\nFirst paragraph.");

    assert!(result.contains("<p class=\"subtitle\">The Beginning, Part One</p>"));
}
