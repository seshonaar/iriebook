use crate::engines::analysis::word_analyzer::AnalysisResult;
use crate::engines::text_processing::quote_fixer::ConversionResult;
use crate::engines::text_processing::whitespace_trimmer::TrimmingResult;
use crate::resource_access::config::WordAnalysisConfig;
use crate::utilities::error::IrieBookError;
use crate::utilities::types::{
    BookMetadata, BookRevisionInfo, CopyrightRenderingConfig, DiffResult, ReplacePair, SeriesBook,
};
use crate::utilities::{
    cover_field_config::CoverFieldConfig,
    editorial::{EditorialState, Snapshot, SnapshotContents},
    editorial_drafts::{ChapterEdit, DraftCheckpoint, RefreshReview},
    publication_findings::ValidationFinding,
    publication_language::{PublicationLabels, QuoteConversion, QuoteValidationPolicy},
    source_structure::{
        SourceAdoptionInput, SourceAlignment, SourceCorrespondencePlan, SourceSectionAssignment,
    },
    translation_chapters::{ChapterId, ChapterReconciliation, ChapterRecord, DetectedSection},
};

/// Lossless chapter detection and conservative identity alignment.
pub trait TranslationChapterEngine: Send + Sync {
    fn detect(&self, source: &str) -> anyhow::Result<Vec<DetectedSection>>;
    fn reconcile(
        &self,
        previous: &[ChapterRecord],
        source: &str,
    ) -> anyhow::Result<ChapterReconciliation>;
}

/// Pure editorial plans and policy over captured immutable evidence.
pub trait EditorialTransitionEngine: Send + Sync {
    fn adopt_structure(
        &self,
        input: SourceAdoptionInput<'_>,
        chapters: &dyn TranslationChapterEngine,
    ) -> anyhow::Result<(EditorialState, Vec<Snapshot>)>;
    fn plan_edits(
        &self,
        expected: &EditorialState,
        edits: &[ChapterEdit],
        revision: uuid::Uuid,
    ) -> anyhow::Result<(EditorialState, Vec<Snapshot>)>;
    fn validate_transition(
        &self,
        previous: Option<&EditorialState>,
        next: &EditorialState,
    ) -> anyhow::Result<()>;
    fn validate_state(
        &self,
        state: &EditorialState,
        contents: &SnapshotContents,
        chapters: &dyn TranslationChapterEngine,
        cover_config: &CoverFieldConfig,
    ) -> anyhow::Result<()>;
    fn validate_checkpoint(&self, checkpoint: &DraftCheckpoint) -> anyhow::Result<()>;
    fn validate_successor(
        &self,
        previous: &DraftCheckpoint,
        next: &DraftCheckpoint,
    ) -> anyhow::Result<()>;
    fn validate_resolution(
        &self,
        previous: &DraftCheckpoint,
        review: &RefreshReview,
        next: &DraftCheckpoint,
    ) -> anyhow::Result<()>;
    fn append_acceptance(
        &self,
        state: &mut EditorialState,
        chapter: ChapterId,
        acceptance: uuid::Uuid,
        at: chrono::DateTime<chrono::Utc>,
    ) -> anyhow::Result<()>;

    /// Advance one chapter's covered source to its adopted observation and append the
    /// acceptance that proves it. The manager has already verified that every source change
    /// is resolved and the working text is the one being accepted.
    fn advance_source_coverage(
        &self,
        expected: &EditorialState,
        chapter: ChapterId,
        observed: &crate::utilities::source_structure::ObservedSourceChapter,
        revision: uuid::Uuid,
        acceptance: uuid::Uuid,
        at: chrono::DateTime<chrono::Utc>,
    ) -> anyhow::Result<EditorialState>;
}

/// Deterministic context assembly. Refusal is an explicit outcome: essential material is
/// never truncated to make a plan fit.
pub trait TranslationContextEngine: Send + Sync {
    /// Identity of the segmentation algorithm. Recorded in the plan so a resume can
    /// refuse when a different build would divide the same source differently.
    fn segmenter(&self) -> &'static str;

    /// Identity of the token estimate this engine uses. Selection is measured with it, so it
    /// is part of selection and partition identity; a changed measurement must refuse a resume
    /// rather than silently choose a different block.
    fn estimator(&self) -> &'static str;

