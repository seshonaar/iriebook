//! Ebook Publication Manager
//!
//! Orchestrates the complete ebook publication pipeline following the
//! Righting Software Method. This Manager component coordinates the workflow
//! but implements ZERO business logic - all processing is delegated to Engines.
//!
//! Pipeline stages:
//! 1. Input & Validation
//! 2. Content Processing (quotes, whitespace, word analysis)
//! 3. Output Generation (files, EPUB, Kindle)
//! 4. Results Display

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::engines::analysis::analysis_config::AnalysisConfigComposer;
use crate::engines::default_content_image_reference_engine;
use crate::engines::text_processing::markdown_transform::strip_leading_markdown_h1;
use crate::engines::traits::{
    ImageReferenceValidationEngine, MarkdownTransformEngine, PreviousBooksOutcome,
    QuoteFixerEngine, ValidatorEngine, WhitespaceTrimmerEngine, WordAnalyzerEngine,
    WordReplacementEngine,
};
use crate::engines::translation::series_selection::select_series_previous_books;
use crate::resource_access::content_images as content_image_store;
use crate::resource_access::publication_provenance::{
    capture_publication_inputs, write_publication_output_stamp,
};
use crate::resource_access::series_catalog::SeriesCandidateProvider;
use crate::resource_access::traits::{ArchiveAccess, CalibreAccess, GitAccess, PandocAccess};
use crate::resource_access::{config, file};
use crate::utilities::book_style;
use crate::utilities::publication_context::PublicationContext;
use crate::utilities::publication_findings::ValidationFinding;
use crate::utilities::publication_language::PublicationLanguageSummary;
use crate::utilities::publication_provenance::PublicationInputSnapshot;
use crate::utilities::series::{SeriesRequest, SeriesSelection, SeriesStatus};
use crate::utilities::types::{
    BookMetadata, BookRevisionInfo, PdfPageProfile, ReplacePair, SeriesBook, roman_numeral,
};

/// Publication limitations that must be disclosed, not hidden in comments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicationLimitation {
    /// PDF metadata carries the resolved language, but LaTeX/Babel hyphenation support
    /// varies by installation and is not an acceptance claim.
    PdfLanguageHyphenation,
}

/// Result of the complete ebook publication process
/// Contains all data produced by the pipeline for the Client to display
#[derive(Debug, Default)]
pub struct PublicationResult {
    /// Number of bytes read from input
    pub bytes_read: usize,
    /// Whether validation passed
    pub validation_passed: bool,
    /// Validation error message (if validation failed)
    pub validation_error: Option<String>,
    /// Every issue the validation rule refused, in manuscript order.
    pub validation_findings: Vec<ValidationFinding>,
    /// Number of double quotes converted
    pub quotes_converted: usize,
    /// Number of single dialogue quotes converted
    pub single_quotes_converted: usize,
    /// Number of apostrophes converted
    pub apostrophes_converted: usize,
    /// Number of spaces collapsed
    pub spaces_collapsed: usize,
    /// Number of tabs converted
    pub tabs_converted: usize,
    /// Number of blank lines removed
    pub blank_lines_removed: usize,
    /// Number of lines trimmed
    pub lines_trimmed: usize,
    /// Number of word replacements made
    pub replacements_made: usize,
    /// Word analysis results (None if disabled)
    pub word_analysis: Option<WordAnalysisResult>,
    /// Output file path (if written)
    pub output_path: Option<PathBuf>,
    /// EPUB output file path (if generated)
    pub epub_output_path: Option<PathBuf>,
    /// PDF output file path (if generated)
    pub pdf_output_path: Option<PathBuf>,
    /// AZW3 output file path (if generated)
    pub azw3_output_path: Option<PathBuf>,
    /// Summary file path (if written)
    pub summary_path: Option<PathBuf>,
    /// Command outputs from external tools (pandoc, calibre, archive)
    pub command_outputs: Vec<String>,
    /// Resolved publication language summary for callers that disclose without re-resolving.
    pub language: Option<PublicationLanguageSummary>,
    /// Whether the previous-books page was rendered, unnecessary, or skipped for lack of labels.
    pub previous_books: PreviousBooksOutcome,
    /// Typed series selection, or `None` when publishing/validation did not evaluate series.
    pub series: Option<SeriesSelection>,
    /// Typed limitations the caller must disclose.
    pub limitations: Vec<PublicationLimitation>,
}

impl PublicationResult {
    pub fn validation_failure(bytes_read: usize, error: impl Into<String>) -> Self {
        Self {
            bytes_read,
            validation_passed: false,
            validation_error: Some(error.into()),
            ..Default::default()
        }
    }
}

/// Word analysis results for display
#[derive(Debug)]
pub struct WordAnalysisResult {
    /// Total words in document
    pub total_words: usize,
    /// Unique words after filtering
    pub unique_words: usize,
    /// Number of stopwords excluded
    pub excluded_count: usize,
    /// Top words with their counts
    pub top_words: Vec<(String, usize)>,
}

/// Arguments for the publish method.
///
/// The caller composes `PublicationContext` once; the manager consumes it and does not
/// resolve language or reload metadata.
#[derive(Debug)]
pub struct PublishArgs<'a> {
    pub context: PublicationContext,
    pub output_path: Option<&'a Path>,
    pub enable_word_stats: bool,
    pub enable_publishing: bool,
    pub config_root: Option<&'a Path>,
    pub replace_pairs: Option<&'a [ReplacePair]>,
}

/// Manager for orchestrating ebook publication workflow
pub struct EbookPublicationManager {
    validator: Arc<dyn ValidatorEngine>,
    quote_fixer: Arc<dyn QuoteFixerEngine>,
    whitespace_trimmer: Arc<dyn WhitespaceTrimmerEngine>,
    word_analyzer: Arc<dyn WordAnalyzerEngine>,
    markdown_transformer: Arc<dyn MarkdownTransformEngine>,
    word_replacer: Arc<dyn WordReplacementEngine>,
    image_reference_validator: Arc<dyn ImageReferenceValidationEngine>,
    pandoc_access: Arc<dyn PandocAccess>,
    calibre_access: Arc<dyn CalibreAccess>,
    archive_access: Arc<dyn ArchiveAccess>,
    git_access: Arc<dyn GitAccess>,
    series_candidate_provider: Arc<dyn SeriesCandidateProvider>,
}

