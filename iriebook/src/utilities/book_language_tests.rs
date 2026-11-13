use super::{BookLanguageSelection, LanguageSelection, resolve_book_language};
use crate::utilities::publication_language::PublicationLanguageProfile;
use crate::utilities::translation::LanguageTag;

#[test]
fn edition_target_wins_over_metadata() {
    let selected = resolve_book_language(Some("de-DE"), Some("ro-RO"));
    assert_eq!(selected.selection, LanguageSelection::Edition);
    assert_eq!(
        selected.selected_tag,
        Some(LanguageTag::parse("de-DE").unwrap())
    );
    assert_eq!(
        selected.mismatch.as_ref().unwrap().edition_target,
        "de-de"
    );
}

#[test]
fn metadata_is_used_without_an_edition() {
    let selected = resolve_book_language(None, Some("en-US"));
    assert_eq!(selected.selection, LanguageSelection::Metadata);
    assert_eq!(selected.selected_tag.unwrap().as_str(), "en-us");
    assert!(selected.mismatch.is_none());
}

#[test]
fn absent_and_blank_are_absent_without_a_tag() {
    for value in [None, Some(""), Some("   ")] {
        let selected = resolve_book_language(None, value);
        assert_eq!(selected.selection, LanguageSelection::Absent);
        assert!(selected.selected_tag.is_none());
        assert!(selected.invalid_metadata_language.is_none());
    }
}

#[test]
fn invalid_metadata_is_typed_and_has_no_tag() {
    let selected = resolve_book_language(None, Some("not a tag!"));
    assert_eq!(selected.selection, LanguageSelection::Invalid);
    assert!(selected.selected_tag.is_none());
    assert_eq!(
        selected.invalid_metadata_language.as_deref(),
        Some("not a tag!")
    );
}

#[test]
fn invalid_metadata_is_still_reported_when_edition_supplies_the_tag() {
    let selected = resolve_book_language(Some("ro"), Some("not a tag!"));
    assert_eq!(selected.selection, LanguageSelection::Edition);
    assert_eq!(selected.selected_tag.unwrap().as_str(), "ro");
    assert_eq!(
        selected.invalid_metadata_language.as_deref(),
        Some("not a tag!")
    );
}

#[test]
fn full_tag_and_primary_tag_are_not_a_mismatch() {
    let selected = resolve_book_language(Some("ro-RO"), Some("ro"));
    assert_eq!(selected.selection, LanguageSelection::Edition);
    assert!(selected.mismatch.is_none());
}

#[test]
fn publication_profile_derives_from_the_same_selection() {
    let cases = [
        (Some("de-DE"), Some("ro-RO")),
        (None, Some("en-US")),
        (None, None),
        (None, Some("not a tag!")),
        (Some("ro"), Some("not a tag!")),
    ];

    for (edition, metadata) in cases {
        let facts: BookLanguageSelection = resolve_book_language(edition, metadata);
        let selection = PublicationLanguageProfile::resolve(edition, metadata);
        assert_eq!(selection.facts, facts, "case {edition:?}/{metadata:?}");
        assert_eq!(selection.selected_tag, facts.selected_tag);
        assert_eq!(selection.selection, facts.selection);
        assert_eq!(selection.mismatch, facts.mismatch);
        assert_eq!(
            selection.invalid_metadata_language,
            facts.invalid_metadata_language
        );
    }
}
