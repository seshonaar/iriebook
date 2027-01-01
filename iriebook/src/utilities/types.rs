//! Type-safe wrappers using the NewType pattern
//!
//! These types prevent mixing up line numbers with columns, counts, etc.

use chrono::Datelike;
use specta::Type;
use std::fmt;

/// Line number in a file (1-indexed, human-friendly)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LineNumber(pub usize);

impl fmt::Display for LineNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Column number in a line (1-indexed, human-friendly)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Column(pub usize);

impl fmt::Display for Column {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Count of quotes
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuoteCount(pub usize);

impl fmt::Display for QuoteCount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Character index in a string (0-indexed, computer-friendly)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CharIndex(pub usize);

impl fmt::Display for CharIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Number of times a word appears
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WordCount(pub usize);

impl fmt::Display for WordCount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Book identifier (e.g., ISBN)
#[derive(Debug, Clone, PartialEq, Default, serde::Deserialize, serde::Serialize, Type)]
pub struct Identifier {
    #[serde(default)]
    pub scheme: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
}

impl Identifier {
    /// Returns the display text if available
    pub fn display_text(&self) -> Option<String> {
        match (&self.scheme, &self.text) {
            (Some(scheme), Some(text)) => Some(format!("{}: {}", scheme, text)),
            (Some(scheme), None) => Some(scheme.clone()),
            (None, Some(text)) => Some(text.clone()),
            (None, None) => None,
        }
    }
}

impl BookMetadata {
    /// Returns the first identifier's display text if available
    pub fn identifier_display_text(&self) -> Option<String> {
        self.identifier
            .as_ref()
            .and_then(|ids| ids.first())
            .and_then(|id| id.display_text())
    }
}

/// Book metadata from YAML frontmatter
#[derive(Debug, Clone, PartialEq, Default, serde::Deserialize, serde::Serialize, Type)]
pub struct BookMetadata {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(rename = "belongs-to-collection", default)]
    pub belongs_to_collection: Option<String>,
    #[serde(rename = "group-position", default)]
    pub group_position: Option<u32>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub rights: Option<String>,
    #[serde(rename = "cover-image", default)]
    pub cover_image: Option<String>,
    #[serde(default)]
    pub identifier: Option<Vec<Identifier>>,
    #[serde(
        rename = "title-page-style",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub title_page_style: Option<String>,
    #[serde(
        rename = "title-page-series-star",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub title_page_series_star: Option<String>,
    #[serde(
        rename = "scene-break",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub scene_break: Option<String>,
    #[serde(
        rename = "previous-books-enabled",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_books_enabled: Option<bool>,
    #[serde(
        rename = "previous-books-heading",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_books_heading: Option<String>,
}

/// Book-local operational settings stored in config.json.
#[derive(Debug, Clone, PartialEq, Default, serde::Deserialize, serde::Serialize, Type)]
pub struct BookConfig {
    #[serde(rename = "replace-pairs", default)]
    pub replace_pairs: Option<Vec<ReplacePair>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Deserialize, serde::Serialize, Type)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CopyrightRenderingConfig {
    #[default]
    Standard,
    BibliotecaNationalaRomaniei {
        author_heading: String,
        title: String,
        title_suffix: String,
        isbn: String,
        catalog_number: String,
    },
}

/// Source control revision information for publication artifacts
#[derive(Debug, Clone, PartialEq, Default, serde::Deserialize, serde::Serialize, Type)]
pub struct BookRevisionInfo {
    pub short_hash: String,
    pub commit_date: String, // YYYY-MM-DD
}

/// Metadata for one book in a series, as used by generated front matter.
#[derive(Debug, Clone, PartialEq, Default, serde::Deserialize, serde::Serialize, Type)]
pub struct SeriesBook {
    pub title: String,
    pub author: String,
    pub collection: String,
    pub position: u32,
    pub roman_position: String,
}

pub fn roman_numeral(mut value: u32) -> String {
    if value == 0 {
        return String::new();
    }

    let numerals = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];

    let mut result = String::new();
    for (arabic, roman) in numerals {
        while value >= arabic {
            result.push_str(roman);
            value -= arabic;
        }
    }

    result
}