impl EbookPublicationManager {
    /// Creates a new EbookPublicationManager with injected Engine and Resource Access dependencies
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        validator: Arc<dyn ValidatorEngine>,
        quote_fixer: Arc<dyn QuoteFixerEngine>,
        whitespace_trimmer: Arc<dyn WhitespaceTrimmerEngine>,
        word_analyzer: Arc<dyn WordAnalyzerEngine>,
        markdown_transformer: Arc<dyn MarkdownTransformEngine>,
        word_replacer: Arc<dyn WordReplacementEngine>,
        image_reference_validator: Arc<dyn ImageReferenceValidationEngine>,
        pandoc_access: Arc<dyn PandocAccess>,
        calibre_access: Arc<dyn CalibreAccess>,
        archive_access: Arc<dyn ArchiveAccess>,
        git_access: Arc<dyn GitAccess>,
        series_candidate_provider: Arc<dyn SeriesCandidateProvider>,
    ) -> Self {
        Self {
            validator,
            quote_fixer,
            whitespace_trimmer,
            word_analyzer,
            markdown_transformer,
            word_replacer,
            image_reference_validator,
            pandoc_access,
            calibre_access,
            archive_access,
            git_access,
            series_candidate_provider,
        }
    }

    /// Execute the complete publication pipeline
    ///
    /// This method orchestrates the entire ebook processing workflow:
    /// - Reads and validates input file
    /// - Processes content (quotes, whitespace, word analysis, replacements)
    /// - Generates output files (markdown, EPUB, Kindle) if publishing enabled
    /// - Returns structured result data for Client to display
    ///
    /// # Arguments
    /// * `args` - PublishArgs containing all parameters
    ///
    /// # Returns
    /// * `Ok(PublicationResult)` - Structured processing results
    /// * `Err` - Processing error
    pub fn publish(&self, args: PublishArgs<'_>) -> Result<PublicationResult> {
        let context = &args.context;
        let input_path = context.book_path.as_path();
        let output_path = args.output_path;
        let enable_word_stats = args.enable_word_stats;
        let enable_publishing = args.enable_publishing;
        let publication_options = context.publication_options.normalized();
        let config_root = args.config_root;
        let book_config = file::load_book_config(input_path)?.unwrap_or_default();
        let config_replace_pairs = book_config.replace_pairs.as_deref();
        let replace_pairs = args.replace_pairs.or(config_replace_pairs);
        let pdf_profile = publication_options.pdf_profile;
        let language = context.language_summary();

        // Vector to collect command outputs
        let mut command_outputs = Vec::new();

        // Stage 1: Input & Validation
        let raw_content = file::read_file(input_path)?;
        let content = strip_leading_markdown_h1(&raw_content);
        // Findings are reported against the manuscript the user edits, while validation runs
        // on the stripped content the pipeline publishes. Keep the line numbers honest.
        let stripped_line_count = raw_content
            .lines()
            .count()
            .saturating_sub(content.lines().count());
        let bytes_read = content.len();

        // Validate content - capture errors to display nicely instead of bubbling up
        let validation_policy = context.language.quote_conversion().validation_policy();
        let (validation_passed, validation_error) = match self
            .validator
            .validate(&content, validation_policy)
        {
            Ok(()) => (true, None),
            Err(err) => {
                let mut result = PublicationResult::validation_failure(bytes_read, err.to_string());
                result.validation_findings = self.validator.findings(&content, validation_policy);
                for finding in &mut result.validation_findings {
                    finding.line += stripped_line_count;
                }
                result.language = Some(language.clone());
                return Ok(result);
            }
        };

        // Stage 2: Content Processing
        let quote_result = self
            .quote_fixer
            .convert(&content, context.language.quote_conversion())?;
        let trimming_result = self.whitespace_trimmer.trim(&quote_result.content)?;

        // Word replacement (last in the chain)
        let replacement_result = match replace_pairs {
            Some(pairs) if !pairs.is_empty() => self
                .word_replacer
                .replace(&trimming_result.content, pairs)?,
            _ => crate::engines::traits::ReplacementResult {
                content: trimming_result.content.clone(),
                replacements_made: 0,
            },
        };

        let current_dir = file::get_book_folder(input_path);
        let config_dir = config_root.unwrap_or(&current_dir);
        let config_layers = config::load_config_layers(config_dir);
        for issue in config_layers.issues() {
            command_outputs.push(format!("config: {issue}"));
        }
        let mut effective_pdf_config = config_layers.merged_pdf();
        let analysis_config = AnalysisConfigComposer::compose(
            config_layers
                .global
                .config
                .as_ref()
                .map(|config| &config.word_analysis),
            config_layers
                .local
                .config
                .as_ref()
                .map(|config| &config.word_analysis),
            context.selected_language_tag.as_ref(),
        );
        let pdf_profile = file::load_pdf_profile_document(input_path, pdf_profile)?;
        effective_pdf_config.enabled = pdf_profile.render.enabled;
        effective_pdf_config.page_width = pdf_profile.page.width.to_string();
        effective_pdf_config.page_height = pdf_profile.page.height.to_string();
        effective_pdf_config.title_page = pdf_profile.title_page.clone();
        effective_pdf_config.font_family = pdf_profile.render.font_family.clone();
        effective_pdf_config.font_size = pdf_profile.render.font_size.clone();
        effective_pdf_config.line_spacing = pdf_profile.render.line_spacing;
        effective_pdf_config.inner_margin = pdf_profile.render.inner_margin.clone();
        effective_pdf_config.outer_margin = pdf_profile.render.outer_margin.clone();
        effective_pdf_config.top_margin = pdf_profile.render.top_margin.clone();
        effective_pdf_config.bottom_margin = pdf_profile.render.bottom_margin.clone();
        effective_pdf_config.justified = pdf_profile.render.justified;
        effective_pdf_config.pdf_engine = pdf_profile.render.pdf_engine.clone();

        let publication_inputs = if enable_publishing && publication_options.generates_ebook_files()
        {
            match capture_publication_inputs(context, replace_pairs, &raw_content) {
                Ok(inputs) => Some(inputs),
                Err(error) => {
                    command_outputs.push(format!("provenance: {error:#}"));
                    None
                }
            }
        } else {
            None
        };

        // Conditionally analyze words based on enable_word_stats flag
        let word_analysis = match enable_word_stats {
            true => {
                let analysis_result = self
                    .word_analyzer
                    .analyze(&replacement_result.content, &analysis_config.config)?;
                Some(WordAnalysisResult {
                    total_words: analysis_result.total_words,
                    unique_words: analysis_result.unique_words,
                    excluded_count: analysis_result.excluded_count,
                    top_words: analysis_result
                        .top_words
                        .into_iter()
                        .map(|(word, count)| (word, count.0))
                        .collect(),
                })
            }
            false => None,
        };

        // Stage 3: Output Generation
        let mut previous_books_outcome = PreviousBooksOutcome::NotNeeded;
        let mut series_selection = None;
        let mut limitations = Vec::new();
        let (
            output_path_result,
            epub_output_path_result,
            pdf_output_path_result,
            azw3_output_path_result,
            summary_path_result,
        ) = if !enable_publishing {
            // Publishing disabled: don't write files
            (None, None, None, None, None)
        } else {
            // Publishing enabled: write files and generate ebooks
            let final_output_path = match output_path {
                Some(path) => path.to_path_buf(),
                None => file::generate_output_path(input_path)?,
            };

            // Get book folder for copyright.txt lookup
            let book_folder = file::get_book_folder(input_path);

            let metadata = &context.metadata;

            // Generate copyright page if copyright.txt exists
            let revision_info = self.get_book_revision_info(&book_folder);
            let copyright_page = self.markdown_transformer.generate_copyright_page(
                &book_folder,
                metadata,
                revision_info.as_ref(),
            )?;

            let selection = self.evaluate_series(context);
            let previous_books = series_books(&selection);
            series_selection = Some(selection);
            if book_style::previous_books_enabled(metadata) {
                previous_books_outcome = self
                    .markdown_transformer
                    .generate_previous_books_page_with_heading(
                        &book_folder,
                        context.language.labels(),
                        book_style::previous_books_heading_override(metadata),
                        &previous_books,
                    )?;
            }
            let pdf_only_copyright_block = self
                .markdown_transformer
                .generate_pdf_only_copyright_block(&pdf_profile.copyright);

            let manifest = match content_image_store::load_layout_manifest(input_path) {
                Ok(manifest) => manifest,
                Err(error) => {
                    let mut result =
                        PublicationResult::validation_failure(bytes_read, error.to_string());
                    result.language = Some(language);
                    return Ok(result);
                }
            };
            if manifest
                .values()
                .any(|settings| settings.placement.is_some())
            {
                let referenced = match default_content_image_reference_engine()
                    .referenced_targets(&content)
                {
                    Ok(targets) => targets,
                    Err(error) => {
                        let mut result =
                            PublicationResult::validation_failure(bytes_read, error.to_string());
                        result.language = Some(language);
                        return Ok(result);
                    }
                };
                if let Some((relative_path, _)) =
                    manifest.iter().find(|(relative_path, settings)| {
                        settings.placement.is_some()
                            && referenced.iter().any(|target| target == *relative_path)
                    })
                {
                    let message = format!(
                        "Content image '{relative_path}' is placed automatically by its page placement and cannot also be referenced in the manuscript; remove its directive or Markdown reference from the manuscript"
                    );
                    let mut result = PublicationResult::validation_failure(bytes_read, message);
                    result.language = Some(language);
                    return Ok(result);
                }
            }

            // Transform the manuscript only: generated front matter is already Markdown
            // and must keep its paragraph and list structure for Pandoc.
            let formatted_manuscript = match self
                .markdown_transformer
                .transform_with_content_image_placements(
                    &replacement_result.content,
                    book_style::scene_break_ornament(metadata),
                    &manifest,
                ) {
                Ok(manuscript) => manuscript,
                Err(error) => {
                    let mut result =
                        PublicationResult::validation_failure(bytes_read, error.to_string());
                    result.language = Some(language);
                    return Ok(result);
                }
            };
            let has_copyright_page = copyright_page.is_some();
            let formatted_text = [
                copyright_page.as_deref(),
                previous_books_outcome.rendered(),
                pdf_only_copyright_block.as_deref(),
                Some(formatted_manuscript.as_str()),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n\n");

            // Image targets are relative to the book folder, not to the staged fixed.md.
            // Fail before writing or running Pandoc so a missing asset cannot disappear quietly.
            if let Err(error) = self
                .image_reference_validator
                .validate(&formatted_text, &book_folder)
            {
                let mut result =
                    PublicationResult::validation_failure(bytes_read, error.to_string());
                result.language = Some(language);
                return Ok(result);
            }

            // Write the fixed content
            file::write_file(&final_output_path, &formatted_text)?;

            // Write summary (we'll generate it in the Client now, so just mark the path)
            let summary_path = match output_path {
                Some(path) => {
                    let mut path = path.to_path_buf();
                    path.set_extension("summary.txt");
                    path
                }
                None => file::generate_summary_output_path(input_path)?,
            };

            // Track the final artifact path to return (defaults to markdown, updates to epub if generated)
            let mut result_path = final_output_path.clone();

            let mut epub_output_path = None;
            let mut pdf_output_path = None;
            let mut azw3_output_path = None;

            // Generate ebook artifacts if metadata exists
            match (
                publication_options.generates_ebook_files(),
                file::get_output_file_name(input_path),
            ) {
                (false, _) => {}
                (true, Ok(output_epub)) => {
                    let embed_cover = publication_options.embed_cover;
                    // Pandoc honors the `language` metadata key. Give it one resolved value;
                    // never leave a stale metadata language beside an injected tag.
                    let temp_metadata_path = write_temp_metadata(
                        metadata,
                        has_copyright_page,
                        embed_cover,
                        context.publication_language(),
                        &final_output_path,
                        "temp_metadata.yaml",
                    )?;

                    if publication_options.epub {
                        // Use custom metadata if we generated a copyright page (to suppress pandoc's auto copyright page)
                        let pandoc_output = self.pandoc_access.convert_to_epub(
                            input_path,
                            &final_output_path,
                            &output_epub,
                            Some(temp_metadata_path.as_path()),
                            embed_cover,
                        )?;
                        command_outputs.push(format!("pandoc: {}", pandoc_output));
                        record_publication_stamp(
                            &mut command_outputs,
                            publication_inputs.as_ref(),
                            &output_epub,
                        );
                        result_path = output_epub.clone();
                        epub_output_path = Some(output_epub.clone());
                    }

                    if publication_options.pdf && effective_pdf_config.enabled {
                        let output_pdf = profile_pdf_output_path(&output_epub, pdf_profile.id)?;
                        let metadata_for_pdf = temp_metadata_path.clone();

                        let pdf_output = self.pandoc_access.convert_to_pdf(
                            input_path,
                            &final_output_path,
                            &output_pdf,
                            &metadata_for_pdf,
                            &effective_pdf_config,
                            embed_cover,
                        )?;
                        command_outputs.push(format!("pandoc-pdf: {}", pdf_output));
                        record_publication_stamp(
                            &mut command_outputs,
                            publication_inputs.as_ref(),
                            &output_pdf,
                        );
                        if result_path == final_output_path {
                            result_path = output_pdf.clone();
                        }
                        pdf_output_path = Some(output_pdf);
                        limitations.push(PublicationLimitation::PdfLanguageHyphenation);
                    }

                    if publication_options.azw3 {
                        let calibre_output = self
                            .calibre_access
                            .convert_to_kindle(input_path, &output_epub)?;
                        command_outputs.push(format!("calibre: {}", calibre_output));
                        let output_azw3 = output_epub.with_extension("azw3");
                        record_publication_stamp(
                            &mut command_outputs,
                            publication_inputs.as_ref(),
                            &output_azw3,
                        );
                        azw3_output_path = Some(output_azw3);
                    }

                    if publication_options.azw3 {
                        let archive_output = self
                            .archive_access
                            .create_book_archive(&output_epub, pdf_output_path.as_deref())?;
                        command_outputs.push(format!("archive: {}", archive_output));
                    }

                    // Clean up temp metadata file
                    let _ = std::fs::remove_file(temp_metadata_path);
                }
                (true, Err(_)) => {
                    // Metadata file doesn't exist, skip ebook generation
                }
            }

            (
                Some(result_path),
                epub_output_path,
                pdf_output_path,
                azw3_output_path,
                Some(summary_path),
            )
        };

        // Return structured result
        Ok(PublicationResult {
            bytes_read,
            validation_passed,
            validation_error,
            validation_findings: Vec::new(),
            quotes_converted: quote_result.quotes_converted,
            single_quotes_converted: quote_result.single_quotes_converted,
            apostrophes_converted: quote_result.apostrophes_converted,
            spaces_collapsed: trimming_result.spaces_collapsed,
            tabs_converted: trimming_result.tabs_converted,
            blank_lines_removed: trimming_result.blank_lines_removed,
            lines_trimmed: trimming_result.lines_trimmed,
            replacements_made: replacement_result.replacements_made,
            word_analysis,
            output_path: output_path_result,
            epub_output_path: epub_output_path_result,
            pdf_output_path: pdf_output_path_result,
            azw3_output_path: azw3_output_path_result,
            summary_path: summary_path_result,
            command_outputs,
            language: Some(language),
            previous_books: previous_books_outcome,
            series: series_selection,
            limitations,
        })
    }

    fn evaluate_series(&self, context: &PublicationContext) -> SeriesSelection {
        let request = context.series_request();
        match &request {
            SeriesRequest::NotInSeries => SeriesSelection::terminal(SeriesStatus::NotInSeries),
            SeriesRequest::Unregistered { .. } => {
                SeriesSelection::terminal(SeriesStatus::Unregistered)
            }
            SeriesRequest::Registered { .. } => {
                select_series_previous_books(&request, self.series_candidate_provider.candidates())
            }
        }
    }

    fn get_book_revision_info(&self, book_folder: &Path) -> Option<BookRevisionInfo> {
        for repo_candidate in book_folder.ancestors() {
            if !self.git_access.is_repository(repo_candidate) {
                continue;
            }

            let Some(commit) = self
                .git_access
                .get_log(repo_candidate, 1, None)
                .ok()
                .and_then(|mut commits| commits.drain(..).next())
            else {
                continue;
            };

            let short_hash = commit.hash.chars().take(6).collect::<String>();
            if short_hash.is_empty() {
                continue;
            }

            let timestamp = match commit.timestamp.parse::<i64>() {
                Ok(ts) => ts,
                Err(_) => continue,
            };

            let Some(date) = DateTime::<Utc>::from_timestamp(timestamp, 0) else {
                continue;
            };

            return Some(BookRevisionInfo {
                short_hash,
                commit_date: date.date_naive().format("%Y-%m-%d").to_string(),
            });
        }

        None
    }
}

