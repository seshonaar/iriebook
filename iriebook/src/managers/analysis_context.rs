//! Narrow analysis context: the effective language/config/cache facts for one book.
//!
//! Composition lives here (managers) because it consumes book facts, raw config and the
//! analysis composer. Resource access remains loader/storage; utilities owns the cache key.

use crate::engines::analysis::analysis_config::{AnalysisConfigComposer, AnalysisDefaultsKind};
use crate::resource_access::book_language;
use crate::resource_access::config;
use crate::resource_access::file;
use crate::utilities::analysis_cache_key::AnalysisCacheKey;
use crate::utilities::book_language::BookLanguageSelection;
use crate::utilities::translation::LanguageTag;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum AnalysisContextError {
    #[error("book facts: {0}")]
    Book(String),
    #[error("analysis config: {0}")]
    Config(String),
    #[error("library root is required for analysis")]
    MissingLibraryRoot,
    #[error("analysis cache key: {0}")]
    CacheKey(String),
}

/// The effective facts analysis needs. Publication identity, options and series facts are
/// deliberately absent.
#[derive(Debug, Clone)]
pub struct AnalysisContext {
    pub book_path: PathBuf,
    pub library_root: PathBuf,
    pub language: BookLanguageSelection,
    pub config: crate::resource_access::config::WordAnalysisConfig,
    pub defaults: AnalysisDefaultsKind,
    pub defaults_policy_version: u32,
    pub cache_key: AnalysisCacheKey,
}

impl AnalysisContext {
    pub fn for_book(
        book_path: &Path,
        library_root: &Path,
    ) -> Result<Self, AnalysisContextError> {
        Self::for_book_with_home(book_path, library_root, dirs::home_dir().as_deref())
    }

    /// Test/injection seam for the machine home that owns the global config layer.
    pub fn for_book_with_home(
        book_path: &Path,
        library_root: &Path,
        home: Option<&Path>,
    ) -> Result<Self, AnalysisContextError> {
        if library_root.as_os_str().is_empty() || !library_root.is_dir() {
            return Err(AnalysisContextError::MissingLibraryRoot);
        }

        let facts = book_language::for_book(book_path)
            .map_err(|error| AnalysisContextError::Book(format!("{error:#}")))?;
        let layers = config::load_config_layers_with_home(library_root, home);
        if layers.has_issues() {
            return Err(AnalysisContextError::Config(
                layers.issues().collect::<Vec<_>>().join("; "),
            ));
        }

        let composition = AnalysisConfigComposer::compose(
            layers
                .global
                .config
                .as_ref()
                .map(|config| &config.word_analysis),
            layers
                .local
                .config
                .as_ref()
                .map(|config| &config.word_analysis),
            facts.language.selected_tag.as_ref(),
        );
        let content_mtime = file::get_file_modified_timestamp(book_path)
            .map_err(|error| AnalysisContextError::CacheKey(format!("{error:#}")))?;
        let cache_key = AnalysisCacheKey::new(
            content_mtime,
            facts.language.selected_tag.as_ref(),
            composition.defaults.as_str(),
            composition.defaults_policy_version,
            &composition.config.excluded_words,
        );

        Ok(Self {
            book_path: book_path.to_path_buf(),
            library_root: library_root.to_path_buf(),
            language: facts.language,
            config: composition.config,
            defaults: composition.defaults,
            defaults_policy_version: composition.defaults_policy_version,
            cache_key,
        })
    }

    pub fn selected_tag(&self) -> Option<&LanguageTag> {
        self.language.selected_tag.as_ref()
    }
}

#[cfg(test)]
#[path = "analysis_context_tests.rs"]
mod tests;