/// Publication output options shared across UI and core processing flows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize, Type)]
pub struct PublicationOptions {
    pub embed_cover: bool,
    pub epub: bool,
    pub pdf: bool,
    pub azw3: bool,
    /// The one PDF page profile used for every book. This is a global publication
    /// preference, not a per-book setting.
    #[serde(default)]
    pub pdf_profile: PdfPageProfile,
}

/// Read-only PDF output profiles exposed in the UI.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Deserialize,
    serde::Serialize,
    Type,
)]
#[serde(rename_all = "snake_case")]
pub enum PdfPageProfile {
    /// Draft2Digital-compatible 5.5in x 8.5in output.
    #[serde(rename = "draft_2_digital")]
    #[default]
    Draft2Digital,
    /// Bookbite-compatible A5 output for Romanian print workflows.
    Bookbite,
}

impl PdfPageProfile {
    pub const ALL: [Self; 2] = [Self::Draft2Digital, Self::Bookbite];

    pub fn path_key(self) -> &'static str {
        match self {
            Self::Draft2Digital => "draft_2_digital",
            Self::Bookbite => "bookbite",
        }
    }

    pub fn trim_mm(self) -> crate::utilities::print_cover::PaperTrim {
        let page = self.output_profile().page;
        crate::utilities::print_cover::PaperTrim {
            width_mm: page.width.millimetres(),
            height_mm: page.height.millimetres(),
        }
    }

    /// Starting bleed for the profile's own print standard.
    ///
    /// Draft2Digital's template uses 0.125 in; Bookbite follows the common
    /// European 3 mm. This is a profile fact, not an operator preference: the
    /// print setup starts from it and stays editable.
    pub fn default_bleed_mm(self) -> f64 {
        match self {
            Self::Draft2Digital => 3.175,
            Self::Bookbite => 3.0,
        }
    }

    pub fn output_profile(self) -> PdfOutputProfile {
        match self {
            Self::Draft2Digital => PdfOutputProfile {
                id: self,
                label: "Draft2Digital",
                page: PdfPageSettings {
                    width: PdfPageLength::InchTenths(55),
                    height: PdfPageLength::InchTenths(85),
                },
                identifier_display: IdentifierDisplayMode::Simple,
            },
            Self::Bookbite => PdfOutputProfile {
                id: self,
                label: "Bookbite",
                page: PdfPageSettings {
                    width: PdfPageLength::Millimetres(148),
                    height: PdfPageLength::Millimetres(210),
                },
                identifier_display: IdentifierDisplayMode::BibliotecaNationalaRomaniei,
            },
        }
    }

    pub fn dimensions(self) -> (String, String) {
        let page = self.output_profile().page;
        (page.width.to_string(), page.height.to_string())
    }

    pub fn label(self) -> &'static str {
        self.output_profile().label
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PdfOutputProfile {
    pub id: PdfPageProfile,
    pub label: &'static str,
    pub page: PdfPageSettings,
    pub identifier_display: IdentifierDisplayMode,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize, serde::Serialize, Type)]
pub struct PdfProfileDocument {
    pub id: PdfPageProfile,
    pub label: String,
    pub page: PdfProfilePageDocument,
    #[serde(default)]
    pub title_page: PdfProfileTitlePageDocument,
    #[serde(default)]
    pub render: PdfProfileRenderDocument,
    #[serde(default)]
    pub copyright: CopyrightRenderingConfig,
    pub identifier_display: IdentifierDisplayMode,
    pub readonly: bool,
}

impl PdfProfileDocument {
    /// The ISBN this print profile prints on its own copyright page, when the
    /// profile uses a bibliographic record that carries one. A blank field is
    /// treated as absent so the cover falls back to edition metadata.
    pub fn print_isbn(&self) -> Option<&str> {
        match &self.copyright {
            CopyrightRenderingConfig::BibliotecaNationalaRomaniei { isbn, .. } => {
                let isbn = isbn.trim();
                (!isbn.is_empty()).then_some(isbn)
            }
            CopyrightRenderingConfig::Standard => None,
        }
    }
}

