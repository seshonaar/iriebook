//! DesignCraft resource adapter.
//!
//! The workflow talks to capability-specific ports, never to the executable
//! directly. Template inspection is read-only: it opens the template in the CLI
//! process and asks for document geometry, guides, merge fields, fonts, and links.
//! Preflight and front rendering are separate capabilities so the ebook path never
//! receives print-only operations. The template archive is validated before the
//! CLI runs so a corrupt or non-DesignCraft file fails with an actionable message
//! instead of a renderer error.

use crate::resource_access::command;
use crate::utilities::cover_field_config::{STANDARD_COVER_FIELDS, validate_cover_field_name};
use crate::utilities::cover_metadata::CoverMergeFields;
#[cfg(test)]
use crate::utilities::cover_rich_text::parse as parse_rich_text;
use crate::utilities::cover_rich_text::{
    ParagraphAlignment, RichText, parse_with_style as parse_rich_text_with_style,
};
use crate::utilities::cover_template::{
    FRONT_ARTWORK_FIELD, ISBN_BARCODE_FIELD, TemplateFacts, TemplateField, TemplatePanelFact,
    TemplatePlaceholderAnchor, TemplatePlaceholderFact, WRAP_ARTWORK_FIELD, panel_role_from_name,
};
use crate::utilities::cover_text_breaks::{NO_BREAK_FIELDS, no_break_spans};
use crate::utilities::error::IrieBookError;
use crate::utilities::print_cover::{PanelRole, WrapTransformPlan};
use crate::utilities::wrap_pdf_standard::WrapPdfStandard;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[path = "designcraft_archive.rs"]
mod archive;

pub use archive::{
    DESIGNCRAFT_FORMAT_VERSION, DESIGNCRAFT_MIMETYPE, DesignCraftArchive, DesignCraftVersion,
    MINIMUM_SUPPORTED_MAJOR, MINIMUM_SUPPORTED_MINOR, validate_template_archive,
};

