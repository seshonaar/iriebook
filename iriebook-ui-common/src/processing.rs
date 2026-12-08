use crate::build_report::{
    BuildReportView, BuildSourceView, book_name_for, outcome_from_result, produced_formats,
};
use crate::load_book_config;
use crate::ui_state::{PublishEnabled, WordStatsEnabled};
use iriebook::utilities::types::PublicationOptions;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri_specta::Event;

/// Word analysis statistics for UI display
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct WordAnalysisStats {
    /// Total words in document
    #[specta(type = u32)]
    pub total_words: usize,
    /// Unique words after filtering
    #[specta(type = u32)]
    pub unique_words: usize,
    /// Number of stopwords excluded
    #[specta(type = u32)]
    pub excluded_count: usize,
    /// Top words with their counts (up to 100)
    #[specta(type = Vec<(String, u32)>)]
    pub top_words: Vec<(String, usize)>,
}

/// Trait for book processing (for testability)
///
/// Implementations handle the actual book processing pipeline.
/// This abstraction allows for easy mocking in tests.
pub trait BookProcessor: Send + Sync {
    /// Process a book file
    ///
    /// # Arguments
    /// * `book_path` - Path to the book's markdown file
    /// * `config_root` - Library root containing config.json overrides
    /// * `publish` - Whether to generate ebook files (EPUB/Kindle)
    /// * `word_stats` - Whether to generate word frequency statistics
    ///
    /// # Returns
    /// * A build report describing what was produced, what blocked the build, or what failed.
    fn process(
        &self,
        book_path: &Path,
        config_root: Option<&Path>,
        publish: PublishEnabled,
        word_stats: WordStatsEnabled,
        publication_options: PublicationOptions,
    ) -> BuildReportView;
}

/// Default book processor using the real processing pipeline
pub struct DefaultBookProcessor;

impl BookProcessor for DefaultBookProcessor {
    fn process(
        &self,
        book_path: &Path,
        config_root: Option<&Path>,
        publish: PublishEnabled,
        word_stats: WordStatsEnabled,
        publication_options: PublicationOptions,
    ) -> BuildReportView {
        process_single_book(
            book_path,
            config_root,
            publish,
            word_stats,
            publication_options,
        )
    }
}

/// Messages sent from background processing to UI
#[derive(Debug, Clone)]
pub enum ProcessingMessage {
    /// Processing started for a book
    Started { book_name: String },
    /// Progress update for a book
    Progress { book_name: String, message: String },
    /// Book processing completed
    Completed {
        book_name: String,
        success: bool,
        message: String,
        word_stats: Option<WordAnalysisStats>,
        output_path: Option<PathBuf>,
    },
    /// All books processed
    AllDone,
}

/// Events emitted during book processing (serializable for Tauri events)
///
/// A report is a handful of small fields; the enum stays inline because each event is
/// short-lived and an extra box only adds indirection to the hot message path.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(tag = "type")]
pub enum ProcessingEvent {
    /// Processing started for a book
    #[serde(rename = "started")]
    Started {
        #[specta(type = u32)]
        book_index: usize,
        book_name: String,
    },
    /// Book processing completed
    #[serde(rename = "completed")]
    Completed {
        #[specta(type = u32)]
        book_index: usize,
        /// Book name for identification in analysis results
        book_name: String,
        /// What actually happened; `outcome` says whether an ebook exists.
        report: BuildReportView,
    },
    /// All books processed
    #[serde(rename = "all_done")]
    AllDone {
        #[specta(type = u32)]
        total_books: usize,
        /// Books whose processing failed, including validation failures.
        #[specta(type = u32)]
        failed_books: usize,
    },
}

/// Event wrapper for processing updates (for tauri-specta type-safe events)
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct ProcessingUpdateEvent(pub ProcessingEvent);

/// Event wrapper for git operation progress messages (for tauri-specta type-safe events)
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct GitOperationProgressEvent(pub String);

/// Event wrapper for Google Docs sync progress messages (for tauri-specta type-safe events)
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct GoogleDocsProgressEvent(pub String);