impl From<PdfOutputProfile> for PdfProfileDocument {
    fn from(profile: PdfOutputProfile) -> Self {
        Self {
            id: profile.id,
            label: profile.label.to_string(),
            page: PdfProfilePageDocument {
                width: profile.page.width.to_string(),
                height: profile.page.height.to_string(),
            },
            title_page: default_pdf_profile_title_page(profile.id),
            render: PdfProfileRenderDocument::default(),
            copyright: CopyrightRenderingConfig::default(),
            identifier_display: profile.identifier_display,
            readonly: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize, Type)]
pub struct PdfProfilePageDocument {
    pub width: String,
    pub height: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize, Type)]
pub struct PdfProfileTitlePageDocument {
    #[serde(default)]
    pub bottom_lines: Vec<PdfProfileTitlePageLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize, Type)]
pub struct PdfProfileTitlePageLine {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
}

pub fn default_pdf_profile_title_page(profile: PdfPageProfile) -> PdfProfileTitlePageDocument {
    match profile {
        PdfPageProfile::Bookbite => PdfProfileTitlePageDocument {
            bottom_lines: vec![
                PdfProfileTitlePageLine {
                    text: "Editura Celestium".to_string(),
                    style: None,
                },
                PdfProfileTitlePageLine {
                    text: format!("Oradea | {}", chrono::Local::now().year()),
                    style: None,
                },
            ],
        },
        PdfPageProfile::Draft2Digital => PdfProfileTitlePageDocument::default(),
    }
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize, serde::Serialize, Type)]
pub struct PdfProfileRenderDocument {
    #[serde(default = "default_pdf_profile_enabled")]
    pub enabled: bool,
    #[serde(default = "default_pdf_profile_font_family")]
    pub font_family: String,
    #[serde(default = "default_pdf_profile_font_size")]
    pub font_size: String,
    #[serde(default = "default_pdf_profile_line_spacing")]
    pub line_spacing: f64,
    #[serde(default = "default_pdf_profile_inner_margin")]
    pub inner_margin: String,
    #[serde(default = "default_pdf_profile_outer_margin")]
    pub outer_margin: String,
    #[serde(default = "default_pdf_profile_top_margin")]
    pub top_margin: String,
    #[serde(default = "default_pdf_profile_bottom_margin")]
    pub bottom_margin: String,
    #[serde(default = "default_pdf_profile_justified")]
    pub justified: bool,
    #[serde(default = "default_pdf_profile_engine")]
    pub pdf_engine: String,
}

impl Default for PdfProfileRenderDocument {
    fn default() -> Self {
        Self {
            enabled: default_pdf_profile_enabled(),
            font_family: default_pdf_profile_font_family(),
            font_size: default_pdf_profile_font_size(),
            line_spacing: default_pdf_profile_line_spacing(),
            inner_margin: default_pdf_profile_inner_margin(),
            outer_margin: default_pdf_profile_outer_margin(),
            top_margin: default_pdf_profile_top_margin(),
            bottom_margin: default_pdf_profile_bottom_margin(),
            justified: default_pdf_profile_justified(),
            pdf_engine: default_pdf_profile_engine(),
        }
    }
}

fn default_pdf_profile_enabled() -> bool {
    true
}

fn default_pdf_profile_font_family() -> String {
    "Liberation Serif".to_string()
}

fn default_pdf_profile_font_size() -> String {
    "11pt".to_string()
}

fn default_pdf_profile_line_spacing() -> f64 {
    1.2
}

fn default_pdf_profile_inner_margin() -> String {
    "2.2cm".to_string()
}

fn default_pdf_profile_outer_margin() -> String {
    "1.8cm".to_string()
}

fn default_pdf_profile_top_margin() -> String {
    "1.8cm".to_string()
}

fn default_pdf_profile_bottom_margin() -> String {
    "1.8cm".to_string()
}

fn default_pdf_profile_justified() -> bool {
    true
}

