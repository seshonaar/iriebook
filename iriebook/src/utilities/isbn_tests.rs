use super::*;

#[test]
fn parses_and_keeps_a_hyphenated_isbn13() {
    let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
    assert_eq!(isbn.digits(), "9780306406157");
    assert_eq!(isbn.display(), "978-0-306-40615-7");
    assert_eq!(isbn.caption(), "ISBN 978-0-306-40615-7");
}

#[test]
fn normalises_a_hyphenated_isbn10_to_the_978_bookland_form() {
    let isbn = Isbn::parse("0-306-40615-2").unwrap();
    assert_eq!(isbn.digits(), "9780306406157");
    assert_eq!(isbn.display(), "978-0-306-40615-7");
}

#[test]
fn normalises_a_plain_isbn10_without_inventing_hyphens() {
    let isbn = Isbn::parse("0306406152").unwrap();
    assert_eq!(isbn.digits(), "9780306406157");
    assert_eq!(isbn.display(), "9780306406157");
}

#[test]
fn converts_an_isbn10_with_an_x_check_digit() {
    let isbn = Isbn::parse("0-8044-2957-X").unwrap();
    assert_eq!(isbn.digits(), "9780804429573");
    assert_eq!(isbn.display(), "978-0-8044-2957-3");
}

#[test]
fn strips_a_scheme_prefix_and_surrounding_space() {
    let isbn = Isbn::parse("ISBN-13: 978 0 306 40615 7").unwrap();
    assert_eq!(isbn.digits(), "9780306406157");
    assert_eq!(isbn.display(), "9780306406157");
}

#[test]
fn human_readable_groups_follow_ean13() {
    let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
    assert_eq!(isbn.human_readable_groups(), ('9', "780306", "406157"));
}

#[test]
fn rejects_a_bad_check_digit() {
    let error = Isbn::parse("9780306406158").unwrap_err();
    assert!(matches!(error, IsbnError::CheckDigit(_)));
}

#[test]
fn rejects_a_bad_isbn10_check_digit() {
    let error = Isbn::parse("0306406153").unwrap_err();
    assert!(matches!(error, IsbnError::CheckDigit(_)));
}

#[test]
fn rejects_wrong_length_and_invalid_characters() {
    assert!(matches!(
        Isbn::parse("978030640615").unwrap_err(),
        IsbnError::Length(_)
    ));
    assert!(matches!(
        Isbn::parse("978-0-306-40615-A").unwrap_err(),
        IsbnError::InvalidCharacter('A')
    ));
}

#[test]
fn rejects_x_anywhere_but_the_final_isbn10_position() {
    assert!(matches!(
        Isbn::parse("X306406152").unwrap_err(),
        IsbnError::InvalidX(_)
    ));
}
