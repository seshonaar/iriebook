use super::*;

#[test]
fn edition_target_language_wins_over_metadata() {
    let resolved = PublicationLanguageProfile::resolve(Some("de-DE"), Some("ro-RO"));

    assert_eq!(resolved.profile.language(), "de");
    assert_eq!(resolved.selection, LanguageSelection::Edition);
    assert_eq!(
        resolved.mismatch,
        Some(LanguageMismatch {
            edition_target: "de-de".into(),
            metadata_language: "ro-ro".into(),
        })
    );
    assert_eq!(resolved.invalid_metadata_language, None);
}

#[test]
fn metadata_language_is_used_when_no_edition_exists() {
    let resolved = PublicationLanguageProfile::resolve(None, Some("en-US"));

    assert_eq!(resolved.profile.language(), "en");
    assert_eq!(resolved.selection, LanguageSelection::Metadata);
    assert_eq!(resolved.mismatch, None);
}

#[test]
fn region_and_script_subtags_select_the_tested_primary_language() {
    for (tag, primary) in [("ro-RO", "ro"), ("en-US", "en"), ("de-DE", "de")] {
        let resolved = PublicationLanguageProfile::resolve(None, Some(tag));
        assert_eq!(resolved.profile.language(), primary);
        assert!(resolved.profile.is_tested());
        assert_eq!(resolved.selection, LanguageSelection::Metadata);
    }
}

#[test]
fn absent_language_is_generic_not_romanian_or_english() {
    let resolved = PublicationLanguageProfile::resolve(None, None);

    assert_eq!(resolved.selection, LanguageSelection::Absent);
    assert_eq!(resolved.profile.language(), "und");
    assert_eq!(resolved.profile.support(), LanguageSupport::Generic);
    assert_eq!(
        resolved.profile.quote_conversion(),
        QuoteConversion::Preserve
    );
    assert_eq!(resolved.profile.previous_books(), None);
}

#[test]
fn invalid_metadata_language_is_typed_and_generic() {
    let resolved = PublicationLanguageProfile::resolve(None, Some("not a tag"));

    assert_eq!(resolved.selection, LanguageSelection::Invalid);
    assert_eq!(resolved.profile.language(), "und");
    assert_eq!(resolved.profile.support(), LanguageSupport::Generic);
    assert_eq!(
        resolved.invalid_metadata_language.as_deref(),
        Some("not a tag")
    );
}

#[test]
fn invalid_metadata_is_reported_even_when_edition_supplies_the_profile() {
    let resolved = PublicationLanguageProfile::resolve(Some("ro"), Some("bad tag!"));

    assert_eq!(resolved.selection, LanguageSelection::Edition);
    assert_eq!(resolved.profile.language(), "ro");
    assert_eq!(resolved.mismatch, None);
    assert_eq!(
        resolved.invalid_metadata_language.as_deref(),
        Some("bad tag!")
    );
}

#[test]
fn same_primary_tag_is_not_a_mismatch() {
    let resolved = PublicationLanguageProfile::resolve(Some("ro-RO"), Some("ro"));

    assert_eq!(resolved.selection, LanguageSelection::Edition);
    assert_eq!(resolved.mismatch, None);
}

#[test]
fn tested_profiles_carry_their_quote_pairs() {
    let ro = PublicationLanguageProfile::resolve(None, Some("ro")).profile;
    assert_eq!(
        ro.quote_conversion(),
        QuoteConversion::LanguageSpecific(QuoteStyle {
            opening: '\u{201E}',
            closing: '\u{201D}',
            single_opening: '\u{2018}',
            single_closing: '\u{2019}',
            apostrophe: '\u{2019}',
        })
    );

    let en = PublicationLanguageProfile::resolve(None, Some("en")).profile;
    assert_eq!(
        en.quote_conversion(),
        QuoteConversion::LanguageSpecific(QuoteStyle {
            opening: '\u{201C}',
            closing: '\u{201D}',
            single_opening: '\u{2018}',
            single_closing: '\u{2019}',
            apostrophe: '\u{2019}',
        })
    );

    let de = PublicationLanguageProfile::resolve(None, Some("de")).profile;
    assert_eq!(
        de.quote_conversion(),
        QuoteConversion::LanguageSpecific(QuoteStyle {
            opening: '\u{201E}',
            closing: '\u{201C}',
            single_opening: '\u{201A}',
            single_closing: '\u{2018}',
            apostrophe: '\u{2019}',
        })
    );
}

#[test]
fn validation_policy_is_derived_without_output_glyphs() {
    let en = PublicationLanguageProfile::resolve(None, Some("en")).profile;
    assert_eq!(
        en.quote_conversion().validation_policy(),
        QuoteValidationPolicy::BalanceSingleDialogue
    );

    let generic = PublicationLanguageProfile::resolve(None, Some("fr")).profile;
    assert_eq!(
        generic.quote_conversion().validation_policy(),
        QuoteValidationPolicy::Preserve
    );
}

#[test]
fn generic_quote_conversion_is_explicitly_preserved() {
    let generic = PublicationLanguageProfile::resolve(None, Some("fr-FR")).profile;

    assert_eq!(generic.language(), "fr");
    assert_eq!(generic.support(), LanguageSupport::Generic);
    assert_eq!(generic.quote_conversion(), QuoteConversion::Preserve);
    assert_eq!(generic.previous_books(), None);
}

#[test]
fn tested_profiles_carry_their_previous_books_labels() {
    let ro = PublicationLanguageProfile::resolve(None, Some("ro")).profile;
    assert_eq!(
        ro.previous_books(),
        Some(PreviousBooksLabels {
            singular: "Cartea anterioară",
            plural: "Cărțile anterioare",
        })
    );

    let en = PublicationLanguageProfile::resolve(None, Some("en")).profile;
    assert_eq!(
        en.previous_books(),
        Some(PreviousBooksLabels {
            singular: "Previous book",
            plural: "Previous books",
        })
    );

    let de = PublicationLanguageProfile::resolve(None, Some("de")).profile;
    assert_eq!(
        de.previous_books(),
        Some(PreviousBooksLabels {
            singular: "Vorheriges Buch",
            plural: "Vorherige Bücher",
        })
    );
}

#[test]
fn labels_value_is_derived_from_the_profile_without_extra_language_lookup() {
    let profile = PublicationLanguageProfile::resolve(Some("de"), Some("en")).profile;
    let labels = profile.labels();

    assert_eq!(
        labels.previous_books,
        Some(PreviousBooksLabels {
            singular: "Vorheriges Buch",
            plural: "Vorherige Bücher",
        })
    );
}

#[test]
fn language_tag_primary_is_lowercase_and_subtag_free() {
    assert_eq!(LanguageTag::parse("ro-RO").unwrap().primary(), "ro");
    assert_eq!(LanguageTag::parse("de-DE").unwrap().primary(), "de");
    assert_eq!(LanguageTag::parse("en").unwrap().primary(), "en");
}

#[test]
fn whitespace_is_not_a_language() {
    let resolved = PublicationLanguageProfile::resolve(Some("  "), Some(" "));

    assert_eq!(resolved.selection, LanguageSelection::Absent);
    assert_eq!(resolved.profile.language(), "und");
    assert_eq!(resolved.invalid_metadata_language, None);
}
