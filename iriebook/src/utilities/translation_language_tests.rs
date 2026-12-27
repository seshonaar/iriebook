use super::*;

fn manifest(target_language: &str) -> EditionManifest {
    EditionManifest::new(
        SourceId::new(),
        "The Oracle",
        "ro-RO",
        target_language,
    )
    .unwrap()
}

#[test]
fn bare_english_target_resolves_to_us_english() {
    assert_eq!(manifest("en").resolved_target_language(), "en-US");
}

#[test]
fn explicit_us_english_target_is_canonicalized() {
    assert_eq!(manifest("en-US").resolved_target_language(), "en-US");
    assert_eq!(manifest("en-us").resolved_target_language(), "en-US");
}

#[test]
fn explicit_british_english_target_is_preserved() {
    assert_eq!(manifest("en-GB").resolved_target_language(), "en-gb");
}

#[test]
fn other_target_languages_are_unchanged() {
    assert_eq!(manifest("ro-RO").resolved_target_language(), "ro-ro");
    assert_eq!(manifest("de-DE").resolved_target_language(), "de-de");
}