fn default_pdf_profile_engine() -> String {
    "xelatex".to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PdfPageSettings {
    pub width: PdfPageLength,
    pub height: PdfPageLength,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfPageLength {
    InchTenths(u16),
    Millimetres(u16),
}

impl PdfPageLength {
    fn millimetres(self) -> f64 {
        match self {
            Self::InchTenths(value) => f64::from(value) * 254.0 / 100.0,
            Self::Millimetres(value) => f64::from(value),
        }
    }
}

impl std::fmt::Display for PdfPageLength {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InchTenths(value) => write!(formatter, "{}in", f64::from(*value) / 10.0),
            Self::Millimetres(value) => write!(formatter, "{value}mm"),
        }
    }
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize, Type,
)]
#[serde(rename_all = "snake_case")]
pub enum IdentifierDisplayMode {
    #[default]
    Simple,
    BibliotecaNationalaRomaniei,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize, Type)]
pub struct PdfPageProfileInfo {
    pub profile: PdfPageProfile,
    pub label: String,
    pub width: String,
    pub height: String,
    pub identifier_display: IdentifierDisplayMode,
}

pub fn available_pdf_page_profiles() -> Vec<PdfPageProfileInfo> {
    PdfPageProfile::ALL
        .into_iter()
        .map(|profile| {
            let output_profile = profile.output_profile();
            let (width, height) = profile.dimensions();
            PdfPageProfileInfo {
                profile,
                label: output_profile.label.to_string(),
                width,
                height,
                identifier_display: output_profile.identifier_display,
            }
        })
        .collect()
}

impl Default for PublicationOptions {
    fn default() -> Self {
        Self {
            embed_cover: true,
            epub: true,
            pdf: true,
            azw3: true,
            pdf_profile: PdfPageProfile::default(),
        }
    }
}

impl PublicationOptions {
    pub fn normalized(self) -> Self {
        Self {
            epub: self.epub || self.azw3,
            ..self
        }
    }

    pub fn generates_ebook_files(self) -> bool {
        let normalized = self.normalized();
        normalized.epub || normalized.pdf || normalized.azw3
    }
}

/// A single word replacement pair (case-sensitive, whole-word)
#[derive(Debug, Clone, PartialEq, Default, serde::Deserialize, serde::Serialize, Type)]
pub struct ReplacePair {
    pub source: String,
    pub target: String,
}

impl BookMetadata {
    /// Create metadata with defaults from book path
    pub fn with_defaults(book_path: &std::path::Path) -> Self {
        let inferred_title = book_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled Book")
            .to_string();

        let current_year = chrono::Utc::now().year();

        Self {
            title: inferred_title,
            author: String::new(),
            belongs_to_collection: None,
            group_position: None,
            language: None,
            rights: Some(format!("© {} All Rights Reserved", current_year)),
            cover_image: Some("cover.jpg".to_string()),
            identifier: None,
            title_page_style: None,
            title_page_series_star: None,
            scene_break: None,
            previous_books_enabled: None,
            previous_books_heading: None,
        }
    }

    /// Validate required fields
    pub fn validate(&self) -> Result<(), String> {
        match self.title.trim().is_empty() {
            true => Err("Title is required".to_string()),
            false => match self.author.trim().is_empty() {
                true => Err("Author is required".to_string()),
                false => Ok(()),
            },
        }
    }

    /// Ensure non-language predefined defaults are set. Language is selected by the
    /// publication context, never by the save path.
    pub fn with_predefined_defaults(mut self) -> Self {
        if self.rights.is_none() {
            let current_year = chrono::Utc::now().year();
            self.rights = Some(format!("© {} All Rights Reserved", current_year));
        }

        if self.cover_image.is_none() {
            self.cover_image = Some("cover.jpg".to_string());
        }

        self
    }
}

/// Git commit information
#[derive(Debug, Clone, PartialEq, serde::Deserialize, serde::Serialize, Type)]
pub struct GitCommit {
    pub hash: String,
    pub message: String,
    pub author: String,
    pub timestamp: String, // Unix timestamp
}

/// Git repository status
#[derive(Debug, Clone, PartialEq)]
pub struct GitStatus {
    pub ahead_by: usize,
    pub behind_by: usize,
    pub has_uncommitted: bool,
}

/// Recovery information for an automatic rebase that was stopped and canceled.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize, Type)]
pub struct GitRebaseConflict {
    pub repository_path: String,
    pub branch: String,
    pub remote_ref: String,
    pub files: Vec<String>,
    pub instructions: String,
}

