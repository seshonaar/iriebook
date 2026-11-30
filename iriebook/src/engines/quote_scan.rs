//! Neutral single-quote classification and pairing.
//!
//! This module owns only the distinction between an apostrophe and paired single-quoted
//! dialogue. It has no validator/fixer, language, profile or output-glyph dependency.
//! Validator and quote fixer each call the pure scanner on their own content.

/// Role of one straight single quote (`'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SingleQuoteRole {
    /// Legitimate apostrophe (contraction, possessive, abbreviated year, omitted letters).
    Apostrophe,
    /// Opening single quotation mark.
    Opening,
    /// Closing single quotation mark.
    Closing,
}

/// One scanned quote at its character index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SingleQuoteToken {
    pub index: usize,
    pub role: SingleQuoteRole,
}

/// Scanner result. `unmatched` contains character indices of dialogue quotes that could not
/// be paired; apostrophes are never unmatched.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SingleQuoteScan {
    pub tokens: Vec<SingleQuoteToken>,
    pub unmatched: Vec<usize>,
}

/// Scan straight single quotes without any language or output-style knowledge.
pub fn scan_single_quotes(content: &str) -> SingleQuoteScan {
    let chars: Vec<char> = content.chars().collect();
    let mut tokens = Vec::new();
    let mut unmatched = Vec::new();
    let mut inside_dialogue = false;
    let mut opening_index = None;

    for (index, &ch) in chars.iter().enumerate() {
        if ch != '\'' {
            continue;
        }

        let previous = index.checked_sub(1).map(|position| chars[position]);
        let next = chars.get(index + 1).copied();
        let closing_ahead = !inside_dialogue
            && is_boundary(previous)
            && next.is_some_and(is_known_contraction_start)
            && has_closing_quote_ahead(&chars, index);

        let role = if is_apostrophe(previous, next, inside_dialogue, closing_ahead) {
            SingleQuoteRole::Apostrophe
        } else if !inside_dialogue {
            if is_opening(previous, next) {
                inside_dialogue = true;
                opening_index = Some(index);
                SingleQuoteRole::Opening
            } else {
                unmatched.push(index);
                SingleQuoteRole::Closing
            }
        } else if is_closing(next) {
            inside_dialogue = false;
            SingleQuoteRole::Closing
        } else {
            // A quote inside an open pair that is neither an apostrophe nor a closing
            // boundary is an unsupported nested/malformed shape. Keep the existing open
            // pair and report this quote so validation can refuse it.
            unmatched.push(index);
            SingleQuoteRole::Opening
        };

        tokens.push(SingleQuoteToken { index, role });
    }

    if inside_dialogue && let Some(index) = opening_index {
        unmatched.push(index);
    }

    unmatched.sort_unstable();
    unmatched.dedup();

    SingleQuoteScan { tokens, unmatched }
}

fn is_apostrophe(
    previous: Option<char>,
    next: Option<char>,
    inside_dialogue: bool,
    closing_ahead: bool,
) -> bool {
    // Contractions and possessives inside words: it's, John's, can't.
    if matches!(previous, Some(ch) if ch.is_alphabetic())
        && matches!(next, Some(ch) if ch.is_alphabetic())
    {
        return true;
    }

    // Word-final possessive/contraction outside dialogue: James' book, dracu' .
    // Inside dialogue this context is the closing quotation mark instead.
    if !inside_dialogue && matches!(previous, Some(ch) if ch.is_alphabetic()) && is_boundary(next) {
        return true;
    }

    // Abbreviated year: '70s, '80.
    if is_boundary(previous) && matches!(next, Some(ch) if ch.is_ascii_digit()) {
        return true;
    }

    // Omitted-letter starts: 'cause, 'til, 'em, 'bout, 'round, 'n'. A later closing
    // boundary means this is dialogue such as 'two', so the lookahead wins.
    if !closing_ahead && is_boundary(previous) && next.is_some_and(is_known_contraction_start) {
        return true;
    }

    false
}

fn is_known_contraction_start(ch: char) -> bool {
    ch.is_ascii_lowercase() && matches!(ch, 'c' | 't' | 'e' | 'b' | 'r' | 'n')
}

/// A later quote can close a dialogue only when it has a word character before it and a
/// boundary/end after it. At least two content characters are required so `'n'` stays an
/// apostrophe pair rather than an empty short dialogue.
fn has_closing_quote_ahead(chars: &[char], index: usize) -> bool {
    for position in (index + 2)..chars.len() {
        if chars[position] != '\'' {
            continue;
        }
        let previous = position.checked_sub(1).and_then(|value| chars.get(value));
        let next = chars.get(position + 1);
        if position > index + 2
            && previous.is_some_and(|ch| ch.is_alphanumeric())
            && next.is_none_or(|ch| !ch.is_alphanumeric())
        {
            return true;
        }
    }
    false
}

fn is_opening(previous: Option<char>, next: Option<char>) -> bool {
    let after_boundary = previous.is_none_or(|ch| !ch.is_alphanumeric());
    after_boundary && next.is_some_and(|ch| !ch.is_whitespace())
}

fn is_closing(next: Option<char>) -> bool {
    next.is_none_or(|ch| !ch.is_alphanumeric())
}

fn is_boundary(value: Option<char>) -> bool {
    value.is_none_or(|ch| !ch.is_alphanumeric())
}

#[cfg(test)]
#[path = "quote_scan_tests.rs"]
mod tests;
