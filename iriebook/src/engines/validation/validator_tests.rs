use super::{count_double_quotes, extract_context, validate};
use crate::utilities::error::IrieBookError;
use crate::utilities::publication_language::QuoteValidationPolicy;
use crate::utilities::types::{Column, LineNumber, QuoteCount};

const BALANCE: QuoteValidationPolicy = QuoteValidationPolicy::BalanceSingleDialogue;
const PRESERVE: QuoteValidationPolicy = QuoteValidationPolicy::Preserve;

#[test]
fn validates_clean_double_quoted_content() {
    assert!(validate(r#"She said "hello" and "goodbye"."#, BALANCE).is_ok());
}

#[test]
fn accepts_paired_single_quoted_dialogue() {
    assert!(validate("She said 'hello' and 'goodbye'.", BALANCE).is_ok());
    assert!(validate("'one' and 'two'", BALANCE).is_ok());
    assert!(validate("'It's fine'", BALANCE).is_ok());
}

#[test]
fn accepts_apostrophes_without_dialogue() {
    assert!(validate("It's John's book from the '70s.", BALANCE).is_ok());
    assert!(validate("rock 'n' roll and 'cause", BALANCE).is_ok());
}

#[test]
fn accepts_nested_single_and_double_levels() {
    assert!(validate(r#"He said "she said 'hi'"."#, BALANCE).is_ok());
    assert!(validate(r#"'He said "hi"'."#, BALANCE).is_ok());
}

#[test]
fn rejects_unmatched_single_dialogue() {
    let error = validate("She said 'hello", BALANCE).unwrap_err();
    match error {
        IrieBookError::UnbalancedSingleQuotes {
            count,
            last_occurrence,
        } => {
            assert_eq!(count, QuoteCount(1));
            assert_eq!(last_occurrence.line_number, LineNumber(1));
            assert_eq!(last_occurrence.column, Column(10));
            assert_eq!(last_occurrence.char_found, '\'');
        }
        _ => panic!("expected UnbalancedSingleQuotes"),
    }
}

#[test]
fn preserve_policy_leaves_single_quotes_unbalanced() {
    assert!(validate("She said 'hello", PRESERVE).is_ok());
    assert!(validate("She said ' and ' to me.", PRESERVE).is_ok());
}

#[test]
fn preserve_policy_still_balances_double_quotes() {
    let error = validate(r#"She said "hello"#, PRESERVE).unwrap_err();
    assert!(matches!(error, IrieBookError::UnbalancedQuotes { .. }));
}

#[test]
fn detects_unbalanced_double_quotes() {
    let error = validate(r#"She said "hello but never closed it"#, BALANCE).unwrap_err();
    match error {
        IrieBookError::UnbalancedQuotes { count, .. } => {
            assert_eq!(count, QuoteCount(1));
        }
        _ => panic!("expected UnbalancedQuotes"),
    }
}

#[test]
fn accepts_balanced_double_quotes() {
    assert!(validate(r#"First "quote" and second "quote" here."#, BALANCE).is_ok());
}

#[test]
fn counts_double_quotes() {
    assert_eq!(
        count_double_quotes(r#"One "two" three "four" five"#),
        QuoteCount(4)
    );
}

#[test]
fn extracts_context_correctly() {
    let content = "This is a test with 'quote' in the middle";
    let context = extract_context(content, LineNumber(1), Column(21));

    assert!(context.contains("with"));
    assert!(context.contains("quote"));
}

#[test]
fn handles_context_at_line_start_and_end() {
    let start = extract_context("'quote at start", LineNumber(1), Column(1));
    assert!(start.contains("quote"));
    assert!(!start.starts_with("..."));

    let end = extract_context("quote at end'", LineNumber(1), Column(13));
    assert!(end.contains("quote"));
    assert!(!end.ends_with("..."));
}
