//! Quote conversion logic using a state machine
//!
//! Converts straight double quotes to the profile double pair, paired single-quoted
//! dialogue to the profile single pair, and apostrophes to the profile apostrophe, while
//! preserving source quote levels and markdown formatting.

use crate::engines::quote_scan::{SingleQuoteRole, scan_single_quotes};
use crate::engines::traits::QuoteFixerEngine;
use crate::utilities::error::IrieBookError;
use crate::utilities::publication_language::QuoteConversion;
use anyhow::Result;

/// State of the quote parser
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QuoteState {
    /// Not currently inside quotes
    Outside,
    /// Inside double quotes
    InsideDouble,
}

/// Result of quote conversion
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionResult {
    /// The converted content
    pub content: String,
    /// Number of double quotes converted
    pub quotes_converted: usize,
    /// Number of single dialogue quotes converted
    pub single_quotes_converted: usize,
    /// Number of apostrophes converted
    pub apostrophes_converted: usize,
}

/// Concrete implementation of the QuoteFixerEngine trait
pub struct QuoteFixer;

impl QuoteFixerEngine for QuoteFixer {
    fn convert(
        &self,
        content: &str,
        conversion: QuoteConversion,
    ) -> Result<ConversionResult, IrieBookError> {
        Ok(convert_quotes_impl(content, conversion))
    }
}

/// Convert straight quotes and apostrophes using one explicit language policy.
///
/// Assumes validation passed under the matching policy: single dialogue is paired (or
/// preserved) and double quotes are balanced.
pub fn convert_quotes(content: &str, conversion: QuoteConversion) -> Result<ConversionResult> {
    Ok(QuoteFixer.convert(content, conversion)?)
}

