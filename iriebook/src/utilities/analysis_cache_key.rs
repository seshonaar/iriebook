//! Typed, canonical identity for a word-analysis cache entry.
//!
//! The key is intentionally primitive: it must not import analysis engines or resource
//! access types. The caller supplies the defaults identity string and the effective word
//! set; the key owns the canonical digest.

use crate::utilities::hash::sha256_hex;
use crate::utilities::translation::LanguageTag;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const ANALYSIS_CACHE_FORMAT_VERSION: u32 = 2;

/// Everything that can make the same book content produce different analysis stats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisCacheKey {
    pub format_version: u32,
    /// File mtime is explicit; this is not a content hash.
    pub content_mtime: u64,
    /// Selected BCP 47 tag, or `und`.
    pub language: String,
    /// Defaults identity (`romanian`, `english`, `german`, `none`).
    pub defaults: String,
    pub defaults_policy_version: u32,
    /// Lowercase SHA-256 over the canonical effective word set.
    pub excluded_words_digest: String,
}

impl AnalysisCacheKey {
    pub fn new(
        content_mtime: u64,
        language: Option<&LanguageTag>,
        defaults: &str,
        defaults_policy_version: u32,
        excluded_words: &HashSet<String>,
    ) -> Self {
        Self {
            format_version: ANALYSIS_CACHE_FORMAT_VERSION,
            content_mtime,
            language: language
                .map(LanguageTag::as_str)
                .unwrap_or("und")
                .to_owned(),
            defaults: defaults.to_owned(),
            defaults_policy_version,
            excluded_words_digest: canonical_excluded_words_digest(excluded_words),
        }
    }
}

/// Canonical, order-independent digest. Length-prefixing keeps adjacent words unambiguous.
pub fn canonical_excluded_words_digest(excluded_words: &HashSet<String>) -> String {
    let mut words: Vec<&str> = excluded_words.iter().map(String::as_str).collect();
    words.sort_unstable();
    words.dedup();
    let mut payload = String::new();
    for word in words {
        payload.push_str(&word.len().to_string());
        payload.push(':');
        payload.push_str(word);
        payload.push('\n');
    }
    sha256_hex(&payload)
}

#[cfg(test)]
#[path = "analysis_cache_key_tests.rs"]
mod tests;
