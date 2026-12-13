use super::*;

#[test]
fn finds_the_hyphen_of_a_romanian_bind() {
    // "să-l": s is one byte, ă is two, so the hyphen starts at byte 3.
    assert_eq!(no_break_spans("să-l"), vec![3..4]);
}

#[test]
fn keeps_utf8_byte_offsets_usable_for_slicing() {
    let text = "nimeni nu a îndrăznit să-l străbată";
    let spans = no_break_spans(text);
    assert_eq!(spans.len(), 1);
    assert_eq!(&text[spans[0].clone()], "-");
}

#[test]
fn finds_every_internal_hyphen_in_a_paragraph() {
    assert_eq!(
        no_break_spans("să-l dintr-o lume să-i spună"),
        vec![3..4, 11..12, 22..23]
    );
}

#[test]
fn treats_the_typographic_hyphen_like_the_ascii_one() {
    // U+2010 is three bytes long; it breaks exactly like the ASCII hyphen.
    assert_eq!(no_break_spans("a\u{2010}b"), vec![1..4]);
}

#[test]
fn ignores_hyphens_that_are_not_inside_a_word() {
    for text in ["- leading", "trailing -", "a - b", "a-", "-b", "– dash"] {
        assert!(
            no_break_spans(text).is_empty(),
            "unexpected spans for {text:?}: {:?}",
            no_break_spans(text)
        );
    }
}

#[test]
fn ignores_dashes_that_are_not_hyphens() {
    // En and em dashes are break opportunities of their own; this rule is
    // about hyphens only.
    for text in ["a\u{2013}b", "a\u{2014}b", "a\u{2011}b"] {
        assert!(no_break_spans(text).is_empty(), "{text:?}");
    }
}

#[test]
fn returns_nothing_for_text_without_hyphens() {
    assert!(no_break_spans("").is_empty());
    assert!(no_break_spans("Ea nu își mai dorește propriul nume.").is_empty());
}

#[test]
fn keeps_a_numeric_range_together_like_any_other_token() {
    // A range is one unspaced token, so it follows the same rule. Treating
    // digits as an exception is a policy change, not an accident.
    assert_eq!(no_break_spans("anii 2020-2021"), vec![9..10]);
}

#[test]
fn the_policy_list_names_only_the_blurb() {
    // The list itself is the API: the adapter iterates it, so a field enters or
    // leaves scope by editing one line.
    assert_eq!(NO_BREAK_FIELDS, &["Blurb"]);
}
