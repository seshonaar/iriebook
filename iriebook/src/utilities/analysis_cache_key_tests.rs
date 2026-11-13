use super::{
    ANALYSIS_CACHE_FORMAT_VERSION, AnalysisCacheKey, canonical_excluded_words_digest,
};
use crate::utilities::hash::is_lowercase_sha256;
use crate::utilities::translation::LanguageTag;
use std::collections::HashSet;

fn words(values: &[&str]) -> HashSet<String> {
    values.iter().map(|value| value.to_string()).collect()
}

fn tag(value: &str) -> LanguageTag {
    LanguageTag::parse(value).unwrap()
}

#[test]
fn digest_is_canonical_and_order_independent() {
    let a = canonical_excluded_words_digest(&words(&["one", "two", "three"]));
    let b = canonical_excluded_words_digest(&words(&["three", "one", "two"]));
    assert_eq!(a, b);
    assert!(is_lowercase_sha256(&a));
}

#[test]
fn digest_changes_when_the_word_set_changes() {
    let a = canonical_excluded_words_digest(&words(&["one", "two"]));
    let b = canonical_excluded_words_digest(&words(&["one", "two", "three"]));
    assert_ne!(a, b);
}

#[test]
fn key_uses_und_for_no_language() {
    let key = AnalysisCacheKey::new(10, None, "none", 1, &words(&[]));
    assert_eq!(key.language, "und");
    assert_eq!(key.format_version, ANALYSIS_CACHE_FORMAT_VERSION);
}

#[test]
fn key_changes_for_each_invalidation_axis() {
    let base = AnalysisCacheKey::new(10, Some(&tag("en-US")), "english", 1, &words(&["that"]));

    assert_ne!(
        base,
        AnalysisCacheKey::new(11, Some(&tag("en-US")), "english", 1, &words(&["that"]))
    );
    assert_ne!(
        base,
        AnalysisCacheKey::new(10, Some(&tag("en-GB")), "english", 1, &words(&["that"]))
    );
    assert_ne!(
        base,
        AnalysisCacheKey::new(10, Some(&tag("en-US")), "none", 1, &words(&["that"]))
    );
    assert_ne!(
        base,
        AnalysisCacheKey::new(10, Some(&tag("en-US")), "english", 2, &words(&["that"]))
    );
    assert_ne!(
        base,
        AnalysisCacheKey::new(10, Some(&tag("en-US")), "english", 1, &words(&["this"]))
    );
}

#[test]
fn key_keeps_the_full_selected_tag() {
    let us = AnalysisCacheKey::new(10, Some(&tag("en-US")), "english", 1, &words(&[]));
    let gb = AnalysisCacheKey::new(10, Some(&tag("en-GB")), "english", 1, &words(&[]));
    assert_eq!(us.language, "en-us");
    assert_ne!(us, gb);
}