/// What happened to one book during a Google Docs sync.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SyncBookOutcome {
    /// The manuscript was downloaded; the embedded report says whether the build succeeded.
    Downloaded { report: BuildReportView },
    /// The manuscript itself could not be downloaded.
    DownloadFailed { message: String },
}

/// Events emitted during batch Google Docs sync
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(tag = "type")]
pub enum GoogleDocsBatchSyncEvent {
    /// Sync started for a book
    #[serde(rename = "started")]
    Started {
        #[specta(type = u32)]
        book_index: usize,
        book_name: String,
    },
    /// Progress update for a book
    #[serde(rename = "progress")]
    Progress {
        #[specta(type = u32)]
        book_index: usize,
        book_name: String,
        message: String,
    },
    /// Book sync completed
    #[serde(rename = "completed")]
    Completed {
        #[specta(type = u32)]
        book_index: usize,
        book_name: String,
        outcome: SyncBookOutcome,
    },
    /// All books synced
    #[serde(rename = "all_done")]
    AllDone {
        #[specta(type = u32)]
        total_books: usize,
        /// Books whose requested formats were all produced.
        #[specta(type = u32)]
        built_count: usize,
        /// Books downloaded but not built (blocked or failed build).
        #[specta(type = u32)]
        not_built_count: usize,
        /// Books whose manuscript could not be downloaded.
        #[specta(type = u32)]
        download_failed_count: usize,
    },
}

/// Event wrapper for batch Google Docs sync updates (for tauri-specta type-safe events)
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct GoogleDocsBatchSyncUpdateEvent(pub GoogleDocsBatchSyncEvent);

/// Event to signal that the book list has changed and UI should refresh
/// Emitted after git operations that could modify the book list (clone, sync, save)
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct BookListChangedEvent {}

/// Event emitted when a cover should be reloaded
/// The UI should query cover status after receiving this event
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct CoverReloadEvent {
    pub book_path: String,
}

/// Status of cover loading operation
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CoverStatus {
    /// Not started loading yet
    NotStarted,
    /// Currently loading thumbnail
    Loading,
    /// Thumbnail ready with data URL
    Ready {
        data_url: String,
        #[specta(type = u32)]
        width: u32,
        #[specta(type = u32)]
        height: u32,
    },
    /// Error during loading
    Error { message: String },
}

/// Framework-agnostic state machine for processing multiple books sequentially
///
/// This struct manages the processing queue and determines which book to process next.
/// It contains no framework-specific code and can be used by any UI implementation.
#[derive(Debug, Clone)]
pub struct BookProcessingQueue {
    books: Vec<crate::ui_state::BookInfo>,
    current_index: usize,
    publish: PublishEnabled,
    word_stats: WordStatsEnabled,
}

impl BookProcessingQueue {
    /// Create a new processing queue
    pub fn new(
        books: Vec<crate::ui_state::BookInfo>,
        publish: PublishEnabled,
        word_stats: WordStatsEnabled,
    ) -> Self {
        Self {
            books,
            current_index: 0,
            publish,
            word_stats,
        }
    }

    /// Get the current book to process (if any)
    pub fn current_book(&self) -> Option<&crate::ui_state::BookInfo> {
        self.books.get(self.current_index)
    }

    /// Move to the next book in the queue
    pub fn advance(&mut self) {
        self.current_index += 1;
    }

    /// Check if there are more books to process
    pub fn has_more(&self) -> bool {
        self.current_index < self.books.len()
    }

    /// Get the publish setting
    pub fn publish_enabled(&self) -> PublishEnabled {
        self.publish
    }

    /// Get the word stats setting
    pub fn word_stats_enabled(&self) -> WordStatsEnabled {
        self.word_stats
    }

    /// Get total number of books in queue
    pub fn total_books(&self) -> usize {
        self.books.len()
    }

    /// Get current processing index
    pub fn current_index(&self) -> usize {
        self.current_index
    }
}