fn series_books(selection: &SeriesSelection) -> Vec<SeriesBook> {
    selection
        .selected
        .iter()
        .map(|candidate| SeriesBook {
            title: candidate.title.clone(),
            author: candidate.author.clone(),
            collection: candidate.collection.clone(),
            position: candidate.position,
            roman_position: roman_numeral(candidate.position),
        })
        .collect()
}

fn record_publication_stamp(
    command_outputs: &mut Vec<String>,
    inputs: Option<&PublicationInputSnapshot>,
    output_path: &Path,
) {
    let Some(inputs) = inputs else {
        return;
    };
    if let Err(error) = write_publication_output_stamp(output_path, inputs) {
        command_outputs.push(format!("provenance: {error:#}"));
    }
}

fn profile_pdf_output_path(output_epub: &Path, profile: PdfPageProfile) -> Result<PathBuf> {
    let output_dir = output_epub.parent().unwrap_or(Path::new("."));
    let profile_dir = output_dir.join(file::pdf_profile_folder_name(profile));
    std::fs::create_dir_all(&profile_dir).with_context(|| {
        format!(
            "Failed to create PDF profile output directory: {}",
            profile_dir.display()
        )
    })?;

    let file_name = output_epub.file_name().ok_or_else(|| {
        anyhow::anyhow!("Missing EPUB output file name: {}", output_epub.display())
    })?;
    Ok(profile_dir.join(file_name).with_extension("pdf"))
}

