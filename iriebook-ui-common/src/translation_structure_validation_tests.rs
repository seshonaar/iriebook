use super::{StructureValidationChapter, byte_range, validate};

fn chapter(id: &str, text: &str) -> StructureValidationChapter {
    StructureValidationChapter {
        id: id.into(),
        text: text.into(),
    }
}

fn utf16_len(text: &str) -> u32 {
    text.encode_utf16().count() as u32
}

#[test]
fn balanced_saved_chapters_have_no_issues() {
    let view = validate(
        &[
            chapter("c1", "“Clean.”\n"),
            chapter("c2", "She said \"hello\".\n"),
        ],
        Some("en"),
    );
    assert_eq!(view.provider, "quote");
    assert!(view.issues.is_empty());
}

#[test]
fn orphan_curly_closing_quote_maps_to_its_chapter_and_utf16_range() {
    let prefix = "😀 So clear off!";
    let view = validate(
        &[
            chapter("c1", "“Clean.”\n"),
            chapter("c2", &format!("{prefix}”\n")),
        ],
        Some("en"),
    );
    assert_eq!(view.issues.len(), 1);
    let issue = &view.issues[0];
    assert_eq!(issue.chapter, "c2");
    assert_eq!(issue.kind, "double_closing");
    assert_eq!(issue.mark, "”");
    assert_eq!(issue.line, 1);
    assert_eq!(issue.start, utf16_len(prefix));
    assert_eq!(issue.end, issue.start + 1);
    assert!(issue.context.contains("So clear off!"));
}

#[test]
fn orphan_straight_closing_quote_maps_to_its_chapter() {
    let view = validate(&[chapter("c1", "So clear off!\"\n")], Some("en"));
    assert_eq!(view.issues.len(), 1);
    assert_eq!(view.issues[0].chapter, "c1");
    assert_eq!(view.issues[0].kind, "double_closing");
    assert_eq!(view.issues[0].mark, "\"");
}

#[test]
fn single_orphan_is_reported_only_when_the_language_balances_single_dialogue() {
    let chapters = [chapter("c1", "She said 'hello\n")];

    let balanced = validate(&chapters, Some("en"));
    assert_eq!(balanced.issues.len(), 1);
    assert_eq!(balanced.issues[0].kind, "single_opening");

    let preserved = validate(&chapters, Some("fr"));
    assert!(preserved.issues.is_empty());
}

#[test]
fn unbalanced_generic_double_quotes_are_still_reported() {
    let view = validate(&[chapter("c1", "“Hello\n")], None);
    assert_eq!(view.issues.len(), 1);
    assert_eq!(view.issues[0].kind, "double_opening");
}

#[test]
fn low_opening_and_high_closing_pairs_are_clean_for_german_and_romanian() {
    let german = validate(&[chapter("c1", "Er sagte „Hallo“ und ging.\n")], Some("de"));
    assert!(german.issues.is_empty());

    let romanian = validate(&[chapter("c1", "Ea spuse „Bună“ și plecă.\n")], Some("ro"));
    assert!(romanian.issues.is_empty());
}

#[test]
fn issues_keep_publication_and_text_order() {
    let view = validate(
        &[
            chapter("c1", "“One.”\n\nSo clear off!\"\n"),
            chapter("c2", "*Words*,” he said.\n"),
        ],
        Some("en"),
    );
    assert_eq!(
        view.issues
            .iter()
            .map(|issue| issue.chapter.as_str())
            .collect::<Vec<_>>(),
        vec!["c1", "c2"]
    );
}

#[test]
fn orphan_closing_quote_suggests_an_opening_at_the_paragraph_start() {
    let view = validate(
        &[chapter(
            "c1",
            "First paragraph.\n\n*Words are like smoke*,” he replied.\n",
        )],
        Some("en"),
    );
    let correction = view.issues[0]
        .correction
        .as_ref()
        .expect("suggested correction");
    assert_eq!(correction.kind, "insert_opening");
    assert_eq!(correction.text, "“");
    assert_eq!(correction.start, utf16_len("First paragraph.\n\n"));
    assert_eq!(correction.end, correction.start);
}

#[test]
fn orphan_opening_quote_suggests_a_closing_at_the_paragraph_end() {
    let text = "“Hello, she said.\n";
    let view = validate(&[chapter("c1", text)], Some("en"));
    let correction = view.issues[0]
        .correction
        .as_ref()
        .expect("suggested correction");
    assert_eq!(correction.kind, "insert_closing");
    assert_eq!(correction.text, "”");
    assert_eq!(correction.start, utf16_len("“Hello, she said."));
    assert_eq!(correction.end, correction.start);
}

#[test]
fn straight_orphan_suggests_a_straight_repair() {
    let view = validate(&[chapter("c1", "So clear off!\"\n")], Some("en"));
    let correction = view.issues[0]
        .correction
        .as_ref()
        .expect("suggested correction");
    assert_eq!(correction.kind, "insert_opening");
    assert_eq!(correction.text, "\"");
}

#[test]
fn empty_edition_has_no_issues() {
    let view = validate(&[], Some("en"));
    assert!(view.issues.is_empty());
}

#[test]
fn converts_utf16_offsets_around_non_bmp_characters() {
    let text = "😀 A “quote”";
    let (start, end) = byte_range(text, 3, 4).unwrap();
    assert_eq!(&text[start..end], "A");
}

#[test]
fn accepts_insertion_ranges_at_both_edges() {
    assert_eq!(byte_range("abc", 0, 0), Some((0, 0)));
    assert_eq!(byte_range("abc", 3, 3), Some((3, 3)));
}

#[test]
fn rejects_reversed_split_or_out_of_bounds_ranges() {
    assert_eq!(byte_range("😀", 1, 0), None);
    assert_eq!(byte_range("😀", 1, 1), None);
    assert_eq!(byte_range("abc", 4, 4), None);
}