/// Google Docs sync information (stored in google-docs-sync.yaml)
#[derive(Debug, Clone, PartialEq, serde::Deserialize, serde::Serialize, Type)]
pub struct GoogleDocsSyncInfo {
    #[serde(rename = "google-doc-id")]
    pub google_doc_id: String,
    #[serde(rename = "sync-status")]
    pub sync_status: String,
}

impl GoogleDocsSyncInfo {
    /// Create new sync info for a Google Doc
    pub fn new(google_doc_id: String) -> Self {
        Self {
            google_doc_id,
            sync_status: "never_synced".to_string(),
        }
    }

    /// Mark as successfully synced
    pub fn mark_synced(&mut self) {
        self.sync_status = "synced".to_string();
    }

    /// Mark as failed with error message
    pub fn mark_failed(&mut self) {
        self.sync_status = "sync_failed".to_string();
    }
}

// --- Diff View Types ---

/// Source identifier for diff operations (file path or git revision)
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Type)]
pub struct DiffSourceId(pub String);

impl fmt::Display for DiffSourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Display name for UI presentation (user-friendly label)
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Type)]
pub struct DisplayName(pub String);

impl fmt::Display for DisplayName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Type of diff segment for UI rendering
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum SegmentType {
    /// Text was added (green in UI)
    Added,
    /// Text was removed (red in UI)
    Removed,
    /// Text is unchanged (no highlighting)
    Unchanged,
}

/// Single segment in a word-level diff
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, Type)]
pub struct DiffSegment {
    /// Type of change (added/removed/unchanged)
    pub segment_type: SegmentType,
    /// The text content of this segment
    pub text: String,
    /// Context header (nearest preceding header) for this segment
    pub context_header: Option<String>,
}

/// Word-level change statistics
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, Type)]
pub struct WordChangeStats {
    /// Number of words added
    pub added: u32,
    /// Number of words removed
    pub removed: u32,
    /// Number of words unchanged
    pub unchanged: u32,
}

/// Core diff result from engine (segments + statistics)
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, Type)]
pub struct DiffResult {
    /// List of diff segments with change types
    pub segments: Vec<DiffSegment>,
    /// Summary statistics of changes
    pub stats: WordChangeStats,
}

/// Diff request from UI (input to manager)
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Type)]
pub struct DiffRequest {
    /// Left source identifier (file path or git revision)
    pub left_source: DiffSourceId,
    /// Display name for left side (e.g., "Working Copy", "Previous Commit")
    pub left_display_name: DisplayName,
    /// Right source identifier
    pub right_source: DiffSourceId,
    /// Display name for right side
    pub right_display_name: DisplayName,
    /// Relative path to file within source (used by git sources)
    pub relative_path: String,
}

/// Complete diff comparison result (manager output to UI)
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, Type)]
pub struct DiffComparison {
    /// Left display name for UI header
    pub left_display_name: DisplayName,
    /// Right display name for UI header
    pub right_display_name: DisplayName,
    /// Diff result with segments and statistics
    pub diff: DiffResult,
}

/// Single file or virtual-book diff result from a git revision
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, Type)]
pub struct RevisionDiff {
    /// Relative file path in the repository
    pub file_path: String,
    /// Optional presentation label (an edition name for a virtual book)
    pub display_name: Option<String>,
    /// Complete diff comparison for this file or virtual book
    pub comparison: DiffComparison,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_number_displays_correctly() {
        let line = LineNumber(42);
        assert_eq!(format!("{}", line), "42");
    }

    #[test]
    fn column_displays_correctly() {
        let col = Column(15);
        assert_eq!(format!("{}", col), "15");
    }

    #[test]
    fn quote_count_displays_correctly() {
        let count = QuoteCount(10);
        assert_eq!(format!("{}", count), "10");
    }

    #[test]
    fn char_index_displays_correctly() {
        let idx = CharIndex(5);
        assert_eq!(format!("{}", idx), "5");
    }