    fn segment<'a>(
        &self,
        source: &'a str,
    ) -> Vec<crate::engines::translation::context_budget::Passage<'a>>;

    fn assemble(
        &self,
        request: &crate::engines::translation::context_budget::ContextRequest<'_>,
    ) -> anyhow::Result<crate::engines::translation::context_budget::Assembly>;

    /// Pack generation source under an output-derived cap independent of reference context.
    fn assemble_generation(
        &self,
        request: &crate::engines::translation::context_budget::ContextRequest<'_>,
        effort: crate::utilities::chapter_operations::ReasoningEffort,
    ) -> anyhow::Result<crate::engines::translation::context_budget::Assembly>;

    /// Pack pre-built units. The assessment planner supplies aligned pairs; translation uses
    /// `assemble`. Both share one packing rule.
    fn assemble_units(
        &self,
        request: &crate::engines::translation::context_budget::ContextRequest<'_>,
        units: &[crate::engines::translation::packing::PackUnit<'_>],
    ) -> anyhow::Result<crate::engines::translation::context_budget::Assembly>;
}

/// Prompt policy rendered above the provider boundary: stable editorial policy, not
/// transport. Adapters never see this seam.
pub trait TranslationPromptEngine: Send + Sync {
    fn messages(
        &self,
        prompt: &crate::engines::translation::prompt_assembly::BatchPrompt<'_>,
    ) -> Vec<crate::resource_access::translation_provider::Message>;
}

/// Structural validation of generated text. It returns a verdict value and never claims
/// semantic fidelity; malformed output is rejected, not repaired.
pub trait TranslationValidationEngine: Send + Sync {
    fn validate(
        &self,
        request: &crate::engines::translation::generation_validation::ValidationRequest<'_>,
    ) -> crate::engines::translation::generation_validation::ValidationReport;
}

/// Read-only source correspondence; never implicitly adopts or accepts wording.
pub trait SourceStructureEngine: Send + Sync {
    fn records(
        &self,
        state: &EditorialState,
        contents: &SnapshotContents,
        chapters: &dyn TranslationChapterEngine,
    ) -> anyhow::Result<Vec<ChapterRecord>>;
    fn preview(
        &self,
        previous: &[ChapterRecord],
        source: &str,
        chapters: &dyn TranslationChapterEngine,
    ) -> anyhow::Result<SourceAlignment>;
    fn plan(
        &self,
        previous: &[ChapterId],
        section_count: usize,
        assignments: &[SourceSectionAssignment],
    ) -> anyhow::Result<SourceCorrespondencePlan>;
}

/// Deterministic source evolution between two captured source snapshots. The result is
/// evidence for review; it never adopts a source or advances coverage by itself.
pub trait SourceEvolutionEngine: Send + Sync {
    fn diff(
        &self,
        covered: &str,
        observed: &str,
    ) -> anyhow::Result<crate::utilities::source_evolution::SourceChangeSet>;
}

/// Project chapter source coverage from immutable evidence and the explicit resolution
/// ledger. The projection never advances coverage or mutates editorial state.
///
/// `change_set` is `Some` exactly when an observed source exists. The caller must supply
/// the complete diff of the exact covered/observed snapshots; the engine verifies every
/// span against those snapshots but cannot prove completeness by itself.
pub trait SourceCoverageEngine: Send + Sync {
    fn project_chapter(
        &self,
        chapter: &crate::utilities::editorial::EditorialChapter,
        observed: Option<&crate::utilities::source_structure::ObservedSourceChapter>,
        retained: bool,
        change_set: Option<&crate::utilities::source_evolution::SourceChangeSet>,
        contents: &crate::utilities::editorial::SnapshotContents,
    ) -> anyhow::Result<crate::utilities::source_coverage::ChapterSourceCoverage>;
}

/// Bounded planning for narrow source updates. The planner never splits a source change,
/// drops one, or truncates essential context; refusal is a first-class outcome.
pub trait SourceUpdateApplicationEngine: Send + Sync {
    fn apply(
        &self,
        edit: &crate::utilities::source_update_proposal::SourceUpdateEdit,
        working: &str,
    ) -> crate::utilities::source_update_application::ApplicationOutcome;

    fn locate(
        &self,
        edit: &crate::utilities::source_update_proposal::SourceUpdateEdit,
        working: &str,
    ) -> crate::utilities::source_update_application::TargetLocation;
}

pub trait SourceUpdatePromptEngine: Send + Sync {
    fn messages(
        &self,
        prompt: &crate::engines::translation::source_update_prompt::SourceUpdatePrompt<'_>,
    ) -> Vec<crate::resource_access::translation_provider::Message>;
}

pub trait SourceUpdatePlanningEngine: Send + Sync {
    fn plan(
        &self,
        request: &crate::engines::translation::source_update_planning::SourceUpdatePlanningRequest<
            '_,
        >,
    ) -> anyhow::Result<crate::engines::translation::source_update_planning::SourceUpdatePlanOutcome>;
}
/// Trait for quote validation engines
///
/// Implementations validate straight source content using a narrow policy: paired single
/// dialogue may be accepted, while double-quote balance remains enforced. The policy never
/// carries output glyphs.
pub trait ValidatorEngine: Send + Sync {
    /// Validate straight quote structure before conversion.
    ///
    /// `Preserve` leaves single quotes untouched and therefore does not require them to be
    /// paired. `BalanceSingleDialogue` accepts apostrophes and paired single-quoted
    /// dialogue and rejects unmatched single dialogue.
    fn validate(&self, content: &str, policy: QuoteValidationPolicy) -> Result<(), IrieBookError>;