/// Implementation of the quote conversion logic (infallible)
fn convert_quotes_impl(content: &str, conversion: QuoteConversion) -> ConversionResult {
    let (opening, closing, single_opening, single_closing, apostrophe) = match conversion {
        QuoteConversion::LanguageSpecific(style) => (
            style.opening,
            style.closing,
            style.single_opening,
            style.single_closing,
            style.apostrophe,
        ),
        QuoteConversion::Preserve => {
            return ConversionResult {
                content: content.to_owned(),
                quotes_converted: 0,
                single_quotes_converted: 0,
                apostrophes_converted: 0,
            };
        }
    };

    let mut result = String::with_capacity(content.len());
    let mut state = QuoteState::Outside;
    let mut quotes_converted = 0;
    let mut single_quotes_converted = 0;
    let mut apostrophes_converted = 0;

    let chars: Vec<char> = content.chars().collect();
    let single_scan = scan_single_quotes(content);
    let mut single_roles = vec![None; chars.len()];
    for token in &single_scan.tokens {
        single_roles[token.index] = Some(token.role);
    }

    for (idx, &ch) in chars.iter().enumerate() {
        match ch {
            '"' => {
                // Decide if opening or closing based on state
                let (replacement, new_state) = match state {
                    QuoteState::Outside => (opening, QuoteState::InsideDouble),
                    QuoteState::InsideDouble => (closing, QuoteState::Outside),
                };

                result.push(replacement);
                state = new_state;
                quotes_converted += 1;
            }

            '\'' => match single_roles[idx].unwrap_or(SingleQuoteRole::Apostrophe) {
                SingleQuoteRole::Apostrophe => {
                    result.push(apostrophe);
                    apostrophes_converted += 1;
                }
                SingleQuoteRole::Opening => {
                    result.push(single_opening);
                    single_quotes_converted += 1;
                }
                SingleQuoteRole::Closing => {
                    result.push(single_closing);
                    single_quotes_converted += 1;
                }
            },

            // Preserve everything else as-is (including asterisks!)
            _ => {
                result.push(ch);
            }
        }
    }

    ConversionResult {
        content: result,
        quotes_converted,
        single_quotes_converted,
        apostrophes_converted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utilities::publication_language::QuoteStyle;

    const ENGLISH: QuoteConversion = QuoteConversion::LanguageSpecific(QuoteStyle {
        opening: '\u{201C}',
        closing: '\u{201D}',
        single_opening: '\u{2018}',
        single_closing: '\u{2019}',
        apostrophe: '\u{2019}',
    });

    fn convert(input: &str) -> Result<ConversionResult> {
        convert_quotes(input, ENGLISH)
    }

    #[test]
    fn converts_simple_dialogue() {
        let input = r#"She said "hello" to me."#;
        let result = convert(input).unwrap();

        // Check that quotes were converted
        assert!(result.content.contains('\u{201C}')); // Left curly quote
        assert!(result.content.contains('\u{201D}')); // Right curly quote
        assert!(!result.content.contains('"')); // No straight quotes
        assert_eq!(result.quotes_converted, 2);

        // Expected: She said "hello" to me.
        assert_eq!(result.content, "She said \u{201C}hello\u{201D} to me.");
    }

    #[test]
    fn converts_multiple_quotes() {
        let input = r#"First "one" and "two" and "three"."#;
        let result = convert(input).unwrap();

        assert_eq!(result.quotes_converted, 6);
        assert!(!result.content.contains('"'));
    }

    #[test]
    fn preserves_asterisks() {
        let input = r#"She *really* said "hello""#;
        let result = convert(input).unwrap();

        // Asterisks must be completely unchanged
        assert!(result.content.contains("*really*"));
        assert_eq!(result.quotes_converted, 2);
    }

    #[test]
    fn handles_empty_quotes() {
        let input = r#"She said """#;
        let result = convert(input).unwrap();

        // Should have opening and closing curly quotes right next to each other
        assert!(result.content.contains("\u{201C}\u{201D}"));
        assert_eq!(result.quotes_converted, 2);
    }

    #[test]
    fn handles_quotes_at_line_start() {
        let input = r#""Hello," she said."#;
        let result = convert(input).unwrap();

        // Should start with left curly quote
        assert!(result.content.starts_with('\u{201C}'));
        assert_eq!(result.quotes_converted, 2);
    }

    #[test]
    fn handles_quotes_at_line_end() {
        let input = r#"She said "hello""#;
        let result = convert(input).unwrap();

        // Should end with right curly quote
        assert!(result.content.ends_with('\u{201D}'));
        assert_eq!(result.quotes_converted, 2);
    }

    #[test]
    fn handles_multiline_content() {
        let input = "Line 1 with \"quote\"\nLine 2 with \"another\"\nLine 3";
        let result = convert(input).unwrap();

        assert_eq!(result.quotes_converted, 4);
        assert!(!result.content.contains('"'));
        assert!(result.content.contains('\n')); // Newlines preserved
    }

    #[test]
    fn alternates_quotes_correctly() {
        let input = r#""One" "Two" "Three""#;
        let result = convert(input).unwrap();

        assert_eq!(result.quotes_converted, 6);

        // Count curly quotes
        let left_count = result.content.matches('\u{201C}').count();
        let right_count = result.content.matches('\u{201D}').count();

        assert_eq!(left_count, 3);
        assert_eq!(right_count, 3);
    }

    #[test]
    fn preserves_romanian_characters() {
        let input = "Ea a spus \"bună ziua\" și \"la revedere\".";
        let result = convert(input).unwrap();

        assert_eq!(result.quotes_converted, 4);
        // UTF-8 characters must be preserved
        assert!(result.content.contains("ă"));
        assert!(result.content.contains("ș"));
    }

    #[test]
    fn handles_dialogue_with_punctuation() {
        let input = r#""Hello!" she exclaimed. "How are you?""#;
        let result = convert(input).unwrap();

        assert_eq!(result.quotes_converted, 4);
        assert!(!result.content.contains('"'));
    }

    #[test]
    fn preserves_other_markdown() {
        let input = r#"This is *italic* and **bold** and "quoted"."#;
        let result = convert(input).unwrap();

        assert!(result.content.contains("*italic*"));
        assert!(result.content.contains("**bold**"));
        assert_eq!(result.quotes_converted, 2);
    }

    #[test]
    fn quote_count_matches_input() {
        let input = r#"One "two" three "four" five "six""#;
        let result = convert(input).unwrap();

        // Should have 6 curly quotes total (3 opening + 3 closing)
        let left_count = result.content.matches('\u{201C}').count();
        let right_count = result.content.matches('\u{201D}').count();

        assert_eq!(left_count, 3);
        assert_eq!(right_count, 3);
        assert_eq!(result.quotes_converted, 6);
    }

    #[test]
    fn no_straight_quotes_remain() {
        let input = r#"Test "one" and "two""#;
        let result = convert(input).unwrap();

        // Absolutely no straight quotes should remain
        assert!(!result.content.contains('"'));
    }

    // Apostrophe conversion tests
    #[test]
    fn converts_contractions_to_curly_apostrophe() {
        let input = "It's working and can't be stopped.";
        let result = convert(input).unwrap();

        // Should convert apostrophes to curly (U+2019)
        assert!(result.content.contains("It\u{2019}s"));
        assert!(result.content.contains("can\u{2019}t"));
        assert_eq!(result.apostrophes_converted, 2);
        assert_eq!(result.quotes_converted, 0);
    }

    #[test]
    fn converts_possessives_to_curly_apostrophe() {
        let input = "John's book and James' car.";
        let result = convert(input).unwrap();

        // Should convert possessive apostrophes
        assert!(result.content.contains("John\u{2019}s"));
        assert!(result.content.contains("James\u{2019}"));
        assert_eq!(result.apostrophes_converted, 2);
    }

    #[test]
    fn converts_abbreviated_years_to_curly() {
        let input = "Back in the '70s and '80s.";
        let result = convert(input).unwrap();

        // Should convert year apostrophes
        assert!(result.content.contains("\u{2019}70s"));
        assert!(result.content.contains("\u{2019}80s"));
        assert_eq!(result.apostrophes_converted, 2);
    }

    #[test]
    fn converts_omitted_letters_to_curly() {
        let input = "'cause I said 'til tomorrow.";
        let result = convert(input).unwrap();

        // Should convert omitted letter apostrophes
        assert!(result.content.contains("\u{2019}cause"));
        assert!(result.content.contains("\u{2019}til"));
        assert_eq!(result.apostrophes_converted, 2);
    }

    #[test]
    fn mixed_quotes_and_apostrophes() {
        let input = r#"It's "working" in the '70s"#;
        let result = convert(input).unwrap();

        // Double quotes should be curly
        assert!(result.content.contains("\u{201C}working\u{201D}"));
        assert_eq!(result.quotes_converted, 2);

        // Apostrophes should be curly
        assert!(result.content.contains("It\u{2019}s"));
        assert!(result.content.contains("\u{2019}70s"));
        assert_eq!(result.apostrophes_converted, 2);

        // No straight quotes or apostrophes remain
        assert!(!result.content.contains('"'));
    }

    #[test]
    fn counts_apostrophes_and_quotes_separately() {
        let input = r#"John's "book" from the '70s is "great""#;
        let result = convert(input).unwrap();

        assert_eq!(result.quotes_converted, 4); // Two pairs of double quotes
        assert_eq!(result.apostrophes_converted, 2); // John's and '70s
    }

    #[test]
    fn uses_explicit_romanian_quote_pairs() {
        let conversion = QuoteConversion::LanguageSpecific(QuoteStyle {
            opening: '\u{201E}',
            closing: '\u{201D}',
            single_opening: '\u{2018}',
            single_closing: '\u{2019}',
            apostrophe: '\u{2019}',
        });
        let result = convert_quotes("Ea a spus \"bună\".", conversion).unwrap();

        assert_eq!(result.content, "Ea a spus \u{201E}bună\u{201D}.");
    }

    #[test]
    fn uses_explicit_german_quote_pairs() {
        let conversion = QuoteConversion::LanguageSpecific(QuoteStyle {
            opening: '\u{201E}',
            closing: '\u{201C}',
            single_opening: '\u{201A}',
            single_closing: '\u{2018}',
            apostrophe: '\u{2019}',
        });
        let result = convert_quotes("Er sagte \"Hallo\".", conversion).unwrap();

        assert_eq!(result.content, "Er sagte \u{201E}Hallo\u{201C}.");
    }

    #[test]
    fn preserve_leaves_quotes_and_apostrophes_untouched() {
        let result = convert_quotes("It's \"working\".", QuoteConversion::Preserve).unwrap();

        assert_eq!(result.content, "It's \"working\".");
        assert_eq!(result.quotes_converted, 0);
        assert_eq!(result.single_quotes_converted, 0);
        assert_eq!(result.apostrophes_converted, 0);
    }
}

#[cfg(test)]
#[path = "quote_fixer_single_quote_tests.rs"]
mod single_quote_tests;
