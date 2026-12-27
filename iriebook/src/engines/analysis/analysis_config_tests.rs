use crate::engines::analysis::analysis_config::{
    ANALYSIS_DEFAULTS_POLICY_VERSION, AnalysisConfigComposer, AnalysisDefaultsKind,
    AnalysisLanguageDefaults,
};
use crate::resource_access::config::{WordAnalysisConfig, WordAnalysisConfigLayer};
use crate::utilities::translation::LanguageTag;
use std::collections::HashSet;

fn tag(value: &str) -> LanguageTag {
    LanguageTag::parse(value).unwrap()
}

fn layer(defaults_version: u32, words: &[&str]) -> WordAnalysisConfigLayer {
    WordAnalysisConfigLayer {
        defaults_version,
        config: WordAnalysisConfig {
            excluded_words: words.iter().map(|word| word.to_string()).collect(),
        },
    }
}

fn words(config: &WordAnalysisConfig) -> HashSet<String> {
    config.excluded_words.clone()
}

#[test]
fn default_config_is_neutral_and_current() {
    let config = WordAnalysisConfig::default();
    assert!(config.excluded_words.is_empty());

    let layer = WordAnalysisConfigLayer::default();
    assert_eq!(layer.defaults_version, 2);
    assert!(layer.config.excluded_words.is_empty());
}

#[test]
fn selector_maps_primary_language_subtags() {
    assert_eq!(
        AnalysisLanguageDefaults::for_tag(Some(&tag("ro-RO"))),
        AnalysisDefaultsKind::Romanian
    );
    assert_eq!(
        AnalysisLanguageDefaults::for_tag(Some(&tag("RO"))),
        AnalysisDefaultsKind::Romanian
    );
    assert_eq!(
        AnalysisLanguageDefaults::for_tag(Some(&tag("en-US"))),
        AnalysisDefaultsKind::English
    );
    assert_eq!(
        AnalysisLanguageDefaults::for_tag(Some(&tag("de-DE"))),
        AnalysisDefaultsKind::German
    );
    assert_eq!(
        AnalysisLanguageDefaults::for_tag(Some(&tag("fr-FR"))),
        AnalysisDefaultsKind::None
    );
    assert_eq!(
        AnalysisLanguageDefaults::for_tag(None),
        AnalysisDefaultsKind::None
    );
}

#[test]
fn composer_applies_romanian_defaults_without_layers() {
    let composition = AnalysisConfigComposer::compose(None, None, Some(&tag("ro-RO")));

    assert_eq!(composition.defaults, AnalysisDefaultsKind::Romanian);
    assert_eq!(
        composition.defaults_policy_version,
        ANALYSIS_DEFAULTS_POLICY_VERSION
    );
    assert!(!composition.legacy_words_removed);
    for word in ["într", "care", "este", "sunt", "dacă", "pentru"] {
        assert!(
            composition.config.excluded_words.contains(word),
            "missing Romanian default {word}"
        );
    }
}

#[test]
fn composer_does_not_leak_romanian_defaults_into_other_languages() {
    let composition = AnalysisConfigComposer::compose(None, None, Some(&tag("en-US")));

    assert_eq!(composition.defaults, AnalysisDefaultsKind::English);
    for romanian in ["într", "care", "este", "sunt", "dacă", "pentru"] {
        assert!(
            !composition.config.excluded_words.contains(romanian),
            "Romanian default leaked into English: {romanian}"
        );
    }
    for english in ["that", "this", "with", "from", "have", "were"] {
        assert!(
            composition.config.excluded_words.contains(english),
            "missing English default {english}"
        );
    }
}

#[test]
fn composer_merges_global_and_library_layers_additively() {
    let global = layer(2, &["globalword"]);
    let local = layer(2, &["localword", "globalword"]);
    let composition =
        AnalysisConfigComposer::compose(Some(&global), Some(&local), Some(&tag("de-DE")));

    assert_eq!(composition.defaults, AnalysisDefaultsKind::German);
    assert!(composition.config.excluded_words.contains("globalword"));
    assert!(composition.config.excluded_words.contains("localword"));
    for german in ["aber", "dass", "eine", "nicht", "sich", "wird"] {
        assert!(
            composition.config.excluded_words.contains(german),
            "missing German default {german}"
        );
    }
    for romanian in ["într", "care", "este", "sunt", "dacă", "pentru"] {
        assert!(!composition.config.excluded_words.contains(romanian));
    }
}

#[test]
fn legacy_layer_strips_generated_romanian_words_but_keeps_custom_words() {
    let legacy = layer(
        0,
        &[
            "într",
            "care",
            "este",
            "sunt",
            "dacă",
            "pentru",
            "customword",
        ],
    );
    let composition = AnalysisConfigComposer::compose(None, Some(&legacy), Some(&tag("en")));

    assert!(composition.legacy_words_removed);
    assert!(composition.config.excluded_words.contains("customword"));
    for romanian in ["într", "care", "este", "sunt", "dacă", "pentru"] {
        assert!(
            !composition.config.excluded_words.contains(romanian),
            "legacy default survived: {romanian}"
        );
    }
}

#[test]
fn current_layer_keeps_legacy_words_when_explicitly_configured() {
    let current = layer(
        2,
        &[
            "într",
            "care",
            "este",
            "sunt",
            "dacă",
            "pentru",
            "explicitword",
        ],
    );
    let composition = AnalysisConfigComposer::compose(None, Some(&current), Some(&tag("en")));

    assert!(!composition.legacy_words_removed);
    assert!(composition.config.excluded_words.contains("explicitword"));
    assert!(composition.config.excluded_words.contains("care"));
}

#[test]
fn an_explicit_current_layer_can_restore_a_legacy_word_after_an_older_layer() {
    let legacy = layer(0, &["care"]);
    let current = layer(2, &["care"]);
    let composition =
        AnalysisConfigComposer::compose(Some(&legacy), Some(&current), Some(&tag("fr-FR")));

    assert!(composition.legacy_words_removed);
    assert!(
        composition.config.excluded_words.contains("care"),
        "the later explicit layer must win the union"
    );
}

#[test]
fn legacy_layer_serde_defaults_to_version_zero() {
    let legacy: WordAnalysisConfigLayer =
        serde_json::from_str(r#"{"excluded_words":["care"]}"#).unwrap();
    assert_eq!(legacy.defaults_version, 0);
    assert!(legacy.config.excluded_words.contains("care"));

    let current: WordAnalysisConfigLayer =
        serde_json::from_str(r#"{"defaults_version":2,"excluded_words":["care"]}"#).unwrap();
    assert_eq!(current.defaults_version, 2);
    assert!(current.config.excluded_words.contains("care"));
}

#[test]
fn no_resolved_language_has_no_built_in_defaults() {
    let composition = AnalysisConfigComposer::compose(None, None, None);
    assert_eq!(composition.defaults, AnalysisDefaultsKind::None);
    assert!(composition.config.excluded_words.is_empty());
}

#[test]
fn effective_config_is_deterministic_for_the_same_set() {
    let first = layer(2, &["one", "two", "three"]);
    let second = layer(2, &["three", "one", "two"]);
    let a = AnalysisConfigComposer::compose(None, Some(&first), Some(&tag("en")));
    let b = AnalysisConfigComposer::compose(None, Some(&second), Some(&tag("en")));

    assert_eq!(words(&a.config), words(&b.config));
}
