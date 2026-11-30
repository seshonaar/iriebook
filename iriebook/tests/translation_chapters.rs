use iriebook::engines::translation::chapters::{detect_sections, reconcile_sections};
use iriebook::utilities::translation_chapters::{ChapterId, ChapterRecord, SectionKind};

fn records(text: &str) -> Vec<ChapterRecord> {
    detect_sections(text)
        .unwrap()
        .into_iter()
        .map(|section| ChapterRecord {
            id: ChapterId::new(),
            kind: section.kind,
            heading: section.heading,
            source: text[section.range].to_owned(),
            body: text[section.body_range].to_owned(),
        })
        .collect()
}

#[test]
fn opening_and_h2_sections_preserve_exact_utf8_crlf_manuscript() {
    let text = "# Carte\r\n\r\nPrefață.\r\n\r\n## Unu\r\n\r\nSalut 🌴.\r\n\r\n## Doi\r\nFinal.\r\n";
    let sections = detect_sections(text).unwrap();
    assert_eq!(sections.len(), 3);
    assert_eq!(sections[0].kind, SectionKind::Opening);
    assert_eq!(sections[1].heading.as_deref(), Some("Unu"));
    assert_eq!(sections[2].heading.as_deref(), Some("Doi"));
    let reconstructed: String = sections.iter().map(|s| &text[s.range.clone()]).collect();
    assert_eq!(reconstructed, text);
    assert!(text[sections[1].body_range.clone()].contains("Salut 🌴."));
}

#[test]
fn no_h2_including_empty_manuscript_is_one_whole_section() {
    for text in ["", "\n", "# Title\n\nText\n### Subsection\nMore"] {
        let sections = detect_sections(text).unwrap();
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].kind, SectionKind::WholeManuscript);
        assert_eq!(&text[sections[0].range.clone()], text);
    }
}

#[test]
fn markdown_contexts_do_not_create_spurious_chapters() {
    let text = "---\ntitle: Example\nnotes: |\n  ## Not a chapter\n---\n\n```md\n## Fenced\n```\n\n~~~\n## Also fenced\n~~~\n\n    ## Indented code\n\n> ## Quoted\n\n- ## Listed\n\n<!--\n## Comment\n-->\n\n## Real\nText\n";
    let sections = detect_sections(text).unwrap();
    assert_eq!(sections.len(), 2);
    assert_eq!(sections[1].heading.as_deref(), Some("Real"));
}

#[test]
fn recognizes_setext_h2_and_inline_heading_text() {
    let text = "A *literary* chapter\n--------------------\n\nText\n\n## Another `title` ##\nEnd\n";
    let sections = detect_sections(text).unwrap();
    assert_eq!(sections.len(), 2);
    assert_eq!(sections[0].heading.as_deref(), Some("A literary chapter"));
    assert_eq!(sections[1].heading.as_deref(), Some("Another title"));
    assert_eq!(sections[0].kind, SectionKind::Chapter);
}

#[test]
fn leading_blank_lines_are_retained_without_an_empty_opening_section() {
    let text = "\n\n## First\nBody\n";
    let sections = detect_sections(text).unwrap();
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].range.start, 0);
    assert_eq!(&text[sections[0].range.clone()], text);
}

#[test]
fn conflict_markers_block_detection_but_fenced_examples_are_allowed() {
    assert!(detect_sections("## Title\n<<<<<<< ours\nA\n=======\nB\n>>>>>>> theirs\n").is_err());
    assert!(
        detect_sections("## Title\n```\n<<<<<<< example\n=======\n>>>>>>> example\n```\n").is_ok()
    );
}

#[test]
fn initial_detection_allocates_distinct_stable_ids() {
    let result = reconcile_sections(&[], "## One\nA\n\n## Two\nB\n").unwrap();
    assert_eq!(result.chapters.len(), 2);
    assert_ne!(result.chapters[0].id, result.chapters[1].id);
    assert!(result.unresolved_previous.is_empty());
    assert!(result.unresolved_sections.is_empty());
}

#[test]
fn heading_rename_and_reorder_retain_ids_by_unique_body_evidence() {
    let old = records("## One\nAlpha\n\n## Two\nBeta\n\n");
    let result = reconcile_sections(
        &old,
        "## Second renamed\nBeta\n\n## First renamed\nAlpha\n\n",
    )
    .unwrap();
    assert_eq!(result.chapters[0].id, old[1].id);
    assert_eq!(result.chapters[1].id, old[0].id);
    assert!(result.unresolved_previous.is_empty());
}

#[test]
fn unique_unchanged_chapters_survive_insertion_and_deletion() {
    let old = records("## One\nAlpha\n\n## Two\nBeta\n\n");
    let added = reconcile_sections(
        &old,
        "## New\nNew body\n\n## One\nAlpha\n\n## Two\nBeta\n\n",
    )
    .unwrap();
    assert_eq!(added.chapters[1].id, old[0].id);
    assert_eq!(added.chapters[2].id, old[1].id);
    assert!(added.unresolved_sections.is_empty());
    let removed = reconcile_sections(&old, "## Two\nBeta\n\n").unwrap();
    assert_eq!(removed.chapters[0].id, old[1].id);
    assert_eq!(removed.unresolved_previous, vec![old[0].id]);
}

