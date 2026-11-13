use super::{SingleQuoteRole, scan_single_quotes};

fn roles(content: &str) -> Vec<SingleQuoteRole> {
    scan_single_quotes(content)
        .tokens
        .iter()
        .map(|token| token.role)
        .collect()
}

#[test]
fn pairs_a_simple_single_quoted_span() {
    let scan = scan_single_quotes("She said 'Hello'.");
    assert_eq!(
        roles("She said 'Hello'."),
        vec![SingleQuoteRole::Opening, SingleQuoteRole::Closing]
    );
    assert!(scan.unmatched.is_empty());
}

#[test]
fn apostrophes_inside_dialogue_are_not_delimiters() {
    let scan = scan_single_quotes("'It's fine'");
    assert_eq!(
        roles("'It's fine'"),
        vec![
            SingleQuoteRole::Opening,
            SingleQuoteRole::Apostrophe,
            SingleQuoteRole::Closing,
        ]
    );
    assert!(scan.unmatched.is_empty());
}

#[test]
fn possessives_and_contractions_outside_dialogue_are_apostrophes() {
    assert_eq!(
        roles("John's book isn't here"),
        vec![SingleQuoteRole::Apostrophe, SingleQuoteRole::Apostrophe]
    );
    assert_eq!(roles("James' book"), vec![SingleQuoteRole::Apostrophe]);
}

#[test]
fn abbreviated_years_and_omitted_letters_are_apostrophes() {
    assert_eq!(
        roles("the '70s and 'cause"),
        vec![SingleQuoteRole::Apostrophe, SingleQuoteRole::Apostrophe]
    );
    assert_eq!(
        roles("rock 'n' roll"),
        vec![SingleQuoteRole::Apostrophe, SingleQuoteRole::Apostrophe]
    );
}

#[test]
fn pairs_multiple_adjacent_dialogues() {
    let scan = scan_single_quotes("'one' and 'two'");
    assert_eq!(
        roles("'one' and 'two'"),
        vec![
            SingleQuoteRole::Opening,
            SingleQuoteRole::Closing,
            SingleQuoteRole::Opening,
            SingleQuoteRole::Closing,
        ]
    );
    assert!(scan.unmatched.is_empty());
}

#[test]
fn reports_an_unmatched_opening() {
    let scan = scan_single_quotes("She said 'Hello");
    assert_eq!(
        scan.tokens,
        vec![super::SingleQuoteToken {
            index: 9,
            role: SingleQuoteRole::Opening,
        }]
    );
    assert_eq!(scan.unmatched, vec![9]);
}

#[test]
fn reports_stray_isolated_quotes() {
    let scan = scan_single_quotes("She said ' and ' to me.");
    assert_eq!(
        roles("She said ' and ' to me."),
        vec![SingleQuoteRole::Closing, SingleQuoteRole::Closing]
    );
    assert_eq!(scan.unmatched.len(), 2);
}

#[test]
fn does_not_depend_on_double_quote_nesting() {
    let scan = scan_single_quotes(r#"He said "she said 'hi'"."#);
    assert_eq!(
        roles(r#"He said "she said 'hi'"."#),
        vec![SingleQuoteRole::Opening, SingleQuoteRole::Closing]
    );
    assert!(scan.unmatched.is_empty());

    let scan = scan_single_quotes(r#"'He said "hi"'."#);
    assert_eq!(
        roles(r#"'He said "hi"'."#),
        vec![SingleQuoteRole::Opening, SingleQuoteRole::Closing]
    );
    assert!(scan.unmatched.is_empty());
}

#[test]
fn closing_quote_before_punctuation_is_a_closing_role() {
    assert_eq!(
        roles("'Hello,' she said."),
        vec![SingleQuoteRole::Opening, SingleQuoteRole::Closing]
    );
    assert_eq!(
        roles("'Hello!'"),
        vec![SingleQuoteRole::Opening, SingleQuoteRole::Closing]
    );
}

#[test]
fn empty_pairs_are_paired() {
    let scan = scan_single_quotes("''");
    assert_eq!(
        roles("''"),
        vec![SingleQuoteRole::Opening, SingleQuoteRole::Closing]
    );
    assert!(scan.unmatched.is_empty());
}

#[test]
fn an_unexpected_quote_inside_dialogue_is_reported() {
    let scan = scan_single_quotes("'Hello 'world'");
    assert!(scan.unmatched.contains(&7));
}
