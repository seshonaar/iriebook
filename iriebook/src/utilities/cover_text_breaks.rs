//! Line-breaking policy for merged cover text.
//!
//! DesignCraft offers a break after a hard hyphen whatever the paragraph's
//! hyphenation setting says, so a merged blurb can split a Romanian bind such
//! as "să-l" across two lines. This module names the hyphens that must not
//! break and the merge fields the rule applies to. It deals in byte ranges
//! only; a renderer turns them into its own commands.

use std::ops::Range;

/// Merge fields whose merged text must not break at a word-internal hyphen.
///
/// This is a policy list, not an algorithm switch. The blurb is the only field
/// carrying running prose today; titles, authors and series stay with the
/// design's own typography.
pub const NO_BREAK_FIELDS: &[&str] = &["Blurb"];

/// Byte ranges of the word-internal hyphens in `text`.
///
/// A hyphen is word-internal when the characters on both sides are not
/// whitespace, which is exactly where the break is unwanted. ASCII hyphens and
/// the typographic hyphen (U+2010) qualify; U+2011 is already a non-breaking
/// hyphen and en/em dashes keep their own break behaviour. A numeric range such
/// as `2020-2021` is one unit for this rule, like any other unspaced token.
pub fn no_break_spans(text: &str) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let mut previous: Option<char> = None;
    for (index, ch) in text.char_indices() {
        if is_hyphen(ch) {
            let left_is_word = previous.is_some_and(|before| !before.is_whitespace());
            let right_is_word = text[index + ch.len_utf8()..]
                .chars()
                .next()
                .is_some_and(|after| !after.is_whitespace());
            if left_is_word && right_is_word {
                spans.push(index..index + ch.len_utf8());
            }
        }
        previous = Some(ch);
    }
    spans
}

fn is_hyphen(ch: char) -> bool {
    matches!(ch, '-' | '\u{2010}')
}

#[cfg(test)]
#[path = "cover_text_breaks_tests.rs"]
mod tests;