pub const DEFAULT_EXECUTABLE: &str = "designcraft-cli";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignCraftFontStatus {
    pub family: String,
    pub style: String,
    pub missing: bool,
    pub style_missing: bool,
    pub restricted_licence: bool,
    pub bitmap_only: bool,
    pub source: Option<String>,
    pub match_status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignCraftLinkStatus {
    pub asset: u64,
    pub name: String,
    pub path: Option<String>,
    pub storage: Option<String>,
    pub status: Option<String>,
    pub refused: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignCraftPreflightIssue {
    pub severity: String,
    pub kind: String,
    pub message: String,
    pub item: Option<u64>,
    pub page: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DesignCraftPreflight {
    pub errors: u32,
    pub warnings: u32,
    pub issues: Vec<DesignCraftPreflightIssue>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DesignCraftInspection {
    pub archive: DesignCraftArchive,
    pub version: DesignCraftVersion,
    pub page_count: u32,
    pub facing_pages: bool,
    pub page_width_pt: f64,
    pub page_height_pt: f64,
    pub fold_guides_x_pt: Vec<f64>,
    pub panels: Vec<TemplatePanelFact>,
    pub story_ids: Vec<u64>,
    pub fields: Vec<TemplateField>,
    pub placeholders: Vec<TemplatePlaceholderFact>,
    pub fonts: Vec<DesignCraftFontStatus>,
    pub links: Vec<DesignCraftLinkStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MissingMergeImage {
    pub field: String,
    pub path: String,
    pub record: u32,
}

impl MissingMergeImage {
    pub fn label(&self) -> String {
        format!("{}: {}", self.field, self.path)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DesignCraftMergeSummary {
    pub records: u32,
    pub pages: u32,
    pub missing_images: Vec<MissingMergeImage>,
    pub overset_stories: u32,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DesignCraftPngRender {
    pub path: PathBuf,
    pub width_px: u32,
    pub height_px: u32,
    pub merge: DesignCraftMergeSummary,
    pub staging_warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignCraftPdfValidation {
    pub standard: String,
    pub valid: bool,
    pub issues: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesignCraftWrapWarningKind {
    Overset,
    Resource,
    Other,
}

/// A tool-reported wrap warning. The adapter classifies DesignCraft's warning
/// vocabulary so the manager can block only finished-export classes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignCraftWrapWarning {
    pub kind: DesignCraftWrapWarningKind,
    pub message: String,
}

impl DesignCraftWrapWarning {
    fn classify(message: String) -> Self {
        let lower = message.to_ascii_lowercase();
        let kind = if lower.contains("do not fit") || lower.contains("overset") {
            DesignCraftWrapWarningKind::Overset
        } else if lower.contains("font")
            || lower.contains("link")
            || lower.contains("resource")
            || lower.contains("missing image")
        {
            DesignCraftWrapWarningKind::Resource
        } else {
            DesignCraftWrapWarningKind::Other
        };
        Self { kind, message }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DesignCraftWrapRender {
    pub path: PathBuf,
    pub pages: u32,
    pub overset_stories: u32,
    pub overset_details: Vec<String>,
    pub warnings: Vec<DesignCraftWrapWarning>,
    pub validation: DesignCraftPdfValidation,
    pub staging_warnings: Vec<String>,
}

impl DesignCraftInspection {
    /// Neutral facts for the print-cover engine. No conformance decision is made here.
    pub fn facts(&self) -> TemplateFacts {
        TemplateFacts {
            page_count: self.page_count,
            facing_pages: self.facing_pages,
            page_width_pt: self.page_width_pt,
            page_height_pt: self.page_height_pt,
            fold_guides_x_pt: self.fold_guides_x_pt.clone(),
            panels: self.panels.clone(),
            fields: self.fields.clone(),
            placeholders: self.placeholders.clone(),
        }
    }

    pub fn panels_in_role(&self, role: PanelRole) -> Vec<&TemplatePanelFact> {
        self.panels
            .iter()
            .filter(|panel| panel.role == Some(role))
            .collect()
    }

    /// Transform targets for one role, choosing one level only.
    ///
    /// If a role group exists, moving that group already moves its descendants;
    /// returning the children as well would move them twice. If no group exists,
    /// the named frames are the targets.
    pub fn resource_issues(&self) -> Vec<DesignCraftResourceIssue> {
        let mut issues = Vec::new();
        for font in &self.fonts {
            let label = if font.style.is_empty() {
                font.family.clone()
            } else {
                format!("{} {}", font.family, font.style)
            };
            if font.missing || font.style_missing {
                issues.push(DesignCraftResourceIssue::error(
                    DesignCraftResourceIssueKind::MissingFont,
                    format!("Template font is missing: {label}"),
                ));
            }
            if font.restricted_licence {
                issues.push(DesignCraftResourceIssue::error(
                    DesignCraftResourceIssueKind::RestrictedFont,
                    format!("Template font cannot be embedded: {label}"),
                ));
            }
            if font.bitmap_only {
                issues.push(DesignCraftResourceIssue::warning(
                    DesignCraftResourceIssueKind::BitmapFont,
                    format!("Template font is bitmap-only: {label}"),
                ));
            }
        }
        for link in &self.links {
            let refused = link
                .refused
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty());
            if refused || status_is(link.status.as_deref(), "missing") {
                issues.push(DesignCraftResourceIssue::error(
                    DesignCraftResourceIssueKind::BrokenLink,
                    format!(
                        "Template linked asset is unavailable: {}{}",
                        link.name,
                        link.path
                            .as_deref()
                            .map(|path| format!(" ({path})"))
                            .unwrap_or_default()
                    ),
                ));
            } else if status_is(link.status.as_deref(), "modified") {
                issues.push(DesignCraftResourceIssue::warning(
                    DesignCraftResourceIssueKind::ModifiedLink,
                    format!(
                        "Template linked asset changed since it was placed: {}",
                        link.name
                    ),
                ));
            }
        }
        issues
    }

    pub fn blocking_issues(&self) -> Vec<DesignCraftResourceIssue> {
        self.resource_issues()
            .into_iter()
            .filter(|issue| issue.severity == DesignCraftResourceSeverity::Error)
            .collect()
    }
}

fn status_is(status: Option<&str>, expected: &str) -> bool {
    status.is_some_and(|value| value.eq_ignore_ascii_case(expected))
}

#[derive(Debug)]
struct PreparedMerge {
    row: Value,
    rich_text: BTreeMap<String, RichText>,
}

impl PreparedMerge {
    /// The plain text this merge hands a field, if the field is present.
    ///
    /// Artwork slots are always present but empty; callers that need text check
    /// for a non-empty value themselves.
    fn field_text(&self, field: &str) -> Option<&str> {
        self.row.get("rows")?.get(0)?.get(field)?.as_str()
    }
}

fn prepare_merge(merge: &CoverMergeFields) -> Result<PreparedMerge, IrieBookError> {
    let mut row = serde_json::Map::new();
    // Extras go in first so a caller-supplied colliding key can never replace
    // edition metadata. The parser refuses reserved keys; this ordering is the
    // payload's own precedence guard.
    for (key, value) in &merge.extras {
        row.insert(key.clone(), json!(value));
    }
    row.insert("Title".to_string(), json!(merge.title));
    row.insert(
        "Series".to_string(),
        json!(merge.series.clone().unwrap_or_default()),
    );
    row.insert(
        "Volume".to_string(),
        json!(merge.volume.clone().unwrap_or_default()),
    );
    // Always present so a template can bind the spine line without leaving a
    // literal placeholder when the book has no volume.
    row.insert("SideVolume".to_string(), json!(merge.side_volume()));
    row.insert("Author".to_string(), json!(merge.author));
    row.insert(
        "Blurb".to_string(),
        json!(merge.blurb.clone().unwrap_or_default()),
    );
    // Always present: an absent picture is the intentional blank. An omitted
    // key would leave the design-time placeholder in place.
    row.insert(
        FRONT_ARTWORK_FIELD.to_string(),
        json!(
            merge
                .front_artwork
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default()
        ),
    );
    row.insert(
        WRAP_ARTWORK_FIELD.to_string(),
        json!(
            merge
                .wrap_artwork
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default()
        ),
    );
    // Optional: omit the key entirely when the book has no ISBN. Unlike the
    // always-present artwork slots, an empty image path would be reported as a
    // missing image and block the wrap. An omitted key leaves the frame blank.
    if let Some(path) = &merge.isbn_barcode {
        row.insert(
            ISBN_BARCODE_FIELD.to_string(),
            json!(path.to_string_lossy()),
        );
    }

    // Every mergeable cover text field uses the dialect when its effective
    // formatting enables markdown. Standard fields and validated custom fields
    // only: artwork/barcode slots are never parsed as prose.
    let mut text_fields: BTreeSet<String> = STANDARD_COVER_FIELDS
        .iter()
        .map(|field| (*field).to_owned())
        .collect();
    text_fields.extend(
        merge
            .extras
            .keys()
            .filter(|field| validate_cover_field_name(field).is_ok())
            .cloned(),
    );
    let mut rich_text = BTreeMap::new();
    for field in text_fields {
        let formatting = merge.field_formatting(&field);
        if !formatting.uses_markdown() {
            continue;
        }
        let Some(value) = row
            .get(&field)
            .and_then(Value::as_str)
            .map(ToOwned::to_owned)
        else {
            continue;
        };
        let parsed = parse_rich_text_with_style(&value, &formatting.style).map_err(|error| {
            IrieBookError::DesignCraftMerge(format!("{field} formatting: {error}"))
        })?;
        row.insert(field.clone(), json!(parsed.plain_text));
        if parsed.has_formatting() {
            rich_text.insert(field, parsed);
        }
    }

    Ok(PreparedMerge {
        row: json!({ "rows": [Value::Object(row)] }),
        rich_text,
    })
}

/// Text placeholder targets that a post-merge treatment can address.
///
/// Treatments work on the template's byte offsets, which stay exact only while
/// a field has one placeholder in a story: a second placeholder of the same
/// field shifts when the first one grows. Writing formatting at the old offset
/// would hit unrelated characters and raise no error, so the adapter refuses
/// the design instead of mis-anchoring.
fn treatment_targets(
    placeholders: &[TemplatePlaceholderFact],
    field: &str,
) -> Result<Vec<(u64, usize)>, IrieBookError> {
    let mut targets: Vec<(u64, usize)> = Vec::new();
    for placeholder in placeholders {
        if placeholder.field != field {
            continue;
        }
        let TemplatePlaceholderAnchor::Text { story, start, .. } = placeholder.anchor else {
            continue;
        };
        if targets
            .iter()
            .any(|(known_story, known_start)| *known_story == story && *known_start != start)
        {
            return Err(IrieBookError::DesignCraftMerge(format!(
                "the template places {field} more than once in story {story}; \
                 post-merge text offsets are unresolved"
            )));
        }
        if !targets.contains(&(story, start)) {
            targets.push((story, start));
        }
    }
    Ok(targets)
}

/// Turn parsed field ranges into DesignCraft selection and formatting commands.
///
/// The placeholder's `start` is the field's base offset in its template story.
/// Emphasis is emitted before any No Break patch, so overlapping attributes
/// combine rather than replace: `type.char` only changes the attributes it
/// names.
fn rich_text_commands(
    placeholders: &[TemplatePlaceholderFact],
    rich_text: &BTreeMap<String, RichText>,
    first_command_index: usize,
) -> Result<Vec<String>, IrieBookError> {
    let mut commands = Vec::new();
    let mut colors: Vec<String> = Vec::new();
    for rich in rich_text.values() {
        for span in &rich.spans {
            if let Some(color) = &span.color
                && !colors.contains(color)
            {
                colors.push(color.clone());
            }
        }
    }
    let mut color_references = BTreeMap::new();
    for color in colors {
        // DesignCraft's type.char fill names an existing swatch. The transient
        // swatch lives only in the staged render; `$N.name` resolves the actual
        // unique name so a design swatch collision cannot pick the wrong color.
        let command_index = first_command_index + commands.len();
        let swatch_name = format!("IrieBook blurb {}", color.trim_start_matches('#'));
        commands.push(format!(
            "swatch.create={}",
            json!({"name": swatch_name, "color": color})
        ));
        color_references.insert(color, format!("${command_index}.name"));
    }
    for (field, rich) in rich_text {
        for (story, base_offset) in treatment_targets(placeholders, field)? {
            for paragraph in &rich.paragraphs {
                let Some(alignment) = paragraph.alignment else {
                    continue;
                };
                if paragraph.start_byte == paragraph.end_byte {
                    continue;
                }
                let anchor = base_offset + paragraph.start_byte;
                commands.push(format!(
                    "text.select={}",
                    json!({"story": story, "anchor": anchor, "focus": anchor})
                ));
                commands.push(format!(
                    "type.align={}",
                    json!({"align": alignment_token(alignment)})
                ));
            }
            for span in &rich.spans {
                let anchor = base_offset + span.start_byte;
                let focus = base_offset + span.end_byte;
                commands.push(format!(
                    "text.select={}",
                    json!({"story": story, "anchor": anchor, "focus": focus})
                ));
                if span.bold {
                    commands.push(format!("type.bold={}", json!({"on": true})));
                }
                if span.italic {
                    commands.push(format!("type.italic={}", json!({"on": true})));
                }
                if span.color.is_some() || span.size_pt.is_some() {
                    let mut attrs = serde_json::Map::new();
                    if let Some(color) = &span.color {
                        attrs.insert("fill".to_string(), json!(color_references[color]));
                    }
                    if let Some(size_pt) = span.size_pt {
                        attrs.insert("size".to_string(), json!(size_pt));
                    }
                    commands.push(format!("type.char={}", json!({"attrs": attrs})));
                }
            }
        }
    }
    Ok(commands)
}

/// No Break overrides for merged fields that must not break at a hard hyphen.
///
/// DesignCraft offers a line break after a hyphen whatever the paragraph's
/// hyphenation setting says, so the blurb can split a Romanian bind such as
/// "să-l" between two lines. The override is local character formatting applied
/// after the merge: it leaves the text untouched, and no design style can undo
/// it. It patches the character attributes of the selection rather than
/// replacing them, so a bold or italic hyphenated word keeps its emphasis.
fn no_break_commands(
    placeholders: &[TemplatePlaceholderFact],
    prepared: &PreparedMerge,
) -> Result<Vec<String>, IrieBookError> {
    let mut commands = Vec::new();
    for field in NO_BREAK_FIELDS {
        let Some(text) = prepared.field_text(field) else {
            continue;
        };
        for (story, base_offset) in treatment_targets(placeholders, field)? {
            for span in no_break_spans(text) {
                commands.push(format!(
                    "text.select={}",
                    json!({
                        "story": story,
                        "anchor": base_offset + span.start,
                        "focus": base_offset + span.end
                    })
                ));
                commands.push(format!("type.char={}", json!({"attrs": {"noBreak": true}})));
            }
        }
    }
    Ok(commands)
}

fn alignment_token(alignment: ParagraphAlignment) -> &'static str {
    match alignment {
        ParagraphAlignment::Left => "left",
        ParagraphAlignment::Center => "center",
        ParagraphAlignment::Right => "right",
        ParagraphAlignment::Justify => "leftJustified",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesignCraftResourceSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesignCraftResourceIssueKind {
    MissingFont,
    RestrictedFont,
    BitmapFont,
    BrokenLink,
    ModifiedLink,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignCraftResourceIssue {
    pub severity: DesignCraftResourceSeverity,
    pub kind: DesignCraftResourceIssueKind,
    pub message: String,
}

impl DesignCraftResourceIssue {
    fn error(kind: DesignCraftResourceIssueKind, message: String) -> Self {
        Self {
            severity: DesignCraftResourceSeverity::Error,
            kind,
            message,
        }
    }

    fn warning(kind: DesignCraftResourceIssueKind, message: String) -> Self {
        Self {
            severity: DesignCraftResourceSeverity::Warning,
            kind,
            message,
        }
    }
}

/// Template inspection capability. It never renders or mutates a document.
pub trait DesignCraftInspector: Send + Sync {
    fn executable_version(&self) -> Result<DesignCraftVersion, IrieBookError>;
    fn inspect_template(&self, template: &Path) -> Result<DesignCraftInspection, IrieBookError>;
}

/// Workspace design thumbnails. Kept separate from inspection so the design
/// library tab can degrade to no thumbnail when the renderer is unavailable.
pub trait DesignCraftThumbnailer: Send + Sync {
    fn render_thumbnail(
        &self,
        design: &Path,
        output: &Path,
        size: u32,
    ) -> Result<(), IrieBookError>;
}

/// Print preflight capability. The ebook-front path does not receive this port.
pub trait DesignCraftPreflightAccess: Send + Sync {
    fn preflight_template(&self, template: &Path) -> Result<DesignCraftPreflight, IrieBookError>;
}

/// Ebook-front render/merge capability.
pub trait DesignCraftFrontRenderer: Send + Sync {
    fn render_front_png(
        &self,
        template: &Path,
        output: &Path,
        merge: &CoverMergeFields,
        scale: u32,
    ) -> Result<DesignCraftPngRender, IrieBookError>;
}

/// Paperback-wrap render/transform capability. The manager supplies the engine's
/// neutral plan; this adapter applies it through named roles.
pub trait DesignCraftWrapRenderer: Send + Sync {
    fn render_wrap_pdf(
        &self,
        template: &Path,
        output: &Path,
        merge: &CoverMergeFields,
        inspection: &DesignCraftInspection,
        plan: &WrapTransformPlan,
    ) -> Result<DesignCraftWrapRender, IrieBookError>;
}

#[derive(Clone)]
pub struct DesignCraftCli {
    executable: PathBuf,
}

impl DesignCraftCli {
    pub fn new(executable: impl Into<PathBuf>) -> Self {
        Self {
            executable: executable.into(),
        }
    }

    pub fn from_path() -> Self {
        Self::new(DEFAULT_EXECUTABLE)
    }

    pub(crate) fn ensure_supported(&self) -> Result<DesignCraftVersion, IrieBookError> {
        let version = self.executable_version()?;
        if !version.is_supported() {
            return Err(IrieBookError::DesignCraftUnavailable(format!(
                "DesignCraft {version} is too old; {MINIMUM_SUPPORTED_MAJOR}.{MINIMUM_SUPPORTED_MINOR}.0 or newer is required"
            )));
        }
        Ok(version)
    }

    fn stage_template(
        &self,
        template: &Path,
    ) -> Result<(tempfile::TempDir, PathBuf, Vec<String>), IrieBookError> {
        let staging = tempfile::TempDir::new().map_err(|error| {
            IrieBookError::DesignCraftCommand(format!("could not create a staging folder: {error}"))
        })?;
        let staged = staging.path().join("staged.designcraft");
        let save_copy = format!(
            "file.saveACopy={}",
            json!({"path": staged.to_string_lossy(), "embedLinks": true})
        );
        let staged_results = self.run_commands(template, &["data.source.remove", &save_copy])?;
        let saved: RawSaveCopy = from_value(
            staged_results.last().ok_or_else(|| {
                IrieBookError::DesignCraftCommand("file.saveACopy returned no result".to_string())
            })?,
            "file.saveACopy",
        )?;
        if !staged.is_file() {
            return Err(IrieBookError::DesignCraftCommand(format!(
                "file.saveACopy did not write the staged template: {}",
                staged.display()
            )));
        }
        Ok((staging, staged, saved.warnings))
    }

    pub(crate) fn validate_pdf(
        &self,
        path: &Path,
    ) -> Result<DesignCraftPdfValidation, IrieBookError> {
        let mut invocation = Command::new(&self.executable);
        command::remove_appimage_environment(&mut invocation);
        let output = invocation
            .arg("validate-pdf")
            .arg(path)
            .arg("--standard")
            .arg(WrapPdfStandard::CURRENT.cli_token())
            .stdin(Stdio::null())
            .output()
            .map_err(|error| {
                IrieBookError::DesignCraftUnavailable(format!(
                    "could not launch {}: {error}",
                    self.executable.display()
                ))
            })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(IrieBookError::DesignCraftCommand(format!(
                "{} validate-pdf failed with {}: {}",
                self.executable.display(),
                output.status,
                stderr.trim()
            )));
        }
        let raw = String::from_utf8_lossy(&output.stdout);
        let parsed: Value = serde_json::from_str(raw.trim()).map_err(|error| {
            IrieBookError::DesignCraftCommand(format!(
                "validate-pdf returned unusable JSON: {error}"
            ))
        })?;
        let validation: RawPdfExportValidation = from_value(&parsed, "validate-pdf")?;
        if !WrapPdfStandard::CURRENT.matches_reported(&validation.standard) {
            return Err(IrieBookError::DesignCraftCommand(format!(
                "{} validated as {} instead of {}",
                path.display(),
                validation.standard,
                WrapPdfStandard::CURRENT.reported_label()
            )));
        }
        Ok(DesignCraftPdfValidation {
            standard: validation.standard,
            valid: validation.valid,
            issues: validation.issues,
            warnings: validation.warnings,
        })
    }

    fn run_commands(
        &self,
        template: &Path,
        commands: &[&str],
    ) -> Result<Vec<Value>, IrieBookError> {
        self.run_invocation(template, commands, None)
    }

    fn run_commands_with_export(
        &self,
        template: &Path,
        commands: &[&str],
        scale: u32,
        export: &Path,
    ) -> Result<Vec<Value>, IrieBookError> {
        self.run_invocation(template, commands, Some((scale, export)))
    }

    pub(crate) fn run_blank_commands(
        &self,
        commands: &[&str],
    ) -> Result<Vec<Value>, IrieBookError> {
        self.run_invocation_optional(None, commands, None)
    }

    fn run_invocation(
        &self,
        template: &Path,
        commands: &[&str],
        export: Option<(u32, &Path)>,
    ) -> Result<Vec<Value>, IrieBookError> {
        self.run_invocation_optional(Some(template), commands, export)
    }

    fn run_invocation_optional(
        &self,
        template: Option<&Path>,
        commands: &[&str],
        export: Option<(u32, &Path)>,
    ) -> Result<Vec<Value>, IrieBookError> {
        let mut invocation = Command::new(&self.executable);
        command::remove_appimage_environment(&mut invocation);
        invocation.arg("run").stdin(Stdio::null());
        if let Some(template) = template {
            invocation.arg("--in").arg(template);
        }
        for id in commands {
            invocation.arg("--cmd").arg(id);
        }
        if let Some((scale, path)) = export {
            invocation
                .arg("--page")
                .arg("0")
                .arg("--scale")
                .arg(scale.to_string())
                .arg("--export")
                .arg(path);
        }
        let output = invocation.output().map_err(|error| {
            IrieBookError::DesignCraftUnavailable(format!(
                "could not launch {}: {error}",
                self.executable.display()
            ))
        })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(IrieBookError::DesignCraftCommand(format!(
                "{} {} failed with {}: {}",
                self.executable.display(),
                commands.join(", "),
                output.status,
                stderr.trim()
            )));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_command_results(stdout.trim(), commands.len()).map_err(|message| {
            IrieBookError::DesignCraftCommand(format!(
                "{} returned unusable JSON: {message}",
                self.executable.display()
            ))
        })
    }
}

impl DesignCraftInspector for DesignCraftCli {
    fn executable_version(&self) -> Result<DesignCraftVersion, IrieBookError> {
        let mut invocation = Command::new(&self.executable);
        command::remove_appimage_environment(&mut invocation);
        let output = invocation
            .arg("--version")
            .stdin(Stdio::null())
            .output()
            .map_err(|error| {
                IrieBookError::DesignCraftUnavailable(format!(
                    "could not launch {}: {error}",
                    self.executable.display()
                ))
            })?;
        if !output.status.success() {
            return Err(IrieBookError::DesignCraftUnavailable(format!(
                "{} --version exited with {}",
                self.executable.display(),
                output.status
            )));
        }
        let raw = String::from_utf8_lossy(&output.stdout);
        DesignCraftVersion::parse(raw.trim()).ok_or_else(|| {
            IrieBookError::DesignCraftUnavailable(format!(
                "{} did not report a parseable version: {:?}",
                self.executable.display(),
                raw.trim()
            ))
        })
    }

    fn inspect_template(&self, template: &Path) -> Result<DesignCraftInspection, IrieBookError> {
        let archive = validate_template_archive(template)?;
        let placeholders = archive.placeholders.clone();
        let version = self.ensure_supported()?;
        let results = self.run_commands(
            template,
            &[
                "document.inspect",
                "guide.list",
                "data.fields",
                "font.list",
                "links.list",
            ],
        )?;
        if results.len() < 5 {
            return Err(IrieBookError::DesignCraftCommand(format!(
                "expected 5 inspection results, received {}",
                results.len()
            )));
        }

        let document: RawInspect = from_value(&results[0], "document.inspect")?;
        let guides: Vec<RawGuide> = from_value(&results[1], "guide.list")?;
        let fields: Vec<RawField> = from_value(&results[2], "data.fields")?;
        let fonts: Vec<RawFont> = from_value(&results[3], "font.list")?;
        let links: Vec<RawLink> = from_value(&results[4], "links.list")?;

        let fold_guides_x_pt = guides
            .into_iter()
            .filter(|guide| guide.orientation.eq_ignore_ascii_case("vertical"))
            .map(|guide| guide.position)
            .filter(|position| position.is_finite())
            .collect();

        let mut panels = Vec::new();
        let mut story_ids = Vec::new();
        for spread in &document.spreads {
            collect_panels(&spread.items, None, &mut panels);
            collect_story_ids(&spread.items, &mut story_ids);
        }

        Ok(DesignCraftInspection {
            archive,
            version,
            page_count: document.page_count,
            facing_pages: document.settings.facing_pages,
            page_width_pt: document.settings.page_width,
            page_height_pt: document.settings.page_height,
            fold_guides_x_pt,
            panels,
            story_ids,
            fields: fields
                .into_iter()
                .map(|field| TemplateField {
                    name: field.name,
                    uses: field.uses,
                })
                .collect(),
            placeholders,
            fonts: fonts
                .into_iter()
                .map(|font| DesignCraftFontStatus {
                    family: font.family,
                    style: font.style,
                    missing: font.missing,
                    style_missing: font.style_missing,
                    restricted_licence: font.restricted_licence,
                    bitmap_only: font.bitmap_only,
                    source: font.source,
                    match_status: font.match_status,
                })
                .collect(),
            links: links
                .into_iter()
                .map(|link| DesignCraftLinkStatus {
                    asset: link.asset,
                    name: link.name,
                    path: link.path,
                    storage: link.storage,
                    status: link.status,
                    refused: link.refused,
                })
                .collect(),
        })
    }
}

impl DesignCraftThumbnailer for DesignCraftCli {
    fn render_thumbnail(
        &self,
        design: &Path,
        output: &Path,
        size: u32,
    ) -> Result<(), IrieBookError> {
        let mut invocation = Command::new(&self.executable);
        command::remove_appimage_environment(&mut invocation);
        let result = invocation
            .arg("thumbnail")
            .arg(design)
            .arg(output)
            .arg(size.to_string())
            .stdin(Stdio::null())
            .output()
            .map_err(|error| {
                IrieBookError::DesignCraftUnavailable(format!(
                    "could not launch {}: {error}",
                    self.executable.display()
                ))
            })?;
        if !result.status.success() {
            return Err(IrieBookError::DesignCraftCommand(format!(
                "thumbnail exited with {}: {}",
                result.status,
                String::from_utf8_lossy(&result.stderr).trim()
            )));
        }
        Ok(())
    }
}

impl DesignCraftPreflightAccess for DesignCraftCli {
    fn preflight_template(&self, template: &Path) -> Result<DesignCraftPreflight, IrieBookError> {
        validate_template_archive(template)?;
        self.ensure_supported()?;
        let results = self.run_commands(template, &["preflight.run"])?;
        let raw: RawPreflight = from_value(
            results.last().ok_or_else(|| {
                IrieBookError::DesignCraftCommand("preflight.run returned no result".to_string())
            })?,
            "preflight.run",
        )?;
        Ok(DesignCraftPreflight {
            errors: raw.errors,
            warnings: raw.warnings,
            issues: raw
                .issues
                .into_iter()
                .map(|issue| DesignCraftPreflightIssue {
                    severity: issue.severity,
                    kind: issue.kind,
                    message: issue.message,
                    item: issue.item,
                    page: issue.page,
                })
                .collect(),
        })
    }
}

impl DesignCraftFrontRenderer for DesignCraftCli {
    fn render_front_png(
        &self,
        template: &Path,
        output: &Path,
        merge: &CoverMergeFields,
        scale: u32,
    ) -> Result<DesignCraftPngRender, IrieBookError> {
        merge.validate().map_err(IrieBookError::DesignCraftMerge)?;
        if scale == 0 {
            return Err(IrieBookError::DesignCraftMerge(
                "render scale must be greater than zero".to_string(),
            ));
        }
        let prepared = prepare_merge(merge)?;
        let archive = validate_template_archive(template)?;
        self.ensure_supported()?;

        let (_staging, staged, staging_warnings) = self.stage_template(template)?;

        let mut commands = vec![format!(
            "data.merge={}",
            serde_json::to_string(&prepared.row).map_err(|error| {
                IrieBookError::DesignCraftMerge(format!("could not serialize merge data: {error}"))
            })?
        )];
        commands.extend(rich_text_commands(
            &archive.placeholders,
            &prepared.rich_text,
            1,
        )?);
        // No Break is a merge-text rule, not a page special case: it belongs
        // wherever merged text is rendered. No shipped front template places
        // the blurb, so this is a no-op today, and a design that does place it
        // on the front still gets the rule.
        commands.extend(no_break_commands(&archive.placeholders, &prepared)?);
        let command_refs: Vec<&str> = commands.iter().map(String::as_str).collect();
        let merge_results = self.run_commands_with_export(&staged, &command_refs, scale, output)?;
        let raw: RawMergeResult = from_value(
            merge_results.first().ok_or_else(|| {
                IrieBookError::DesignCraftCommand("data.merge returned no result".to_string())
            })?,
            "data.merge",
        )?;
        let missing_images = resolved_missing_images(raw.missing_images);
        if !missing_images.is_empty() {
            return Err(IrieBookError::DesignCraftMerge(format!(
                "merged artwork is missing: {}",
                missing_images
                    .iter()
                    .map(MissingMergeImage::label)
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
        let (width_px, height_px) = png_dimensions(output)?;

        Ok(DesignCraftPngRender {
            path: output.to_path_buf(),
            width_px,
            height_px,
            merge: DesignCraftMergeSummary {
                records: raw.records,
                pages: raw.pages,
                missing_images,
                overset_stories: raw.overset_stories,
                warnings: raw.warnings,
            },
            staging_warnings,
        })
    }
}

impl DesignCraftWrapRenderer for DesignCraftCli {
    fn render_wrap_pdf(
        &self,
        template: &Path,
        output: &Path,
        merge: &CoverMergeFields,
        inspection: &DesignCraftInspection,
        plan: &WrapTransformPlan,
    ) -> Result<DesignCraftWrapRender, IrieBookError> {
        merge.validate().map_err(IrieBookError::DesignCraftMerge)?;
        let prepared = prepare_merge(merge)?;
        validate_template_archive(template)?;
        self.ensure_supported()?;
        let (_staging, staged, mut staging_warnings) = self.stage_template(template)?;

        let mut commands = vec![format!(
            "data.merge={}",
            serde_json::to_string(&prepared.row).map_err(|error| {
                IrieBookError::DesignCraftMerge(format!("could not serialize merge data: {error}"))
            })?
        )];
        commands.extend(rich_text_commands(
            &inspection.placeholders,
            &prepared.rich_text,
            1,
        )?);
        commands.extend(no_break_commands(&inspection.placeholders, &prepared)?);
        commands.push(format!(
            "layout.documentSetup={}",
            json!({
                "width": plan.page_width_pt,
                "height": plan.page_height_pt,
                "bleed": plan.bleed_pt
            })
        ));
        for shift in &plan.shifts {
            commands.push(format!(
                "transform.move={}",
                json!({"ids": shift.target_ids, "dx": shift.dx_pt, "dy": shift.dy_pt})
            ));
        }
        if let Some(artwork) = &plan.front_artwork {
            commands.push(format!(
                "transform.resize={}",
                json!({"from": artwork.from_pt, "to": artwork.to_pt, "ids": [artwork.id]})
            ));
        }
        for fit in &plan.fits {
            commands.push(format!(
                "transform.resize={}",
                json!({"from": fit.from_pt, "to": fit.to_pt, "ids": fit.target_ids, "content": true})
            ));
        }

        if let Some(barcode) = &plan.barcode {
            commands.push(format!(
                "transform.resize={}",
                json!({"from": barcode.from_pt, "to": barcode.to_pt, "ids": [barcode.id]})
            ));
            commands.push(format!(
                "object.fit={}",
                json!({"ids": [barcode.id], "mode": "fillProportionally", "ref": 4})
            ));
        }

        commands.push(format!(
            "transform.resize={}",
            json!({"from": plan.background_from_pt, "to": plan.background_to_pt, "ids": [plan.background_id]})
        ));

        for guide in &plan.guide_shifts {
            commands.push(format!(
                "guide.move={}",
                json!({"page": 0, "index": guide.index, "position": guide.position_pt})
            ));
        }
        if let Some(artwork) = &plan.front_artwork {
            commands.push(format!(
                "object.fit={}",
                json!({"ids": [artwork.id], "mode": "fillProportionally", "ref": 4})
            ));
        }
        let support = plan.blurb_support.as_ref();
        let merged_path = staged.with_file_name("merged.designcraft");
        if let Some(support) = support {
            // The design owns the support's look and gap. DesignCraft fits the
            // text; IrieBook reads the fitted frame and reapplies that gap below.
            commands.push(format!(
                "object.textFrameOptions={}",
                json!({
                    "ids": [support.text_id],
                    "autoSize": "heightOnly",
                    "autoSizeReference": "topLeft"
                })
            ));
            commands.push(format!(
                "file.saveACopy={}",
                json!({"path": merged_path.to_string_lossy(), "embedLinks": true})
            ));
        } else {
            append_story_and_export(&mut commands, inspection, merge, output);
        }
        let command_refs: Vec<&str> = commands.iter().map(String::as_str).collect();
        let mut results = self.run_commands(&staged, &command_refs)?;
        let merged: RawMergeResult = from_value(
            results.first().ok_or_else(|| {
                IrieBookError::DesignCraftCommand("data.merge returned no result".to_string())
            })?,
            "data.merge",
        )?;
        if let Some(support) = support {
            let saved: RawSaveCopy = from_value(
                results.last().ok_or_else(|| {
                    IrieBookError::DesignCraftCommand(
                        "file.saveACopy returned no result".to_string(),
                    )
                })?,
                "file.saveACopy",
            )?;
            staging_warnings.extend(saved.warnings);
            let inspected = self.run_commands(&merged_path, &["document.inspect"])?;
            let document: RawInspect = from_value(
                inspected.first().ok_or_else(|| {
                    IrieBookError::DesignCraftCommand(
                        "document.inspect returned no result".to_string(),
                    )
                })?,
                "document.inspect",
            )?;
            let mut panels = Vec::new();
            for spread in &document.spreads {
                collect_panels(&spread.items, None, &mut panels);
            }
            let bounds = |id: u64| {
                panels
                    .iter()
                    .find(|panel| panel.id == Some(id))
                    .and_then(|panel| panel.bounds_pt)
                    .ok_or_else(|| {
                        IrieBookError::DesignCraftCommand(format!(
                            "merged support pair is missing frame {id}"
                        ))
                    })
            };
            let text_pt = bounds(support.text_id)?;
            let support_from_pt = bounds(support.support_id)?;
            let support_to_pt =
                crate::utilities::print_cover::support_bounds_for(text_pt, support.padding_pt);
            let mut commands = vec![format!(
                "transform.resize={}",
                json!({
                    "from": support_from_pt,
                    "to": support_to_pt,
                    "ids": [support.support_id],
                    "content": true
                })
            )];
            append_story_and_export(&mut commands, inspection, merge, output);
            let command_refs: Vec<&str> = commands.iter().map(String::as_str).collect();
            results = self.run_commands(&merged_path, &command_refs)?;
        }
        let mut returned_stories = BTreeMap::new();
        for value in &results {
            let is_story =
                value.get("id").and_then(Value::as_u64).is_some() && value.get("frames").is_some();
            if !is_story {
                continue;
            }
            let raw: RawStory = from_value(value, "story.get")?;
            let story_id = raw.id;
            if returned_stories.insert(story_id, raw).is_some() {
                return Err(IrieBookError::DesignCraftCommand(format!(
                    "story.get returned story {story_id} more than once"
                )));
            }
        }
        let mut overset_details = Vec::new();
        for story in &inspection.story_ids {
            let raw = returned_stories.remove(story).ok_or_else(|| {
                IrieBookError::DesignCraftCommand(format!(
                    "story.get for story {story} returned no result"
                ))
            })?;
            if raw.overset.is_some() {
                overset_details.push(format!(
                    "story {story}: {} character(s) do not fit",
                    raw.overset_chars.unwrap_or_default()
                ));
            }
        }
        if let Some(extra) = returned_stories.keys().next() {
            return Err(IrieBookError::DesignCraftCommand(format!(
                "story.get returned unexpected story {extra}"
            )));
        }
        let overset_stories = if inspection.story_ids.is_empty() {
            merged.overset_stories
        } else {
            overset_details.len() as u32
        };
        let missing_images = resolved_missing_images(merged.missing_images);
        if !missing_images.is_empty() {
            return Err(IrieBookError::DesignCraftMerge(format!(
                "merged artwork is missing: {}",
                missing_images
                    .iter()
                    .map(MissingMergeImage::label)
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
        let exported: RawPdfExport = from_value(
            results.last().ok_or_else(|| {
                IrieBookError::DesignCraftCommand("file.exportPdf returned no result".to_string())
            })?,
            "file.exportPdf",
        )?;
        let validation = self.validate_pdf(output)?;
        Ok(DesignCraftWrapRender {
            path: output.to_path_buf(),
            pages: exported.pages,
            overset_stories,
            overset_details,
            warnings: exported
                .warnings
                .into_iter()
                .map(DesignCraftWrapWarning::classify)
                .collect(),
            validation,
            staging_warnings,
        })
    }
}

fn append_story_and_export(
    commands: &mut Vec<String>,
    inspection: &DesignCraftInspection,
    merge: &CoverMergeFields,
    output: &Path,
) {
    for story in &inspection.story_ids {
        commands.push(format!("story.get={}", json!({"story": story})));
    }
    commands.push(format!(
        "file.exportPdf={}",
        json!({
            "path": output.to_string_lossy(),
            "pages": [1],
            "bleed": true,
            "standard": WrapPdfStandard::CURRENT.cli_token(),
            "title": merge.title,
            "author": merge.author
        })
    ));
}

fn from_value<T: serde::de::DeserializeOwned>(
    value: &Value,
    command: &str,
) -> Result<T, IrieBookError> {
    serde_json::from_value(value.clone()).map_err(|error| {
        IrieBookError::DesignCraftCommand(format!("{command} response is not usable: {error}"))
    })
}

fn png_dimensions(path: &Path) -> Result<(u32, u32), IrieBookError> {
    let bytes = std::fs::read(path).map_err(|source| IrieBookError::FileRead {
        path: path.display().to_string(),
        source,
    })?;
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
        return Err(IrieBookError::DesignCraftCommand(format!(
            "{} is not a valid PNG export",
            path.display()
        )));
    }
    Ok((
        u32::from_be_bytes(bytes[16..20].try_into().expect("four bytes")),
        u32::from_be_bytes(bytes[20..24].try_into().expect("four bytes")),
    ))
}

fn parse_command_results(stdout: &str, expected: usize) -> Result<Vec<Value>, String> {
    let lines: Vec<&str> = stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if lines.is_empty() {
        return Err("empty stdout".to_string());
    }
    if lines.len() == 1 {
        let value: Value = serde_json::from_str(lines[0]).map_err(|error| error.to_string())?;
        if let Value::Array(items) = &value
            && items.len() == expected
        {
            return Ok(items.clone());
        }
        return Ok(vec![value]);
    }
    lines
        .into_iter()
        .map(|line| serde_json::from_str(line).map_err(|error| error.to_string()))
        .collect()
}

fn collect_panels(
    items: &[RawItem],
    inherited: Option<PanelRole>,
    output: &mut Vec<TemplatePanelFact>,
) {
    for item in items {
        let own_role = item
            .name
            .as_deref()
            .and_then(panel_role_from_name)
            .or(inherited);
        let name = item
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty());
        let unnamed_spine_text = name.is_none()
            && own_role == Some(PanelRole::Spine)
            && !is_group_kind(&item.kind)
            && is_text_frame_kind(&item.kind);
        if let Some(name) = name {
            output.push(TemplatePanelFact {
                id: item.id,
                name: name.to_string(),
                kind: item.kind.clone(),
                is_group: is_group_kind(&item.kind),
                is_authored: true,
                bounds_pt: item.bounds,
                role: own_role,
            });
        } else if unnamed_spine_text {
            output.push(TemplatePanelFact {
                id: item.id,
                name: match item.id {
                    Some(id) => format!("unnamed text frame #{id}"),
                    None => "unnamed text frame".to_string(),
                },
                kind: item.kind.clone(),
                is_group: false,
                is_authored: false,
                bounds_pt: item.bounds,
                role: own_role,
            });
        }
        collect_panels(&item.items, own_role, output);
        let nested = nested_items(item);
        collect_panels(&nested, own_role, output);
    }
}

/// Children may arrive under `children` (older inspect shape) or under a
/// group's `content.items` (the authored archive shape). Prefer `children`
/// when present so the same object is never collected twice.
fn nested_items(item: &RawItem) -> Vec<RawItem> {
    if !item.children.is_empty() {
        return item.children.clone();
    }
    item.content
        .as_ref()
        .and_then(|content| content.get("items"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| serde_json::from_value(item.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}

fn is_text_frame_kind(kind: &str) -> bool {
    let kind = kind.trim();
    kind.eq_ignore_ascii_case("<text frame>") || kind.eq_ignore_ascii_case("text frame")
}

fn is_group_kind(kind: &str) -> bool {
    let kind = kind.trim();
    kind.eq_ignore_ascii_case("<group>") || kind.eq_ignore_ascii_case("group")
}

fn collect_story_ids(items: &[RawItem], output: &mut Vec<u64>) {
    for item in items {
        if let Some(story) = item.story
            && !output.contains(&story)
        {
            output.push(story);
        }
        collect_story_ids(&item.items, output);
        let nested = nested_items(item);
        collect_story_ids(&nested, output);
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawInspect {
    page_count: u32,
    settings: RawSettings,
    spreads: Vec<RawSpread>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawSettings {
    facing_pages: bool,
    page_width: f64,
    page_height: f64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawSpread {
    items: Vec<RawItem>,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default)]
struct RawItem {
    id: Option<u64>,
    name: Option<String>,
    kind: String,
    bounds: Option<[f64; 4]>,
    story: Option<u64>,
    items: Vec<RawItem>,
    children: Vec<RawItem>,
    /// Group content; `items` is the authored archive shape.
    content: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawGuide {
    orientation: String,
    position: f64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawField {
    name: String,
    kind: String,
    uses: u32,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawFont {
    family: String,
    style: String,
    missing: bool,
    style_missing: bool,
    restricted_licence: bool,
    bitmap_only: bool,
    source: Option<String>,
    match_status: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawLink {
    asset: u64,
    name: String,
    path: Option<String>,
    storage: Option<String>,
    status: Option<String>,
    refused: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawSaveCopy {
    warnings: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawPdfExport {
    pages: u32,
    warnings: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawPdfExportValidation {
    standard: String,
    valid: bool,
    issues: Vec<String>,
    warnings: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawStory {
    id: u64,
    overset: Option<u64>,
    overset_chars: Option<u64>,
}

fn resolved_missing_images(entries: Vec<MissingMergeImage>) -> Vec<MissingMergeImage> {
    entries
        .into_iter()
        .filter(|entry| !entry.path.is_empty())
        .collect()
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawMergeResult {
    records: u32,
    pages: u32,
    missing_images: Vec<MissingMergeImage>,
    overset_stories: u32,
    warnings: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawPreflight {
    errors: u32,
    warnings: u32,
    issues: Vec<RawPreflightIssue>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RawPreflightIssue {
    severity: String,
    kind: String,
    message: String,
    item: Option<u64>,
    page: Option<u32>,
}

#[cfg(test)]
#[path = "designcraft_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "designcraft_formatting_tests.rs"]
mod formatting_tests;

#[cfg(test)]
#[path = "designcraft_wrap_results_tests.rs"]
mod wrap_results_tests;