fn write_temp_metadata(
    metadata: &BookMetadata,
    has_copyright_page: bool,
    embed_cover: bool,
    language: &str,
    output_path: &Path,
    file_name: &str,
) -> Result<PathBuf> {
    let pandoc_metadata =
        prepare_pandoc_metadata(metadata, has_copyright_page, embed_cover, language);
    let temp_path = output_path
        .parent()
        .unwrap_or(Path::new("."))
        .join(file_name);
    std::fs::write(&temp_path, serialize_pandoc_metadata(&pandoc_metadata)?)?;
    Ok(temp_path)
}

fn prepare_pandoc_metadata(
    metadata: &BookMetadata,
    has_copyright_page: bool,
    embed_cover: bool,
    language: &str,
) -> serde_yaml::Value {
    let mut pandoc_metadata = metadata.clone();
    // Pandoc honors `language`, and a stale BookMetadata language would otherwise win
    // over the resolved publication profile. This view is never written back.
    pandoc_metadata.language = Some(language.to_owned());
    if has_copyright_page {
        pandoc_metadata.rights = None;
    }
    if !embed_cover {
        pandoc_metadata.cover_image = None;
    }

    let mut yaml_value =
        serde_yaml::to_value(&pandoc_metadata).expect("BookMetadata serialization is infallible");
    if let Some(mapping) = yaml_value.as_mapping_mut() {
        mapping.retain(|_, value| !value.is_null());
    }
    yaml_value
}

fn serialize_pandoc_metadata(metadata: &serde_yaml::Value) -> Result<String> {
    serde_yaml::to_string(metadata)
        .map_err(|e| anyhow::anyhow!("Failed to serialize metadata: {}", e))
}

#[cfg(test)]
#[path = "ebook_publication_series_tests.rs"]
mod series_tests;

