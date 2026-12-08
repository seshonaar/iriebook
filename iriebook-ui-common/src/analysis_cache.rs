//! Analysis service and disk-cache orchestration.
//!
//! The service consumes an injected analyzer, resolves the narrow `AnalysisContext` once,
//! and treats old/unparseable cache shapes as a miss. Config/context failures are typed and
//! never masked by a cached result.

use crate::build_report::WordAnalysisStats;
use iriebook::engines::traits::WordAnalyzerEngine;
use iriebook::managers::analysis_context::AnalysisContext;
use iriebook::resource_access::file::{
    CachedAnalysis, CachedAnalysisStats, load_analysis_cache, read_file, save_analysis_cache,
};
use iriebook::utilities::book_language::LanguageSelection;
use serde::Serialize;
use specta::Type;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// Response from the analysis service.
#[derive(Debug, Clone, Serialize, Type)]
pub struct AnalysisResponse {
    pub stats: WordAnalysisStats,
    pub was_cached: bool,
    #[specta(type = f64)]
    pub cache_timestamp: u64,
    /// Selected BCP 47 tag, or `und`.
    pub language: String,
    pub selection: LanguageSelection,
    /// `romanian`, `english`, `german`, or `none`.
    pub defaults: String,
    pub defaults_policy_version: u32,
}

/// AppState-owned service. The analyzer is injected; this module never constructs it.
pub struct AnalysisService {
    analyzer: Arc<dyn WordAnalyzerEngine>,
    home: Option<PathBuf>,
}

impl AnalysisService {
    pub fn new(analyzer: Arc<dyn WordAnalyzerEngine>) -> Self {
        Self {
            analyzer,
            home: None,
        }
    }

    /// Test/embedded seam for the machine home that owns the global config layer.
    pub fn with_home(analyzer: Arc<dyn WordAnalyzerEngine>, home: PathBuf) -> Self {
        Self {
            analyzer,
            home: Some(home),
        }
    }

    pub fn get_or_compute(
        &self,
        book_path: &Path,
        library_path: &Path,
        force_refresh: bool,
    ) -> Result<AnalysisResponse, String> {
        let context = match &self.home {
            Some(home) => AnalysisContext::for_book_with_home(book_path, library_path, Some(home)),
            None => AnalysisContext::for_book(book_path, library_path),
        }
        .map_err(|error| error.to_string())?;

        if !force_refresh
            && let Ok(Some(cached)) = load_analysis_cache(book_path)
            && cached.key == context.cache_key
        {
            return Ok(self.response(
                word_stats_from_cached(cached.stats),
                true,
                cached.analysis_timestamp,
                &context,
            ));
        }

        let content = read_file(book_path).map_err(|error| format!("{error:#}"))?;
        let analysis = self
            .analyzer
            .analyze(&content, &context.config)
            .map_err(|error| error.to_string())?;

        let stats = word_stats(analysis);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        let cached = CachedAnalysis {
            key: context.cache_key.clone(),
            analysis_timestamp: now,
            stats: cached_stats(&stats),
        };
        if let Err(error) = save_analysis_cache(book_path, &cached) {
            tracing::warn!("Failed to save analysis cache: {error:#}");
        }

        Ok(self.response(stats, false, now, &context))
    }

    fn response(
        &self,
        stats: WordAnalysisStats,
        was_cached: bool,
        cache_timestamp: u64,
        context: &AnalysisContext,
    ) -> AnalysisResponse {
        AnalysisResponse {
            stats,
            was_cached,
            cache_timestamp,
            language: context
                .language
                .selected_tag
                .as_ref()
                .map(|tag| tag.as_str().to_owned())
                .unwrap_or_else(|| "und".to_owned()),
            selection: context.language.selection,
            defaults: context.defaults.as_str().to_owned(),
            defaults_policy_version: context.defaults_policy_version,
        }
    }
}

fn word_stats(
    analysis: iriebook::engines::analysis::word_analyzer::AnalysisResult,
) -> WordAnalysisStats {
    const TOP_WORDS_COUNT: usize = 100;
    let top_words: Vec<(String, usize)> = analysis
        .top_words
        .iter()
        .take(TOP_WORDS_COUNT)
        .map(|(word, count)| (word.clone(), count.0))
        .collect();
    WordAnalysisStats {
        total_words: analysis.total_words,
        unique_words: analysis.unique_words,
        excluded_count: analysis.excluded_count,
        top_words,
    }
}

fn cached_stats(stats: &WordAnalysisStats) -> CachedAnalysisStats {
    CachedAnalysisStats {
        total_words: stats.total_words,
        unique_words: stats.unique_words,
        excluded_count: stats.excluded_count,
        top_words: stats.top_words.clone(),
    }
}

fn word_stats_from_cached(stats: CachedAnalysisStats) -> WordAnalysisStats {
    WordAnalysisStats {
        total_words: stats.total_words,
        unique_words: stats.unique_words,
        excluded_count: stats.excluded_count,
        top_words: stats.top_words,
    }
}

#[cfg(test)]
#[path = "analysis_cache_tests.rs"]
mod tests;