    #[test]
    fn line_numbers_are_comparable() {
        let line1 = LineNumber(10);
        let line2 = LineNumber(20);
        assert!(line1 < line2);
        assert_eq!(line1, LineNumber(10));
    }

    #[test]
    fn types_prevent_mixing() {
        // This test just demonstrates type safety at compile time
        let line = LineNumber(10);
        let col = Column(10);

        // These would be compile errors:
        // let _ = line == col;  // Can't compare LineNumber with Column
        // let _ = line + col;   // Can't add different types

        // But these work:
        assert_eq!(line, LineNumber(10));
        assert_eq!(col, Column(10));
    }

    #[test]
    fn word_count_displays_correctly() {
        let count = WordCount(42);
        assert_eq!(format!("{}", count), "42");
    }

    #[test]
    fn word_counts_are_comparable() {
        let count1 = WordCount(10);
        let count2 = WordCount(20);
        assert!(count1 < count2);
        assert_eq!(count1, WordCount(10));
    }

    // BookMetadata tests
    #[test]
    fn metadata_with_defaults_infers_title_from_path() {
        use std::path::Path;
        let path = Path::new("/books/my-story.md");
        let metadata = BookMetadata::with_defaults(path);
        assert_eq!(metadata.title, "my-story");
        assert_eq!(metadata.author, "");
        assert_eq!(metadata.belongs_to_collection, None);
        assert_eq!(metadata.group_position, None);
    }

    #[test]
    fn metadata_with_defaults_uses_developer_placeholder_without_filename() {
        let metadata = BookMetadata::with_defaults(std::path::Path::new(""));
        assert_eq!(metadata.title, "Untitled Book");
    }

    #[test]
    fn metadata_with_defaults_sets_predefined_fields() {
        use std::path::Path;
        let path = Path::new("/books/test.md");
        let metadata = BookMetadata::with_defaults(path);

        assert_eq!(metadata.language, None);
        assert_eq!(metadata.cover_image, Some("cover.jpg".to_string()));
        assert!(metadata.rights.is_some());
        assert!(
            metadata
                .rights
                .as_ref()
                .unwrap()
                .contains("All Rights Reserved")
        );
    }

    #[test]
    fn metadata_validate_rejects_empty_title() {
        let metadata = BookMetadata {
            title: "".to_string(),
            author: "Author".to_string(),
            belongs_to_collection: None,
            group_position: None,
            language: None,
            rights: None,
            cover_image: None,
            identifier: None,
            ..Default::default()
        };
        assert!(metadata.validate().is_err());
    }

    #[test]
    fn metadata_validate_rejects_empty_author() {
        let metadata = BookMetadata {
            title: "Title".to_string(),
            author: "   ".to_string(), // whitespace only
            belongs_to_collection: None,
            group_position: None,
            language: None,
            rights: None,
            cover_image: None,
            identifier: None,
            ..Default::default()
        };
        assert!(metadata.validate().is_err());
    }

    #[test]
    fn metadata_validate_accepts_valid_data() {
        let metadata = BookMetadata {
            title: "My Book".to_string(),
            author: "Jane Doe".to_string(),
            belongs_to_collection: None,
            group_position: None,
            language: None,
            rights: None,
            cover_image: None,
            identifier: None,
            ..Default::default()
        };
        assert!(metadata.validate().is_ok());
    }

    #[test]
    fn metadata_serialization_roundtrip_with_all_fields() {
        let metadata = BookMetadata {
            title: "Test".to_string(),
            author: "Author".to_string(),
            belongs_to_collection: Some("Series".to_string()),
            group_position: Some(2),
            language: Some("ro-RO".to_string()),
            rights: Some("© 2025 All Rights Reserved".to_string()),
            cover_image: Some("cover.jpg".to_string()),
            identifier: Some(vec![Identifier {
                scheme: Some("ISBN-13".to_string()),
                text: Some("978-0-123456-78-9".to_string()),
            }]),
            ..Default::default()
        };

        let yaml = serde_yaml::to_string(&metadata).unwrap();
        let deserialized: BookMetadata = serde_yaml::from_str(&yaml).unwrap();

        assert_eq!(deserialized.title, metadata.title);
        assert_eq!(deserialized.author, metadata.author);
        assert_eq!(deserialized.language, metadata.language);
        assert_eq!(deserialized.rights, metadata.rights);
        assert_eq!(deserialized.cover_image, metadata.cover_image);
        assert_eq!(
            deserialized.identifier_display_text(),
            metadata.identifier_display_text()
        );
    }