    /// Every issue the same policy refuses, in text order.
    ///
    /// Publication reports use this list; it must describe exactly what `validate` refuses.
    fn findings(&self, content: &str, policy: QuoteValidationPolicy) -> Vec<ValidationFinding>;
}

/// Trait for quote conversion engines
///
/// Implementations of this trait convert straight quotes to curly quotes
/// and straight apostrophes to curly apostrophes.
pub trait QuoteFixerEngine: Send + Sync {
    /// Converts straight quotes to curly quotes and apostrophes to curly apostrophes
    ///
    /// # Arguments
    /// * `content` - The text content to process
    /// * `conversion` - The resolved language-specific quote policy or explicit preserve
    ///
    /// # Returns
    /// * `Ok(ConversionResult)` containing the converted content and conversion statistics
    /// * `Err(IrieBookError)` if conversion fails
    fn convert(
        &self,
        content: &str,
        conversion: QuoteConversion,
    ) -> Result<ConversionResult, IrieBookError>;
}

/// Trait for whitespace cleaning engines
///
/// Implementations of this trait clean up excessive whitespace in text content,
/// including collapsing multiple spaces, converting tabs, and limiting blank lines.
pub trait WhitespaceTrimmerEngine: Send + Sync {
    /// Trims and normalizes whitespace in the content
    ///
    /// # Arguments
    /// * `content` - The text content to process
    ///
    /// # Returns
    /// * `Ok(TrimmingResult)` containing the cleaned content and trimming statistics
    /// * `Err(IrieBookError)` if trimming fails
    fn trim(&self, content: &str) -> Result<TrimmingResult, IrieBookError>;
}

/// Trait for word frequency analysis engines
///
/// Implementations of this trait analyze text content to extract word frequencies,
/// with support for stopword exclusion and language-specific processing.
pub trait WordAnalyzerEngine: Send + Sync {
    /// Analyzes word frequency in the content
    ///
    /// # Arguments
    /// * `content` - The text content to analyze
    /// * `config` - Configuration for analysis (stopwords, etc.)
    ///
    /// # Returns
    /// * `Ok(AnalysisResult)` containing word counts and statistics
    /// * `Err(IrieBookError)` if analysis fails
    fn analyze(
        &self,
        content: &str,
        config: &WordAnalysisConfig,
    ) -> Result<AnalysisResult, IrieBookError>;
}

/// Typed outcome for the generated previous-books page.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PreviousBooksOutcome {
    /// No previous books, so no page is needed.
    #[default]
    NotNeeded,
    /// Previous books exist, but the profile has no labels and no custom template.
    SkippedNoLabels,
    /// A page was rendered.
    Rendered(String),
}

impl PreviousBooksOutcome {
    pub fn rendered(&self) -> Option<&str> {
        match self {
            Self::Rendered(page) => Some(page),
            Self::NotNeeded | Self::SkippedNoLabels => None,
        }
    }
}

/// Shared preflight for canonical Markdown image targets.
///
/// Implementations validate Markdown image targets before publication writes or renders a
/// manuscript, and before Google Docs sync replaces a local manuscript. The contract is
/// deliberately separate from quote validation and Markdown formatting because image asset
/// policy changes for different reasons.
pub trait ImageReferenceValidationEngine: Send + Sync {
    fn validate(&self, content: &str, book_folder: &std::path::Path) -> Result<(), IrieBookError>;
}

/// Trait for expanding the Google Docs text-only image convention into Markdown.
///
/// This is deliberately a source-ingestion transformation, not a publication policy.
/// The resulting Markdown is validated by `ImageReferenceValidationEngine` before a sync
/// is allowed to replace the local manuscript.
pub trait GoogleDocsImageDirectiveEngine: Send + Sync {
    fn expand(&self, markdown: &str) -> Result<String, IrieBookError>;
}

/// Collects the local image targets referenced by authored text.
///
/// Implementations recognize canonical Markdown image references and the Google Docs
/// text directive convention, returning normalized book-relative targets. The index is
/// pure: it neither checks existence nor validates publication. Publication and sync
/// validation remain with `ImageReferenceValidationEngine`.
pub trait ContentImageReferenceEngine: Send + Sync {
    fn referenced_targets(&self, content: &str) -> Result<Vec<String>, IrieBookError>;
}

