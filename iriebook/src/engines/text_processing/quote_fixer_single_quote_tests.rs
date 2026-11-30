use super::convert_quotes;
use crate::utilities::publication_language::{QuoteConversion, QuoteStyle};

fn en() -> QuoteConversion {
    QuoteConversion::LanguageSpecific(QuoteStyle {
        opening: '\u{201C}',
        closing: '\u{201D}',
        single_opening: '\u{2018}',
        single_closing: '\u{2019}',
        apostrophe: '\u{2019}',
    })
}

fn ro() -> QuoteConversion {
    QuoteConversion::LanguageSpecific(QuoteStyle {
        opening: '\u{201E}',
        closing: '\u{201D}',
        single_opening: '\u{2018}',
        single_closing: '\u{2019}',
        apostrophe: '\u{2019}',
    })
}

fn de() -> QuoteConversion {
    QuoteConversion::LanguageSpecific(QuoteStyle {
        opening: '\u{201E}',
        closing: '\u{201C}',
        single_opening: '\u{201A}',
        single_closing: '\u{2018}',
        apostrophe: '\u{2019}',
    })
}

#[test]
fn english_single_dialogue_stays_single() {
    let result = convert_quotes("She said 'Hello'.", en()).unwrap();
    assert_eq!(result.content, "She said \u{2018}Hello\u{2019}.");
    assert_eq!(result.single_quotes_converted, 2);
    assert_eq!(result.quotes_converted, 0);
    assert_eq!(result.apostrophes_converted, 0);
}

#[test]
fn romanian_and_german_single_dialogue_use_their_profile_pairs() {
    let ro = convert_quotes("Ea a spus 'Salut'.", ro()).unwrap();
    assert_eq!(ro.content, "Ea a spus \u{2018}Salut\u{2019}.");

    let de = convert_quotes("Er sagte 'Hallo'.", de()).unwrap();
    assert_eq!(de.content, "Er sagte \u{201A}Hallo\u{2018}.");
}

#[test]
fn apostrophes_inside_and_outside_dialogue_stay_apostrophes() {
    let result = convert_quotes("'It's John's book from the '70s'", en()).unwrap();
    assert_eq!(
        result.content,
        "\u{2018}It\u{2019}s John\u{2019}s book from the \u{2019}70s\u{2019}"
    );
    assert_eq!(result.single_quotes_converted, 2);
    assert_eq!(result.apostrophes_converted, 3);
}

#[test]
fn double_and_single_levels_keep_their_own_style() {
    let result = convert_quotes(r#"He said "she said 'hi'"."#, en()).unwrap();
    assert_eq!(
        result.content,
        "He said \u{201C}she said \u{2018}hi\u{2019}\u{201D}."
    );
    assert_eq!(result.quotes_converted, 2);
    assert_eq!(result.single_quotes_converted, 2);

    let outer_single = convert_quotes(r#"'He said "hi"'."#, en()).unwrap();
    assert_eq!(
        outer_single.content,
        "\u{2018}He said \u{201C}hi\u{201D}\u{2019}."
    );
}

#[test]
fn generic_preserve_leaves_single_quotes_untouched() {
    let result = convert_quotes("'Hello' and \"world\".", QuoteConversion::Preserve).unwrap();
    assert_eq!(result.content, "'Hello' and \"world\".");
    assert_eq!(result.single_quotes_converted, 0);
    assert_eq!(result.quotes_converted, 0);
    assert_eq!(result.apostrophes_converted, 0);
}

#[test]
fn single_counts_are_separate_from_double_counts() {
    let result = convert_quotes(r#"One "two" and 'three'."#, en()).unwrap();
    assert_eq!(result.quotes_converted, 2);
    assert_eq!(result.single_quotes_converted, 2);
}