    #[test]
    fn metadata_with_predefined_defaults_fills_missing_fields() {
        let metadata = BookMetadata {
            title: "Test".to_string(),
            author: "Author".to_string(),
            belongs_to_collection: None,
            group_position: None,
            language: None,
            rights: None,
            cover_image: None,
            identifier: None,
            ..Default::default()
        };

        let with_defaults = metadata.with_predefined_defaults();

        assert_eq!(with_defaults.language, None);
        assert_eq!(with_defaults.cover_image, Some("cover.jpg".to_string()));
        assert!(with_defaults.rights.is_some());
        assert!(
            with_defaults
                .rights
                .as_ref()
                .unwrap()
                .contains("All Rights Reserved")
        );
    }

    #[test]
    fn metadata_with_predefined_defaults_preserves_existing() {
        let metadata = BookMetadata {
            title: "Test".to_string(),
            author: "Author".to_string(),
            belongs_to_collection: None,
            group_position: None,
            language: Some("en-US".to_string()),
            rights: Some("Custom rights".to_string()),
            cover_image: Some("custom.jpg".to_string()),
            identifier: None,
            ..Default::default()
        };

        let with_defaults = metadata.with_predefined_defaults();

        // Should preserve existing values
        assert_eq!(with_defaults.language, Some("en-US".to_string()));
        assert_eq!(with_defaults.rights, Some("Custom rights".to_string()));
        assert_eq!(with_defaults.cover_image, Some("custom.jpg".to_string()));
    }

    #[test]
    fn identifier_display_text_works() {
        let id = Identifier {
            scheme: Some("ISBN-13".to_string()),
            text: Some("978-0-123456-78-9".to_string()),
        };
        assert_eq!(
            id.display_text(),
            Some("ISBN-13: 978-0-123456-78-9".to_string())
        );

        let id_no_scheme = Identifier {
            scheme: None,
            text: Some("978-0-123456-78-9".to_string()),
        };
        assert_eq!(
            id_no_scheme.display_text(),
            Some("978-0-123456-78-9".to_string())
        );

        let id_empty = Identifier::default();
        assert_eq!(id_empty.display_text(), None);
    }

    #[test]
    fn publication_options_default_preserves_generate_everything_behavior() {
        let options = PublicationOptions::default();
        assert!(options.embed_cover);
        assert!(options.epub);
        assert!(options.pdf);
        assert!(options.azw3);
        assert_eq!(options.pdf_profile, PdfPageProfile::default());
    }