/// Trait for markdown transformation engines
///
/// Implementations of this trait transform markdown structure for ebook formatting,
/// including chapter headings, scene breaks, and paragraph spacing.
pub trait MarkdownTransformEngine: Send + Sync {
    /// Transforms markdown structure for ebook formatting
    ///
    /// # Arguments
    /// * `content` - The markdown content to transform
    ///
    /// # Returns
    /// * `Ok(String)` containing the transformed markdown
    /// * `Err(IrieBookError)` if transformation fails
    fn transform(&self, content: &str) -> Result<String, IrieBookError> {
        self.transform_with_default_scene_break(content, None)
    }

    /// Transforms markdown using the book's explicit default scene-break ornament.
    fn transform_with_default_scene_break(
        &self,
        content: &str,
        default_scene_break: Option<&str>,
    ) -> Result<String, IrieBookError>;

    /// Transforms markdown and injects manifest-placed content image pages.
    fn transform_with_content_image_placements(
        &self,
        content: &str,
        default_scene_break: Option<&str>,
        entries: &std::collections::BTreeMap<
            String,
            crate::utilities::content_image_layout::ContentImageLayoutSettings,
        >,
    ) -> Result<String, IrieBookError> {
        if entries
            .values()
            .any(|settings| settings.placement.is_some())
        {
            return Err(IrieBookError::ContentImage(
                "This markdown transformer does not support content image page placements"
                    .to_string(),
            ));
        }
        self.transform_with_default_scene_break(content, default_scene_break)
    }

    /// Generates a copyright page from metadata and optional copyright.txt file
    ///
    /// # Arguments
    /// * `book_folder` - Path to the book's root folder (where copyright.txt would be)
    /// * `metadata` - Book metadata containing author, rights, etc.
    ///
    /// # Returns
    /// * `Ok(Some(String))` with the generated copyright page markdown if copyright.txt exists
    /// * `Ok(None)` if copyright.txt doesn't exist (no custom copyright page needed)
    /// * `Err(IrieBookError)` if file reading fails
    fn generate_copyright_page(
        &self,
        book_folder: &std::path::Path,
        metadata: &BookMetadata,
        revision_info: Option<&BookRevisionInfo>,
    ) -> Result<Option<String>, IrieBookError>;

    /// Generates PDF-only copyright/profile blocks that must render after other copyright
    /// front matter, such as the Biblioteca Nationala a Romaniei CIP box.
    fn generate_pdf_only_copyright_block(
        &self,
        copyright_config: &CopyrightRenderingConfig,
    ) -> Option<String>;

    /// Generates the editable previous-books front matter page for series books.
    fn generate_previous_books_page(
        &self,
        book_folder: &std::path::Path,
        labels: PublicationLabels,
        previous_books: &[SeriesBook],
    ) -> Result<PreviousBooksOutcome, IrieBookError> {
        self.generate_previous_books_page_with_heading(book_folder, labels, None, previous_books)
    }

    /// Generates the previous-books page with an optional book-specific heading.
    fn generate_previous_books_page_with_heading(
        &self,
        book_folder: &std::path::Path,
        labels: PublicationLabels,
        heading_override: Option<&str>,
        previous_books: &[SeriesBook],
    ) -> Result<PreviousBooksOutcome, IrieBookError>;
}

/// Result of word replacement
#[derive(Debug, Clone, PartialEq)]
pub struct ReplacementResult {
    pub content: String,
    pub replacements_made: usize,
}

/// Trait for diff computation engines
///
/// Implementations of this trait compute word-level diffs between two text sources.
/// Whitespace is included by default as it's important for manuscript editing.
pub trait DifferEngine: Send + Sync {
    /// Computes word-level diff between two text sources
    ///
    /// # Arguments
    /// * `left_content` - Left side content
    /// * `right_content` - Right side content
    ///
    /// # Returns
    /// * `Ok(DiffResult)` containing segments and statistics
    /// * `Err(IrieBookError)` if diff computation fails
    fn diff(&self, left_content: &str, right_content: &str) -> Result<DiffResult, IrieBookError>;
}

/// Trait for word replacement engines
///
/// Implementations of this trait perform case-sensitive whole-word replacements
/// using replace pairs defined in book metadata.
pub trait WordReplacementEngine: Send + Sync {
    /// Replaces words in content according to the provided replace pairs
    ///
    /// # Arguments
    /// * `content` - The text content to process
    /// * `replace_pairs` - List of source->target word pairs
    ///
    /// # Returns
    /// * `Ok(ReplacementResult)` containing the modified content and count of replacements
    /// * `Err(IrieBookError)` if replacement fails
    fn replace(
        &self,
        content: &str,
        replace_pairs: &[ReplacePair],
    ) -> Result<ReplacementResult, IrieBookError>;
}