#[cfg(test)]
#[path = "ebook_publication_provenance_tests.rs"]
mod provenance_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::analysis::word_analyzer::WordAnalyzer;
    use crate::engines::text_processing::markdown_transform::MarkdownTransformer;
    use crate::engines::text_processing::quote_fixer::QuoteFixer;
    use crate::engines::text_processing::whitespace_trimmer::WhitespaceTrimmer;
    use crate::engines::text_processing::word_replacement::WordReplacer;
    use crate::engines::validation::validator::Validator;
    use crate::resource_access::archive::ZipArchiver;
    use crate::resource_access::calibre::CalibreConverter;
    use crate::resource_access::git::GitClient;
    use crate::resource_access::pandoc::PandocConverter;
    use crate::resource_access::series_catalog::WorkspaceSeriesCandidateProvider;
    use crate::resource_access::translation_store::TranslationStore;
    use crate::utilities::types::PublicationOptions;
    use std::fs;
    use tempfile::TempDir;

    /// Helper function to create a Manager with default Engine and Resource Access implementations
    fn create_test_manager() -> EbookPublicationManager {
        create_test_manager_for_workspace(PathBuf::from("/tmp"))
    }

    fn create_test_manager_for_workspace(workspace_path: PathBuf) -> EbookPublicationManager {
        EbookPublicationManager::new(
            Arc::new(Validator),
            Arc::new(QuoteFixer),
            Arc::new(WhitespaceTrimmer),
            Arc::new(WordAnalyzer),
            Arc::new(MarkdownTransformer),
            Arc::new(WordReplacer::new()),
            crate::engines::default_image_reference_validator(),
            Arc::new(PandocConverter),
            Arc::new(CalibreConverter),
            Arc::new(ZipArchiver),
            Arc::new(GitClient),
            Arc::new(WorkspaceSeriesCandidateProvider::new(workspace_path)),
        )
    }

    fn register_source(book_path: &Path) {
        TranslationStore::initialize_source(book_path).unwrap();
    }

    fn test_context(input_path: &Path, options: PublicationOptions) -> PublicationContext {
        let mut context =
            crate::resource_access::publication_context::for_book(input_path, options).unwrap();
        // Tests that do not write metadata still exercise the tested English quote path.
        if context.metadata.language.is_none() {
            let selected =
                crate::utilities::publication_language::PublicationLanguageProfile::resolve(
                    None,
                    Some("en"),
                );
            context.language = selected.profile.clone();
            context.language_selection = selected.selection;
            context.selected_language_tag =
                crate::utilities::translation::LanguageTag::parse("en").ok();
        }
        context
    }

    #[test]
    fn existing_local_image_is_accepted_for_publication() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("book.md");
        let output_path = temp_dir.path().join("fixed.md");
        fs::create_dir_all(temp_dir.path().join("images"))?;
        fs::write(temp_dir.path().join("images/map.png"), b"image")?;
        fs::write(&input_path, "# Chapter\n\n![Map](images/map.png)\n")?;
        fs::write(
            temp_dir.path().join("metadata.yaml"),
            "---\ntitle: Test\nauthor: Author\nlanguage: en\n---\n",
        )?;
        register_source(&input_path);

        let manager = create_test_manager();
        let result = manager.publish(PublishArgs {
            context: test_context(
                &input_path,
                PublicationOptions {
                    epub: false,
                    pdf: false,
                    azw3: false,
                    ..PublicationOptions::default()
                },
            ),
            output_path: Some(&output_path),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })?;

        assert!(result.validation_passed, "{:?}", result.validation_error);
        let written = fs::read_to_string(&output_path)?;
        assert!(written.contains("![Map](images/map.png)"), "{written}");
        Ok(())
    }

    #[test]
    fn missing_local_image_blocks_publication_before_writing_the_manuscript() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("book.md");
        let output_path = temp_dir.path().join("fixed.md");
        fs::write(
            &input_path,
            "# Chapter\n\n![Missing map](images/missing.png)\n",
        )?;
        fs::write(
            temp_dir.path().join("metadata.yaml"),
            "---\ntitle: Test\nauthor: Author\nlanguage: en\n---\n",
        )?;
        register_source(&input_path);

        let manager = create_test_manager();
        let result = manager.publish(PublishArgs {
            context: test_context(
                &input_path,
                PublicationOptions {
                    epub: false,
                    pdf: false,
                    azw3: false,
                    ..PublicationOptions::default()
                },
            ),
            output_path: Some(&output_path),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })?;

        assert!(!result.validation_passed);
        let error = result.validation_error.unwrap_or_default();
        assert!(error.contains("Image file not found"), "{error}");
        assert!(error.contains("images/missing.png"), "{error}");
        assert!(
            !output_path.exists(),
            "validation must fail before the fixed manuscript is written"
        );
        Ok(())
    }

    #[test]
    fn test_manager_without_publishing() -> Result<()> {
        // Setup test directory and input file
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("test.md");

        // Write valid input with straight quotes
        fs::write(&input_path, r#"She said "hello" to me."#)?;

        // Create manager with Engine dependencies
        let manager = create_test_manager();

        // Execute without publishing
        let result = manager.publish(PublishArgs {
            context: test_context(&input_path, PublicationOptions::default()),
            output_path: None,
            enable_word_stats: false,
            enable_publishing: false,
            config_root: None,
            replace_pairs: None,
        })?;

        // Verify result
        assert!(result.validation_passed, "Expected validation to pass");
        assert!(
            result.quotes_converted > 0,
            "Expected quotes to be converted"
        );
        assert!(
            result.output_path.is_none(),
            "Expected no output path when publishing disabled"
        );

        Ok(())
    }

    #[test]
    fn test_manager_uses_context_without_reloading_metadata() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("test.md");
        let output_path = temp_dir.path().join("fixed.md");
        fs::write(&input_path, r#"She said "hello"."#)?;
        fs::write(
            temp_dir.path().join("metadata.yaml"),
            "---\ntitle: Test\nauthor: Author\nlanguage: en\n---\n",
        )?;

        let context = test_context(
            &input_path,
            PublicationOptions {
                embed_cover: true,
                epub: false,
                pdf: false,
                azw3: false,
                ..Default::default()
            },
        );
        // Move the on-disk metadata after composition. The manager must use the context.
        fs::write(
            temp_dir.path().join("metadata.yaml"),
            "---\ntitle: Test\nauthor: Author\nlanguage: ro\n---\n",
        )?;

        let manager = create_test_manager();
        let result = manager.publish(PublishArgs {
            context,
            output_path: Some(&output_path),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })?;

        let content = fs::read_to_string(&output_path)?;
        assert!(content.contains('\u{201C}'));
        assert!(!content.contains('\u{201E}'));
        assert_eq!(result.quotes_converted, 2);

        let metadata_after = fs::read_to_string(temp_dir.path().join("metadata.yaml"))?;
        assert!(metadata_after.contains("language: ro"));
        assert!(!metadata_after.contains("lang:"));
        assert_eq!(
            result
                .language
                .as_ref()
                .map(|language| language.language.as_str()),
            Some("en")
        );
        assert_eq!(
            result.language.as_ref().map(|language| language.selection),
            Some(crate::utilities::publication_language::LanguageSelection::Metadata)
        );

        Ok(())
    }

    #[test]
    fn test_pandoc_metadata_removes_cover_image_when_embedding_disabled() {
        let metadata = BookMetadata {
            title: "Book".to_string(),
            author: "Author".to_string(),
            rights: Some("Copyright".to_string()),
            cover_image: Some("cover.jpg".to_string()),
            ..Default::default()
        };

        let pandoc_metadata = prepare_pandoc_metadata(&metadata, false, false, "und");

        let temp_yaml = serialize_pandoc_metadata(&pandoc_metadata).unwrap();
        assert!(temp_yaml.contains("rights: Copyright"));
        assert!(temp_yaml.contains("language: und"));
        assert!(!temp_yaml.contains("cover-image"));
        assert!(!temp_yaml.contains("\nlang:"));
    }

    #[test]
    fn test_pandoc_metadata_always_materializes_resolved_language() {
        let metadata = BookMetadata {
            title: "Book".to_string(),
            author: "Author".to_string(),
            language: Some("ro-RO".to_string()),
            cover_image: Some("cover.jpg".to_string()),
            ..Default::default()
        };

        let pandoc_metadata = prepare_pandoc_metadata(&metadata, false, true, "de-de");
        let temp_yaml = serialize_pandoc_metadata(&pandoc_metadata).unwrap();

        assert!(temp_yaml.contains("language: de-de"));
        assert!(!temp_yaml.contains("language: ro-RO"));
        assert!(!temp_yaml.contains("\nlang:"));
    }

    #[test]
    fn test_manager_real_run_creates_output() -> Result<()> {
        // Setup test directory and files
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("test.md");
        let output_path = temp_dir.path().join("fixed.md");

        // Write valid input with straight quotes
        fs::write(&input_path, r#"She said "hello" to me."#)?;

        // Create manager
        let manager = create_test_manager();

        // Execute with publishing enabled
        let result = manager.publish(PublishArgs {
            context: test_context(&input_path, PublicationOptions::default()),
            output_path: Some(&output_path),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })?;

        // Verify output file was created
        assert!(output_path.exists(), "Expected output file to be created");

        // Verify content has curly quotes
        let content = fs::read_to_string(&output_path)?;
        assert!(
            content.contains('\u{201C}'),
            "Expected left curly quote in output"
        );
        assert!(
            content.contains('\u{201D}'),
            "Expected right curly quote in output"
        );

        // Verify result structure
        assert!(result.validation_passed, "Expected validation to pass");
        assert!(result.quotes_converted > 0, "Expected quotes converted");
        assert!(result.output_path.is_some(), "Expected output path");

        Ok(())
    }

    #[test]
    fn test_manager_strips_leading_google_docs_tab_heading_before_copyright() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("test.md");
        let output_path = temp_dir.path().join("fixed.md");

        fs::write(
            &input_path,
            "# Tab 1\n\n## Capitolul 1\n\nContent from the real first page.",
        )?;
        fs::write(temp_dir.path().join("copyright.txt"), "All Rights Reserved")?;

        let manager = create_test_manager();

        manager.publish(PublishArgs {
            context: test_context(
                &input_path,
                PublicationOptions {
                    epub: false,
                    pdf: false,
                    azw3: false,
                    ..PublicationOptions::default()
                },
            ),
            output_path: Some(&output_path),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })?;

        let content = fs::read_to_string(&output_path)?;
        assert!(content.contains("All Rights Reserved"));
        assert!(!content.contains("# Tab 1"));
        assert!(content.contains("# Capitolul 1"));

        Ok(())
    }

    #[test]
    fn test_manager_inserts_previous_books_after_copyright() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let previous_dir = temp_dir.path().join("previous");
        fs::create_dir_all(&previous_dir)?;
        fs::write(
            previous_dir.join("metadata.yaml"),
            "---\ntitle: Primul volum\nauthor: Jane Doe\nbelongs-to-collection: Saga\ngroup-position: 1\n---\n",
        )?;
        fs::write(previous_dir.join("book.md"), "# Primul volum")?;
        register_source(&previous_dir.join("book.md"));

        let current_dir = temp_dir.path().join("current");
        fs::create_dir_all(&current_dir)?;
        let input_path = current_dir.join("book.md");
        let output_path = current_dir.join("fixed.md");
        fs::write(&input_path, "## Capitolul 1\n\nContent.")?;
        fs::write(current_dir.join("copyright.txt"), "All Rights Reserved")?;
        fs::write(
            current_dir.join("metadata.yaml"),
            "---\ntitle: Al doilea volum\nauthor: Jane Doe\nbelongs-to-collection: Saga\ngroup-position: 2\nlanguage: ro-RO\n---\n",
        )?;
        register_source(&input_path);

        let manager = create_test_manager_for_workspace(temp_dir.path().to_path_buf());
        manager.publish(PublishArgs {
            context: test_context(
                &input_path,
                PublicationOptions {
                    epub: false,
                    pdf: false,
                    azw3: false,
                    ..PublicationOptions::default()
                },
            ),
            output_path: Some(&output_path),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })?;

        let content = fs::read_to_string(&output_path)?;
        let copyright_index = content.find("All Rights Reserved").unwrap();
        let previous_books_index = content.find("Cartea anterioară").unwrap();
        let chapter_index = content.find("# Capitolul 1").unwrap();

        assert!(copyright_index < previous_books_index);
        assert!(previous_books_index < chapter_index);
        assert!(content.contains("<span class=\"previous-book-number\">I.</span>"));
        assert!(
            content.contains("<span class=\"previous-book-title\"><em>Primul volum</em></span>")
        );
        assert!(!content.contains("- I."));

        Ok(())
    }

    #[test]
    fn test_manager_surfaces_generic_previous_books_skip() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let previous_dir = temp_dir.path().join("previous");
        fs::create_dir_all(&previous_dir)?;
        fs::write(
            previous_dir.join("metadata.yaml"),
            "---\ntitle: Primul volum\nauthor: Jane Doe\nbelongs-to-collection: Saga\ngroup-position: 1\nlanguage: ro-RO\n---\n",
        )?;
        fs::write(previous_dir.join("book.md"), "# Primul volum")?;
        register_source(&previous_dir.join("book.md"));

        let current_dir = temp_dir.path().join("current");
        fs::create_dir_all(&current_dir)?;
        let input_path = current_dir.join("book.md");
        let output_path = current_dir.join("fixed.md");
        fs::write(&input_path, "## Capitolul 1\n\nContent.")?;
        fs::write(
            current_dir.join("metadata.yaml"),
            "---\ntitle: Al doilea volum\nauthor: Jane Doe\nbelongs-to-collection: Saga\ngroup-position: 2\nlanguage: fr-FR\n---\n",
        )?;
        register_source(&input_path);

        let manager = create_test_manager_for_workspace(temp_dir.path().to_path_buf());
        let result = manager.publish(PublishArgs {
            context: test_context(
                &input_path,
                PublicationOptions {
                    epub: false,
                    pdf: false,
                    azw3: false,
                    ..PublicationOptions::default()
                },
            ),
            output_path: Some(&output_path),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })?;

        assert_eq!(result.previous_books, PreviousBooksOutcome::SkippedNoLabels);
        let content = fs::read_to_string(&output_path)?;
        assert!(!content.contains("Cartea anterioară"));
        assert!(!content.contains("Previous book"));
        assert!(!current_dir.join("previous-books-template.md").exists());

        Ok(())
    }

    #[test]
    fn test_manager_inserts_bnr_box_after_previous_books() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let previous_dir = temp_dir.path().join("previous");
        fs::create_dir_all(&previous_dir)?;
        fs::write(
            previous_dir.join("metadata.yaml"),
            "---\ntitle: Example Book\nauthor: Jane Doe\nbelongs-to-collection: Example Series\ngroup-position: 1\n---\n",
        )?;
        fs::write(previous_dir.join("book.md"), "# Example Book")?;
        register_source(&previous_dir.join("book.md"));

        let current_dir = temp_dir.path().join("current");
        fs::create_dir_all(&current_dir)?;
        let input_path = current_dir.join("book.md");
        let output_path = current_dir.join("fixed.md");
        fs::write(&input_path, "## Capitolul 1\n\nContent.")?;
        fs::write(current_dir.join("copyright.txt"), "All Rights Reserved")?;
        fs::write(
            current_dir.join("metadata.yaml"),
            "---\ntitle: Example Sequel\nauthor: Jane Doe\nbelongs-to-collection: Example Series\ngroup-position: 2\nlanguage: ro-RO\n---\n",
        )?;
        register_source(&input_path);

        let mut profile_document =
            file::materialize_pdf_profile(&input_path, PdfPageProfile::Bookbite)?;
        profile_document.copyright =
            crate::utilities::types::CopyrightRenderingConfig::BibliotecaNationalaRomaniei {
                author_heading: "Doe, Jane".to_string(),
                title: "Example Sequel".to_string(),
                title_suffix: " / Jane Doe. - Oradea : Celestium, 2026".to_string(),
                isbn: "978-0-00-000000-9".to_string(),
                catalog_number: "821.0".to_string(),
            };
        let profile_path =
            file::get_pdf_profile_file(&input_path, PdfPageProfile::Bookbite, "profile.json")?;
        file::write_file(
            &profile_path,
            &format!("{}\n", serde_json::to_string_pretty(&profile_document)?),
        )?;

        let manager = create_test_manager_for_workspace(temp_dir.path().to_path_buf());
        manager.publish(PublishArgs {
            context: test_context(
                &input_path,
                PublicationOptions {
                    epub: false,
                    pdf: false,
                    azw3: false,
                    pdf_profile: PdfPageProfile::Bookbite,
                    ..PublicationOptions::default()
                },
            ),
            output_path: Some(&output_path),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })?;

        let content = fs::read_to_string(&output_path)?;
        let copyright_index = content.find("All Rights Reserved").unwrap();
        let previous_books_index = content.find("Cartea anterioară").unwrap();
        let bnr_index = content
            .find("Descrierea CIP a Bibliotecii Naționale a României")
            .unwrap();
        let chapter_index = content.find("# Capitolul 1").unwrap();

        assert!(copyright_index < previous_books_index);
        assert!(previous_books_index < bnr_index);
        assert!(bnr_index < chapter_index);

        Ok(())
    }

    #[test]
    fn test_manager_custom_output_path() -> Result<()> {
        // Setup test directory and files
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("input.md");
        let custom_output = temp_dir.path().join("my-custom-output.md");

        // Write valid input
        fs::write(&input_path, r#"Test "quote" text"#)?;

        // Create manager
        let manager = create_test_manager();

        // Execute with custom output path
        let result = manager.publish(PublishArgs {
            context: test_context(&input_path, PublicationOptions::default()),
            output_path: Some(&custom_output),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })?;

        // Verify custom output exists
        assert!(
            custom_output.exists(),
            "Expected custom output path to be used"
        );

        // Verify content
        let content = fs::read_to_string(&custom_output)?;
        assert!(content.contains('\u{201C}'), "Expected curly quotes");

        // Verify result has custom path
        assert_eq!(
            result.output_path.as_ref(),
            Some(&custom_output),
            "Expected custom output path in result"
        );

        Ok(())
    }

    #[test]
    fn test_manager_verbose_mode() -> Result<()> {
        // Setup test directory
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("test.md");

        // Write valid input
        fs::write(&input_path, "hello world")?;

        // Create manager
        let manager = create_test_manager();

        // Execute without publishing (verbose is now handled by Client, not Manager)
        let result = manager.publish(PublishArgs {
            context: test_context(&input_path, PublicationOptions::default()),
            output_path: None,
            enable_word_stats: false,
            enable_publishing: false,
            config_root: None,
            replace_pairs: None,
        })?;

        // Verify result has expected data (verbose display is Client's job now)
        assert!(result.validation_passed, "Expected validation to pass");
        assert!(result.bytes_read > 0, "Expected bytes to be read");

        Ok(())
    }

    #[test]
    fn test_manager_romanian_text() -> Result<()> {
        // Setup test directory
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("romanian.md");
        let output_path = temp_dir.path().join("romanian-output.md");

        // Write Romanian text with quotes
        fs::write(&input_path, "Ea a spus \"bună ziua\" prietenului său.")?;

        // Create manager
        let manager = create_test_manager();

        // Execute processing with explicit output path
        let result = manager.publish(PublishArgs {
            context: test_context(&input_path, PublicationOptions::default()),
            output_path: Some(&output_path),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })?;

        // Verify processing succeeded
        assert!(result.validation_passed, "Expected validation to pass");
        assert!(result.quotes_converted > 0, "Expected quote conversion");

        // Verify output file exists and has curly quotes
        assert!(output_path.exists(), "Expected output file");

        let content = fs::read_to_string(&output_path)?;
        assert!(
            content.contains('\u{201C}'),
            "Expected Romanian text preserved with curly quotes"
        );

        Ok(())
    }

    #[test]
    fn test_manager_no_output_path_auto_generates() -> Result<()> {
        // Setup test directory
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("input.md");

        // Write valid input
        fs::write(&input_path, r#""test""#)?;

        // Create manager
        let manager = create_test_manager();

        // Execute without specifying output path (should auto-generate)
        let result = manager.publish(PublishArgs {
            context: test_context(&input_path, PublicationOptions::default()),
            output_path: None,
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })?;

        // Verify result has auto-generated output path
        assert!(result.validation_passed, "Expected validation to pass");
        assert!(
            result.output_path.is_some(),
            "Expected auto-generated output path"
        );

        // Verify the auto-generated file exists
        if let Some(output_path) = result.output_path {
            assert!(
                output_path.exists(),
                "Expected auto-generated file to exist"
            );
        }

        Ok(())
    }

    #[test]
    fn test_manager_word_stats_disabled_by_default() -> Result<()> {
        // Setup test directory and input file
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("test.md");

        // Write input with some words
        fs::write(&input_path, "The quick brown fox jumps over the lazy dog")?;

        // Create manager
        let manager = create_test_manager();

        // Execute with enable_word_stats=false (default behavior)
        let result = manager.publish(PublishArgs {
            context: test_context(&input_path, PublicationOptions::default()),
            output_path: None,
            enable_word_stats: false,
            enable_publishing: false,
            config_root: None,
            replace_pairs: None,
        })?;

        // Verify word analysis is None when disabled
        assert!(
            result.word_analysis.is_none(),
            "Expected word analysis to be None when disabled"
        );
        assert!(result.validation_passed, "Expected validation to pass");

        Ok(())
    }

    #[test]
    fn test_manager_word_stats_enabled() -> Result<()> {
        // Setup test directory and input file
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("test.md");

        // Write input with some words
        fs::write(&input_path, "The quick brown fox jumps over the lazy dog")?;

        // Create manager
        let manager = create_test_manager();

        // Execute with enable_word_stats=true
        let result = manager.publish(PublishArgs {
            context: test_context(&input_path, PublicationOptions::default()),
            output_path: None,
            enable_word_stats: true,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })?;

        // Verify word analysis is Some when enabled
        assert!(
            result.word_analysis.is_some(),
            "Expected word analysis to be Some when enabled"
        );

        // Verify analysis contains expected data
        let analysis = result.word_analysis.unwrap();
        assert!(analysis.total_words > 0, "Expected total words count");
        assert!(analysis.unique_words > 0, "Expected unique words count");

        Ok(())
    }

    #[test]
    fn test_manager_publishing_disabled() -> Result<()> {
        // Setup test directory and input file
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("test.md");

        // Write valid input with straight quotes
        fs::write(&input_path, r#"She said "hello" to me."#)?;

        // Create manager
        let manager = create_test_manager();

        // Execute with enable_publishing=false
        let result = manager.publish(PublishArgs {
            context: test_context(&input_path, PublicationOptions::default()),
            output_path: None,
            enable_word_stats: false,
            enable_publishing: false,
            config_root: None,
            replace_pairs: None,
        })?;

        // Verify no output files were created
        assert!(
            result.output_path.is_none(),
            "Expected no output path when publishing disabled"
        );
        assert!(
            result.summary_path.is_none(),
            "Expected no summary path when publishing disabled"
        );

        // Verify processing still happened
        assert!(result.validation_passed, "Expected validation to pass");
        assert!(
            result.quotes_converted > 0,
            "Expected quotes to be converted"
        );

        Ok(())
    }

    #[test]
    fn test_manager_publishing_enabled() -> Result<()> {
        // Setup test directory and files
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("test.md");
        let output_path = temp_dir.path().join("fixed.md");

        // Write valid input with straight quotes
        fs::write(&input_path, r#"She said "hello" to me."#)?;

        // Create manager
        let manager = create_test_manager();

        // Execute with enable_publishing=true
        let result = manager.publish(PublishArgs {
            context: test_context(&input_path, PublicationOptions::default()),
            output_path: Some(&output_path),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })?;

        // Verify output file was created
        assert!(output_path.exists(), "Expected output file to be created");
        assert!(
            result.output_path.is_some(),
            "Expected output path when publishing enabled"
        );

        // Verify content has curly quotes
        let content = fs::read_to_string(&output_path)?;
        assert!(
            content.contains('\u{201C}'),
            "Expected left curly quote in output"
        );
        assert!(
            content.contains('\u{201D}'),
            "Expected right curly quote in output"
        );

        Ok(())
    }

    #[test]
    fn test_manager_word_stats_with_no_publishing() -> Result<()> {
        // Setup test directory and input file
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("test.md");

        // Write input with some words
        fs::write(&input_path, "The quick brown fox jumps over the lazy dog")?;

        // Create manager
        let manager = create_test_manager();

        // Execute with enable_word_stats=true, enable_publishing=false
        let result = manager.publish(PublishArgs {
            context: test_context(&input_path, PublicationOptions::default()),
            output_path: None,
            enable_word_stats: true,
            enable_publishing: false,
            config_root: None,
            replace_pairs: None,
        })?;

        // Verify word analysis is Some
        assert!(
            result.word_analysis.is_some(),
            "Expected word analysis when enabled"
        );

        // Verify no files written
        assert!(
            result.output_path.is_none(),
            "Expected no output when publishing disabled"
        );
        assert!(
            result.summary_path.is_none(),
            "Expected no summary when publishing disabled"
        );

        Ok(())
    }

    #[test]
    fn test_replace_pairs_applied_during_processing() -> Result<()> {
        use crate::utilities::types::ReplacePair;

        // Setup test directory and input file
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("test.md");
        let output_path = temp_dir.path().join("fixed.md");

        // Write input with words to replace
        fs::write(&input_path, "Hello Rene world. Rene is here.")?;

        // Create manager
        let manager = create_test_manager();

        // Define replace pairs
        let replace_pairs = vec![ReplacePair {
            source: "Rene".to_string(),
            target: "René".to_string(),
        }];

        // Execute with replace pairs and publishing enabled
        let result = manager.publish(PublishArgs {
            context: test_context(&input_path, PublicationOptions::default()),
            output_path: Some(&output_path),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: Some(&replace_pairs),
        })?;

        // Verify replacements were made
        assert!(result.validation_passed, "Expected validation to pass");
        assert_eq!(result.replacements_made, 2, "Expected 2 replacements");

        // Verify output file has replacements
        let output_content = fs::read_to_string(&output_path)?;
        assert!(output_content.contains("René"), "Expected René in output");
        assert!(
            !output_content.contains("Rene "),
            "Expected no standalone Rene in output"
        );

        Ok(())
    }

    #[test]
    fn test_replace_pairs_case_sensitive() -> Result<()> {
        use crate::utilities::types::ReplacePair;

        // Setup test directory
        let temp_dir = TempDir::new()?;
        let input_path = temp_dir.path().join("test.md");
        let output_path = temp_dir.path().join("fixed.md");

        // Write input with mixed case
        fs::write(&input_path, "rene Rene RENe")?;

        // Create manager
        let manager = create_test_manager();

        // Define replace pair (only matches exact case)
        let replace_pairs = vec![ReplacePair {
            source: "Rene".to_string(),
            target: "René".to_string(),
        }];

        // Execute
        let result = manager.publish(PublishArgs {
            context: test_context(&input_path, PublicationOptions::default()),
            output_path: Some(&output_path),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: Some(&replace_pairs),
        })?;

        // Should only replace exact case matches
        assert_eq!(result.replacements_made, 1, "Expected 1 replacement");

        let output_content = fs::read_to_string(&output_path)?;
        assert!(
            output_content.contains("rene"),
            "Expected lowercase rene to remain"
        );
        assert!(
            output_content.contains("RENe"),
            "Expected uppercase RENe to remain"
        );

        Ok(())
    }
}

#[cfg(test)]
#[path = "ebook_publication_analysis_tests.rs"]
mod analysis_tests;

#[cfg(test)]
#[path = "ebook_publication_quote_tests.rs"]
mod quote_tests;

#[cfg(test)]
#[path = "ebook_publication_style_tests.rs"]
mod style_tests;

#[cfg(test)]
#[path = "ebook_publication_content_image_tests.rs"]
mod content_image_tests;