/// Process a single book using the iriebook library
///
/// This function creates an EbookPublicationManager and processes the book
/// according to the provided options.
pub fn process_single_book(
    book_path: &Path,
    config_root: Option<&Path>,
    publish: PublishEnabled,
    word_stats: WordStatsEnabled,
    publication_options: PublicationOptions,
) -> BuildReportView {
    build_report(
        book_path,
        config_root,
        publish,
        word_stats,
        publication_options,
    )
    .unwrap_or_else(|error| {
        BuildReportView::failed(book_path, publication_options, format!("{error:#}"))
    })
}

fn build_report(
    book_path: &Path,
    config_root: Option<&Path>,
    publish: PublishEnabled,
    word_stats: WordStatsEnabled,
    publication_options: PublicationOptions,
) -> anyhow::Result<BuildReportView> {
    use iriebook::{
        engines::{
            analysis::word_analyzer::WordAnalyzer,
            text_processing::{
                markdown_transform::MarkdownTransformer, quote_fixer::QuoteFixer,
                whitespace_trimmer::WhitespaceTrimmer, word_replacement::WordReplacer,
            },
            validation::validator::Validator,
        },
        managers::ebook_publication::{EbookPublicationManager, PublishArgs},
        resource_access::{
            archive::ZipArchiver, calibre::CalibreConverter, file, git::GitClient,
            pandoc::PandocConverter, publication_context,
            series_catalog::WorkspaceSeriesCandidateProvider,
        },
    };

    let context = publication_context::for_book(book_path, publication_options)?;

    // Create the manager with all dependencies
    let manager = EbookPublicationManager::new(
        Arc::new(Validator),
        Arc::new(QuoteFixer),
        Arc::new(WhitespaceTrimmer),
        Arc::new(WordAnalyzer),
        Arc::new(MarkdownTransformer),
        Arc::new(WordReplacer::new()),
        iriebook::engines::default_image_reference_validator(),
        Arc::new(PandocConverter),
        Arc::new(CalibreConverter),
        Arc::new(ZipArchiver),
        Arc::new(GitClient),
        Arc::new(WorkspaceSeriesCandidateProvider::new(
            file::get_book_folder(book_path),
        )),
    );

    // Load metadata to get replace pairs
    let replace_pairs = load_book_config(book_path)
        .ok()
        .flatten()
        .and_then(|config| config.replace_pairs);

    // Process the book
    let result = manager.publish(PublishArgs {
        context,
        output_path: None,
        enable_word_stats: word_stats.is_enabled(),
        enable_publishing: publish.is_enabled(),
        config_root,
        replace_pairs: replace_pairs.as_deref(),
    })?;

    // A validation failure means no ebook was produced. It stays a structured outcome so
    // the surface can list every refused mark instead of flattening it to one string.
    if !result.validation_passed {
        let error = result
            .validation_error
            .clone()
            .unwrap_or_else(|| "the book did not pass validation".to_string());
        return Ok(BuildReportView {
            book_path: book_path.to_string_lossy().into_owned(),
            book_name: book_name_for(book_path),
            source: BuildSourceView::Local,
            requested: publication_options.normalized(),
            produced: Vec::new(),
            outcome: outcome_from_result(&result),
            message: format!("Ebook not generated: {error}"),
            word_stats: None,
            output_path: None,
        });
    }

    // Format the result message
    let mut output = String::new();
    let mut word_stats = None;

    output.push_str(&format!(
        "✓ Processed: {}\n",
        book_path.file_name().unwrap_or_default().to_string_lossy()
    ));

    output.push_str(&format!(
        "  - Double quotes converted: {}\n",
        result.quotes_converted
    ));
    output.push_str(&format!(
        "  - Single quotes converted: {}\n",
        result.single_quotes_converted
    ));
    output.push_str(&format!(
        "  - Apostrophes converted: {}\n",
        result.apostrophes_converted
    ));

    let total_whitespace = result.spaces_collapsed
        + result.tabs_converted
        + result.blank_lines_removed
        + result.lines_trimmed;

    output.push_str(&format!(
        "  - Whitespace cleaned: {} locations\n",
        total_whitespace
    ));

    if let Some(word_analysis) = &result.word_analysis {
        output.push_str(&format!("  - Total words: {}\n", word_analysis.total_words));
        output.push_str(&format!(
            "  - Unique words: {}\n",
            word_analysis.unique_words
        ));

        // Extract top words for UI display (limit to 100)
        const TOP_WORDS_COUNT_IN_UI: usize = 100;
        let top_words: Vec<(String, usize)> = word_analysis
            .top_words
            .iter()
            .take(TOP_WORDS_COUNT_IN_UI)
            .map(|(w, c)| (w.clone(), *c))
            .collect();

        word_stats = Some(WordAnalysisStats {
            total_words: word_analysis.total_words,
            unique_words: word_analysis.unique_words,
            excluded_count: word_analysis.excluded_count,
            top_words,
        });
    }

    let output_path_clone = result.output_path.clone();

    if let Some(output_path) = &result.output_path {
        output.push_str(&format!("  - Output: {}\n", output_path.display()));
    }

    if let Some(epub_output_path) = &result.epub_output_path {
        output.push_str(&format!("  - EPUB: {}\n", epub_output_path.display()));
    }

    if let Some(pdf_output_path) = &result.pdf_output_path {
        output.push_str(&format!("  - PDF: {}\n", pdf_output_path.display()));
    }

    if let Some(azw3_output_path) = &result.azw3_output_path {
        output.push_str(&format!("  - AZW3: {}\n", azw3_output_path.display()));
    }

    if let Some(summary_path) = &result.summary_path {
        output.push_str(&format!("  - Summary: {}\n", summary_path.display()));
    }

    // Add command outputs if any
    if !result.command_outputs.is_empty() {
        output.push_str("\n📋 Command Outputs:\n");
        for cmd_output in &result.command_outputs {
            output.push_str(&format!("  - {}\n", cmd_output));
        }
    }

    Ok(BuildReportView {
        book_path: book_path.to_string_lossy().into_owned(),
        book_name: book_name_for(book_path),
        source: BuildSourceView::Local,
        requested: publication_options.normalized(),
        produced: produced_formats(&result),
        outcome: outcome_from_result(&result),
        message: output,
        word_stats,
        output_path: output_path_clone.map(|path| path.to_string_lossy().into_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_processing_message_debug() {
        let msg = ProcessingMessage::Started {
            book_name: "test.md".to_string(),
        };
        assert!(format!("{:?}", msg).contains("Started"));
    }

    #[test]
    fn test_processing_message_clone() {
        let msg = ProcessingMessage::Progress {
            book_name: "test.md".to_string(),
            message: "Processing...".to_string(),
        };
        let cloned = msg.clone();
        match cloned {
            ProcessingMessage::Progress { book_name, .. } => {
                assert_eq!(book_name, "test.md");
            }
            _ => panic!("Expected Progress message"),
        }
    }

    #[test]
    fn test_process_single_book_nonexistent_file() {
        let path = PathBuf::from("/nonexistent/file.md");
        let report = process_single_book(
            &path,
            None,
            PublishEnabled::new(false),
            WordStatsEnabled::new(false),
            PublicationOptions::default(),
        );
        assert!(!report.outcome.is_built());
        assert!(matches!(
            report.outcome,
            crate::build_report::BuildOutcomeView::Failed { .. }
        ));
    }

    #[test]
    fn unbalanced_quotes_are_a_blocked_build_with_every_finding() {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("book.md");
        std::fs::write(&book, "# Book\n\nHe said \"one.\n\nShe said \"two.\n").unwrap();

        let report = process_single_book(
            &book,
            None,
            PublishEnabled::new(true),
            WordStatsEnabled::new(false),
            PublicationOptions::default(),
        );

        assert!(
            !report.outcome.is_built(),
            "a book that produced no ebook must not report success"
        );
        match &report.outcome {
            crate::build_report::BuildOutcomeView::Blocked { findings } => {
                assert_eq!(findings.len(), 2);
                assert!(findings.iter().all(|finding| finding.mark == "\""));
                assert!(report.message.contains("Ebook not generated"));
            }
            other => panic!("expected a blocked build, got {other:?}"),
        }
    }
}
