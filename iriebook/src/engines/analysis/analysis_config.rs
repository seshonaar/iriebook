//! Language-aware word-analysis defaults and effective-config composition.
//!
//! This is the single owner of built-in analysis defaults, legacy generated-config
//! interpretation and layer precedence. The analyzer engine remains language-free: it
//! receives only the resulting [`WordAnalysisConfig`].

use crate::resource_access::config::{WordAnalysisConfig, WordAnalysisConfigLayer};
use crate::utilities::translation::LanguageTag;
use std::collections::BTreeSet;

/// Version of the built-in language-default policy. Bump when the RO/EN/DE sets change.
pub const ANALYSIS_DEFAULTS_POLICY_VERSION: u32 = 1;

/// The exact six words written by the pre-M7 generated config. A version-0 layer that
/// contains them treats them as generated defaults, not explicit user words.
pub const LEGACY_ROMANIAN_DEFAULTS: [&str; 6] = ["într", "care", "este", "sunt", "dacă", "pentru"];

const ROMANIAN_DEFAULTS: &[&str] = &LEGACY_ROMANIAN_DEFAULTS;
const ENGLISH_DEFAULTS: &[&str] = &["that", "this", "with", "from", "have", "were"];
const GERMAN_DEFAULTS: &[&str] = &["aber", "dass", "eine", "nicht", "sich", "wird"];
const NO_DEFAULTS: &[&str] = &[];

/// The built-in defaults selected by the resolved book language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisDefaultsKind {
    Romanian,
    English,
    German,
    None,
}

impl AnalysisDefaultsKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Romanian => "romanian",
            Self::English => "english",
            Self::German => "german",
            Self::None => "none",
        }
    }

    pub fn words(self) -> &'static [&'static str] {
        match self {
            Self::Romanian => ROMANIAN_DEFAULTS,
            Self::English => ENGLISH_DEFAULTS,
            Self::German => GERMAN_DEFAULTS,
            Self::None => NO_DEFAULTS,
        }
    }
}

/// Pure language-defaults selector. Matching uses the primary subtag only.
pub struct AnalysisLanguageDefaults;

impl AnalysisLanguageDefaults {
    pub fn for_tag(tag: Option<&LanguageTag>) -> AnalysisDefaultsKind {
        let Some(tag) = tag else {
            return AnalysisDefaultsKind::None;
        };
        match tag.primary() {
            "ro" => AnalysisDefaultsKind::Romanian,
            "en" => AnalysisDefaultsKind::English,
            "de" => AnalysisDefaultsKind::German,
            _ => AnalysisDefaultsKind::None,
        }
    }
}

/// Effective analysis config plus the provenance accepted by the analysis response and
/// cache key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisConfigComposition {
    pub config: WordAnalysisConfig,
    pub defaults: AnalysisDefaultsKind,
    pub defaults_policy_version: u32,
    pub legacy_words_removed: bool,
}

/// The one composer for built-in language defaults and raw global/library layers.
pub struct AnalysisConfigComposer;

impl AnalysisConfigComposer {
    pub fn compose(
        global: Option<&WordAnalysisConfigLayer>,
        local: Option<&WordAnalysisConfigLayer>,
        language: Option<&LanguageTag>,
    ) -> AnalysisConfigComposition {
        let defaults = AnalysisLanguageDefaults::for_tag(language);
        let mut words = BTreeSet::new();
        words.extend(defaults.words().iter().map(|word| word.to_string()));

        let mut legacy_words_removed = false;
        for layer in [global, local].into_iter().flatten() {
            for word in &layer.config.excluded_words {
                if layer.defaults_version < 2
                    && LEGACY_ROMANIAN_DEFAULTS.contains(&word.as_str())
                {
                    legacy_words_removed = true;
                    continue;
                }
                words.insert(word.clone());
            }
        }

        AnalysisConfigComposition {
            config: WordAnalysisConfig {
                excluded_words: words.into_iter().collect(),
            },
            defaults,
            defaults_policy_version: ANALYSIS_DEFAULTS_POLICY_VERSION,
            legacy_words_removed,
        }
    }
}

#[cfg(test)]
#[path = "analysis_config_tests.rs"]
mod tests;