    #[test]
    fn book_config_ignores_the_retired_per_book_pdf_section() {
        let config: BookConfig =
            serde_json::from_str(r#"{"replace-pairs": [], "pdf": {"active_profile": "bookbite"}}"#)
                .unwrap();

        assert_eq!(config.replace_pairs, Some(Vec::new()));
    }

    #[test]
    fn publication_options_deserialize_old_sessions_with_the_default_profile() {
        let options: PublicationOptions = serde_json::from_str(
            r#"{"embed_cover": true, "epub": true, "pdf": true, "azw3": true}"#,
        )
        .unwrap();

        assert_eq!(options.pdf_profile, PdfPageProfile::default());
    }

    #[test]
    fn publication_options_normalized_enables_epub_for_azw3() {
        let options = PublicationOptions {
            embed_cover: true,
            epub: false,
            pdf: false,
            azw3: true,
            ..Default::default()
        }
        .normalized();

        assert!(options.epub);
        assert!(options.azw3);
    }

    #[test]
    fn pdf_page_profile_dimensions_match_trim_sizes() {
        for (profile, width, height, trim_width, trim_height) in [
            (
                PdfPageProfile::Draft2Digital,
                "5.5in",
                "8.5in",
                139.7,
                215.9,
            ),
            (PdfPageProfile::Bookbite, "148mm", "210mm", 148.0, 210.0),
        ] {
            let (actual_width, actual_height) = profile.dimensions();
            assert_eq!(actual_width, width);
            assert_eq!(actual_height, height);
            let trim = profile.trim_mm();
            assert_eq!((trim.width_mm, trim.height_mm), (trim_width, trim_height));
        }
    }

    #[test]
    fn pdf_output_profiles_capture_identifier_policy() {
        assert_eq!(
            PdfPageProfile::Draft2Digital
                .output_profile()
                .identifier_display,
            IdentifierDisplayMode::Simple
        );
        assert_eq!(
            PdfPageProfile::Bookbite.output_profile().identifier_display,
            IdentifierDisplayMode::BibliotecaNationalaRomaniei
        );
    }

    #[test]
    fn pdf_page_profile_serializes_with_binding_wire_names() {
        assert_eq!(
            serde_json::to_string(&PdfPageProfile::Draft2Digital).unwrap(),
            r#""draft_2_digital""#
        );
        assert_eq!(
            serde_json::to_string(&PdfPageProfile::Bookbite).unwrap(),
            r#""bookbite""#
        );
    }

    #[test]
    fn print_isbn_reads_the_bibliographic_isbn_only() {
        let mut document = PdfProfileDocument::from(PdfPageProfile::Bookbite.output_profile());
        assert!(document.print_isbn().is_none());

        document.copyright = CopyrightRenderingConfig::BibliotecaNationalaRomaniei {
            author_heading: "Doe, Jane".to_string(),
            title: "Example Book".to_string(),
            title_suffix: String::new(),
            isbn: "  978-0-00-000000-2  ".to_string(),
            catalog_number: "821.0".to_string(),
        };
        assert_eq!(document.print_isbn(), Some("978-0-00-000000-2"));

        document.copyright = CopyrightRenderingConfig::BibliotecaNationalaRomaniei {
            author_heading: String::new(),
            title: String::new(),
            title_suffix: String::new(),
            isbn: "   ".to_string(),
            catalog_number: String::new(),
        };
        assert!(document.print_isbn().is_none());
    }

    #[test]
    fn copyright_rendering_config_serializes_as_tagged_union() {
        let config = CopyrightRenderingConfig::BibliotecaNationalaRomaniei {
            author_heading: "Doe, Jane".to_string(),
            title: "Example Book".to_string(),
            title_suffix: " / Jane Doe. - Oradea : Celestium, 2026".to_string(),
            isbn: "978-0-00-000000-2".to_string(),
            catalog_number: "821.0".to_string(),
        };

        let json = serde_json::to_string(&config).unwrap();

        assert!(json.contains(r#""type":"biblioteca_nationala_romaniei""#));
        assert!(json.contains(r#""catalog_number":"821.0""#));
    }

    #[test]
    fn pdf_profile_document_serializes_render_settings() {
        let document = PdfProfileDocument::from(PdfPageProfile::Bookbite.output_profile());
        let json = serde_json::to_string(&document).unwrap();

        assert_eq!(
            document.title_page.bottom_lines[0].text,
            "Editura Celestium"
        );
        assert_eq!(
            document.title_page.bottom_lines[1].text,
            format!("Oradea | {}", chrono::Local::now().year())
        );
        assert!(json.contains(r#""title_page""#));
        assert!(json.contains(r#""render""#));
        assert!(json.contains(r#""font_family":"Liberation Serif""#));
        assert!(json.contains(r#""pdf_engine":"xelatex""#));
    }

    #[test]
    fn available_pdf_page_profiles_exposes_catalog_metadata() {
        let profiles = available_pdf_page_profiles();

        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles[0].profile, PdfPageProfile::Draft2Digital);
        assert_eq!(profiles[0].label, "Draft2Digital");
        assert_eq!(
            profiles[0].identifier_display,
            IdentifierDisplayMode::Simple
        );
        assert_eq!(profiles[1].profile, PdfPageProfile::Bookbite);
        assert_eq!(profiles[1].width, "148mm");
        assert_eq!(profiles[1].height, "210mm");
        assert_eq!(
            profiles[1].identifier_display,
            IdentifierDisplayMode::BibliotecaNationalaRomaniei
        );
    }
}
