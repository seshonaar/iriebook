use super::{QuoteIssue, QuoteIssueFamily, QuoteIssueRole, diagnose};

fn double_issues(text: &str) -> Vec<QuoteIssue> {
    diagnose(text)
        .into_iter()
        .filter(|issue| issue.family == QuoteIssueFamily::Double)
        .collect()
}

fn single_issues(text: &str) -> Vec<QuoteIssue> {
    diagnose(text)
        .into_iter()
        .filter(|issue| issue.family == QuoteIssueFamily::Single)
        .collect()
}

#[test]
fn balanced_straight_double_quotes_have_no_issues() {
    assert!(double_issues(r#"She said "hello" and "goodbye"."#).is_empty());
    assert!(double_issues("First paragraph: \"one\".\n\nSecond paragraph: \"two\".\n").is_empty());
}

#[test]
fn balanced_curly_double_quotes_have_no_issues() {
    assert!(double_issues("She said “hello” and “goodbye”.").is_empty());
}

#[test]
fn low_opening_and_high_closing_pair_is_balanced() {
    assert!(double_issues("Er sagte „Hallo“ und ging.").is_empty());
    assert!(double_issues("Ea spuse „Bună“ și plecă.").is_empty());
}

#[test]
fn mixed_straight_and_curly_quotes_are_balanced_per_family() {
    assert!(double_issues("“First” and \"second\".\n").is_empty());
}

#[test]
fn orphan_curly_closing_quote_is_reported() {
    let issues = double_issues("*Words are like smoke*,” he replied.\n");
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].mark, '”');
    assert_eq!(issues[0].role, QuoteIssueRole::Closing);
    assert!(issues[0].context.contains("Words are like smoke"));
}

#[test]
fn orphan_straight_closing_quote_is_reported() {
    let issues = double_issues("So clear off!\"\n");
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].mark, '"');
    assert_eq!(issues[0].role, QuoteIssueRole::Closing);
}

#[test]
fn orphan_curly_opening_quote_is_reported() {
    let issues = double_issues("“Hello, she said.\n");
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].mark, '“');
    assert_eq!(issues[0].role, QuoteIssueRole::Opening);
}

#[test]
fn orphan_straight_opening_quote_is_reported() {
    let issues = double_issues("She said \"hello, but never finished.\n");
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].mark, '"');
    assert_eq!(issues[0].role, QuoteIssueRole::Opening);
}

#[test]
fn apostrophes_and_possessives_are_not_dialogue_issues() {
    assert!(single_issues("It's John's book from the '70s.").is_empty());
    assert!(single_issues("rock 'n' roll and 'cause").is_empty());
    assert!(diagnose("It’s John’s book.").is_empty());
}

#[test]
fn paired_single_dialogue_is_not_an_issue() {
    assert!(single_issues("She said 'hello' and 'goodbye'.").is_empty());
    assert!(single_issues("'It's fine'").is_empty());
}

#[test]
fn unmatched_single_dialogue_is_reported() {
    let issues = single_issues("She said 'hello");
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].mark, '\'');
    assert_eq!(issues[0].role, QuoteIssueRole::Opening);
}

#[test]
fn reports_all_issues_in_text_order() {
    let issues = diagnose("So clear off!\"\n\n*Words*,” he said.\n\n“Unclosed\n");
    assert_eq!(issues.len(), 3);
    assert_eq!(
        issues
            .iter()
            .map(|issue| (issue.family, issue.role))
            .collect::<Vec<_>>(),
        vec![
            (QuoteIssueFamily::Double, QuoteIssueRole::Closing),
            (QuoteIssueFamily::Double, QuoteIssueRole::Closing),
            (QuoteIssueFamily::Double, QuoteIssueRole::Opening),
        ]
    );
    assert!(issues[0].start < issues[1].start);
    assert!(issues[1].start < issues[2].start);
}

#[test]
fn line_column_and_context_are_one_based() {
    let issues = diagnose("First line.\n\nSo clear off!\"\n");
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].line, 3);
    assert_eq!(issues[0].column, 14);
    assert_eq!(issues[0].context, "So clear off!\"");
    let excerpt: Vec<char> = issues[0].context.chars().collect();
    assert_eq!(excerpt[issues[0].context_mark_offset], '"');
}

#[test]
fn context_for_a_long_line_is_shortened_around_the_quote() {
    let text = format!("{}“unmatched", "before ".repeat(40));
    let issues = diagnose(&text);
    assert_eq!(issues.len(), 1);
    assert!(issues[0].context.chars().count() <= 162);
    assert!(issues[0].context.starts_with('…'));
    assert!(issues[0].context.ends_with('…'));
    assert!(issues[0].context.contains("unmatched"));
    let excerpt: Vec<char> = issues[0].context.chars().collect();
    assert_eq!(excerpt[issues[0].context_mark_offset], '“');
}