#[test]
fn unchanged_heading_with_changed_body_requires_confirmation_not_a_guess() {
    let old = records("## One\nAlpha\n");
    let result = reconcile_sections(&old, "## One\nA completely different passage\n").unwrap();
    assert!(result.chapters.is_empty());
    assert_eq!(result.unresolved_previous, vec![old[0].id]);
    assert_eq!(result.unresolved_sections.len(), 1);
}

#[test]
fn splits_and_merges_do_not_reuse_an_old_id_by_heading_or_position() {
    let old = records("## One\nAlpha\n\nBeta\n");
    let split = reconcile_sections(&old, "## One\nAlpha\n\n## Two\nBeta\n").unwrap();
    assert!(split.chapters.is_empty());
    assert_eq!(split.unresolved_previous, vec![old[0].id]);
    assert_eq!(split.unresolved_sections.len(), 2);
    let previous = records("## One\nAlpha\n\n## Two\nBeta\n");
    let merged = reconcile_sections(&previous, "## One\nAlpha\n\nBeta\n").unwrap();
    assert!(merged.chapters.is_empty());
    assert_eq!(merged.unresolved_previous.len(), 2);
    assert_eq!(merged.unresolved_sections.len(), 1);
}

#[test]
fn duplicate_sections_are_ambiguous_not_matched_by_array_index() {
    let old = records("## Same\nSame body\n\n## Same\nSame body\n\n");
    let result = reconcile_sections(&old, "## Same\nSame body\n\n## Same\nSame body\n\n").unwrap();
    assert!(result.chapters.is_empty());
    assert_eq!(result.unresolved_previous.len(), 2);
    assert_eq!(result.unresolved_sections.len(), 2);
}

#[test]
fn exact_heading_evidence_distinguishes_identical_bodies_before_rename_matching() {
    let old = records("## One\nSame\n\n## Two\nSame\n\n");
    let result = reconcile_sections(&old, "## Two\nSame\n\n## Renamed\nSame\n\n").unwrap();
    assert_eq!(result.chapters[0].id, old[1].id);
    assert_eq!(result.chapters[1].id, old[0].id);
}

#[test]
fn empty_chapters_never_match_on_empty_body_alone() {
    let old = records("## One\n\n");
    let result = reconcile_sections(&old, "## Different\n\n").unwrap();
    assert!(result.chapters.is_empty());
    assert_eq!(result.unresolved_sections.len(), 1);
}

#[test]
fn matching_requires_the_same_section_kind() {
    let old = records("Same text\n");
    let result = reconcile_sections(&old, "## New\nSame text\n").unwrap();
    assert!(result.chapters.is_empty());
    assert_eq!(result.unresolved_sections.len(), 1);
}

#[test]
fn invalid_duplicate_previous_ids_are_rejected() {
    let mut old = records("## One\nA\n\n## Two\nB\n");
    old[1].id = old[0].id;
    assert!(reconcile_sections(&old, "## One\nA\n\n## Two\nB\n").is_err());
}

#[test]
fn setext_h1_separator_is_not_mistaken_for_a_git_conflict() {
    let text = "Book title\n=======\n\nOpening\n\n## Chapter\nBody\n";
    let sections = detect_sections(text).unwrap();
    assert_eq!(sections.len(), 2);
    assert_eq!(sections[0].kind, SectionKind::Opening);
}

#[test]
fn nil_previous_identity_and_inconsistent_body_evidence_are_rejected() {
    let mut old = records("## One\nAlpha\n");
    old[0].id = serde_json::from_str("\"00000000-0000-0000-0000-000000000000\"").unwrap();
    assert!(reconcile_sections(&old, "## One\nAlpha\n").is_err());
    old[0].id = ChapterId::new();
    old[0].body = "Evidence from a different chapter".into();
    assert!(reconcile_sections(&old, "## One\nAlpha\n").is_err());
}

proptest::proptest! {
    #[test]
    fn detected_ranges_partition_arbitrary_markdown_losslessly(text in "(?s).{0,2000}") {
        if let Ok(sections) = detect_sections(&text) {
            let mut end = 0;
            for section in sections {
                proptest::prop_assert_eq!(section.range.start, end);
                proptest::prop_assert!(section.body_range.start >= section.range.start);
                proptest::prop_assert_eq!(section.body_range.end, section.range.end);
                proptest::prop_assert!(text.get(section.range.clone()).is_some());
                proptest::prop_assert!(text.get(section.body_range.clone()).is_some());
                end = section.range.end;
            }
            proptest::prop_assert_eq!(end, text.len());
        }
    }

    #[test]
    fn mixed_markdown_blocks_partition_without_gaps(
        blocks in proptest::collection::vec(
            proptest::sample::select(vec![
                "## Chapter\n\n",
                "# Title\n\n",
                "A *paragraph* with diacritics: ăâîșț 🌴.\n\n",
                "Setext\n------\n\n",
                "```markdown\n## Not a chapter\n```\n\n",
                "> ## Quoted heading\n\n",
                "    ## Code heading\n\n",
                "<!--\n## Comment heading\n-->\n\n",
            ]),
            0..50,
        )
    ) {
        let text = blocks.concat();
        let sections = detect_sections(&text).unwrap();
        let rebuilt: String = sections.iter().map(|s| &text[s.range.clone()]).collect();
        proptest::prop_assert_eq!(rebuilt, text);
    }
}
