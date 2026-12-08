use super::validate;
use crate::utilities::error::IrieBookError;
use crate::utilities::publication_findings::{ValidationFindingKind, ValidationFindingRole};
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
fn accepts_balanced_curly_double_quotes() {
    assert!(validate("She said “hello” and “goodbye”.", BALANCE).is_ok());
    assert!(validate("Er sagte „Hallo“ und ging.", BALANCE).is_ok());
}

#[test]
fn detects_orphan_curly_closing_quote() {
    let error = validate("*Words are like smoke*,” he replied.\n", BALANCE).unwrap_err();
    match error {
        IrieBookError::UnbalancedQuotes {
            count,
            last_occurrence,
        } => {
            assert_eq!(count, QuoteCount(1));
            assert_eq!(last_occurrence.char_found, '”');
        }
        _ => panic!("expected UnbalancedQuotes"),
    }
}

#[test]
fn detects_orphan_straight_closing_quote() {
    let error = validate("So clear off!\"\n", BALANCE).unwrap_err();
    match error {
        IrieBookError::UnbalancedQuotes {
            count,
            last_occurrence,
        } => {
            assert_eq!(count, QuoteCount(1));
            assert_eq!(last_occurrence.char_found, '"');
        }
        _ => panic!("expected UnbalancedQuotes"),
    }
}

#[test]
fn preserve_policy_still_checks_curly_double_quotes() {
    let error = validate("“Hello", PRESERVE).unwrap_err();
    assert!(matches!(error, IrieBookError::UnbalancedQuotes { .. }));
}

#[test]
fn findings_list_every_refused_mark_in_text_order() {
    let text = "So clear off!\"\n\n*Words*,” he said.\n\n“Unclosed\n";
    let found = super::findings(text, BALANCE);
    assert_eq!(found.len(), 3);
    assert_eq!(
        found
            .iter()
            .map(|finding| (finding.kind, finding.role, finding.mark))
            .collect::<Vec<_>>(),
        vec![
            (
                ValidationFindingKind::UnmatchedDoubleQuote,
                ValidationFindingRole::Closing,
                '"'
            ),
            (
                ValidationFindingKind::UnmatchedDoubleQuote,
                ValidationFindingRole::Closing,
                '”'
            ),
            (
                ValidationFindingKind::UnmatchedDoubleQuote,
                ValidationFindingRole::Opening,
                '“'
            ),
        ]
    );
    assert!(found[0].line < found[1].line);
    assert!(found[1].line < found[2].line);
}

#[test]
fn findings_keep_single_dialogue_only_under_the_balance_policy() {
    let text = "She said 'hello";
    assert_eq!(super::findings(text, BALANCE).len(), 1);
    assert!(super::findings(text, PRESERVE).is_empty());
}

#[test]
fn findings_point_at_the_mark_inside_the_excerpt() {
    let text = "First line.\n\nShe said 'hello";
    let found = super::findings(text, BALANCE);
    assert_eq!(found.len(), 1);
    let finding = &found[0];
    let marked: Vec<char> = finding.context.chars().collect();
    assert_eq!(marked[finding.context_mark_offset], '\'');
    assert_eq!(finding.mark, '\'');
    assert_eq!(finding.line, 3);
}
