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
use crate::utilities::error::IrieBookError;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[path = "designcraft_archive.rs"]
mod archive;

pub use archive::{
    DESIGNCRAFT_FORMAT_VERSION, DESIGNCRAFT_MIMETYPE, DesignCraftArchive, DesignCraftVersion,
    MINIMUM_SUPPORTED_MAJOR, MINIMUM_SUPPORTED_MINOR, validate_template_archive,
};

pub const DEFAULT_EXECUTABLE: &str = "designcraft-cli";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesignCraftRegion {
    Back,
    Front,
    Spine,
    Background,
}

impl DesignCraftRegion {
    pub fn name(self) -> &'static str {
        match self {
            Self::Back => "back",
            Self::Front => "front",
            Self::Spine => "spine",
            Self::Background => "background",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DesignCraftNamedItem {
    pub name: String,
    pub kind: String,
    pub bounds_pt: Option<[f64; 4]>,
    pub region: Option<DesignCraftRegion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignCraftDataField {
    pub name: String,
    pub kind: String,
    pub uses: u32,
}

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
    pub named_items: Vec<DesignCraftNamedItem>,
    pub data_fields: Vec<DesignCraftDataField>,
    pub fonts: Vec<DesignCraftFontStatus>,
    pub links: Vec<DesignCraftLinkStatus>,
}

/// Edition metadata passed to the template's native merge fields.
///
/// Optional fields are serialized as explicit empty strings so a template's
/// placeholders are removed rather than left showing their authored sample text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DesignCraftMergeData {
    pub title: String,
    pub series: Option<String>,
    pub volume: Option<String>,
    pub author: String,
    pub blurb: Option<String>,
}

impl DesignCraftMergeData {
    pub fn new(title: impl Into<String>, author: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            series: None,
            volume: None,
            author: author.into(),
            blurb: None,
        }
    }

    pub fn with_series(mut self, series: impl Into<String>) -> Self {
        self.series = Some(series.into());
        self
    }

    pub fn with_volume(mut self, volume: impl Into<String>) -> Self {
        self.volume = Some(volume.into());
        self
    }

    pub fn with_blurb(mut self, blurb: impl Into<String>) -> Self {
        self.blurb = Some(blurb.into());
        self
    }

    fn validate(&self) -> Result<(), IrieBookError> {
        if self.title.trim().is_empty() {
            return Err(IrieBookError::DesignCraftMerge(
                "the merge record needs a non-empty Title".to_string(),
            ));
        }
        if self.author.trim().is_empty() {
            return Err(IrieBookError::DesignCraftMerge(
                "the merge record needs a non-empty Author".to_string(),
            ));
        }
        Ok(())
    }

    fn payload(&self) -> Value {
        json!({
            "rows": [{
                "Title": self.title,
                "Series": self.series.clone().unwrap_or_default(),
                "Volume": self.volume.clone().unwrap_or_default(),
                "Author": self.author,
                "Blurb": self.blurb.clone().unwrap_or_default(),
            }]
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DesignCraftMergeSummary {
    pub records: u32,
    pub pages: u32,
    pub missing_images: Vec<String>,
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

impl DesignCraftInspection {
    pub fn missing_regions(&self) -> Vec<&'static str> {
        [
            DesignCraftRegion::Back,
            DesignCraftRegion::Front,
            DesignCraftRegion::Spine,
            DesignCraftRegion::Background,
        ]
        .into_iter()
        .filter(|region| {
            !self
                .named_items
                .iter()
                .any(|item| item.region == Some(*region))
        })
        .map(DesignCraftRegion::name)
        .collect()
    }

    pub fn missing_required_fields(&self) -> Vec<&'static str> {
        ["Title", "Author"]
            .into_iter()
            .filter(|required| {
                !self
                    .data_fields
                    .iter()
                    .any(|field| field.name.eq_ignore_ascii_case(required))
            })
            .collect()
    }

    /// Named items in one template region, with their raw page bounds in points.
    /// Geometry conversion belongs to the print engine, not this resource adapter.
    pub fn region_items(&self, region: DesignCraftRegion) -> Vec<&DesignCraftNamedItem> {
        self.named_items
            .iter()
            .filter(|item| item.region == Some(region))
            .collect()
    }

    pub fn resource_issues(&self) -> Vec<DesignCraftResourceIssue> {
        let mut issues = Vec::new();
        if self.page_count != 1 {
            issues.push(DesignCraftResourceIssue::error(
                DesignCraftResourceIssueKind::PageCount,
                format!(
                    "Template must contain exactly one wrap page; found {}",
                    self.page_count
                ),
            ));
        }
        if self.facing_pages {
            issues.push(DesignCraftResourceIssue::error(
                DesignCraftResourceIssueKind::FacingPages,
                "Template is a facing-page document; a paperback wrap needs one non-facing page"
                    .to_string(),
            ));
        }
        if self.fold_guides_x_pt.len() != 2 {
            issues.push(DesignCraftResourceIssue::error(
                DesignCraftResourceIssueKind::FoldGuides,
                format!(
                    "Template needs exactly two vertical fold guides; found {}",
                    self.fold_guides_x_pt.len()
                ),
            ));
        } else if self.fold_guides_x_pt[0] >= self.fold_guides_x_pt[1] {
            issues.push(DesignCraftResourceIssue::error(
                DesignCraftResourceIssueKind::FoldGuides,
                "Template fold guides must be ordered left to right".to_string(),
            ));
        }

        for region in self.missing_regions() {
            issues.push(DesignCraftResourceIssue::error(
                DesignCraftResourceIssueKind::MissingRegion,
                format!("Template is missing the named region or group \"{region}\""),
            ));
        }
        for field in self.missing_required_fields() {
            issues.push(DesignCraftResourceIssue::error(
                DesignCraftResourceIssueKind::MissingDataField,
                format!("Template is missing the data-merge field \"{field}\""),
            ));
        }
        for required in ["Title", "Author"] {
            if let Some(field) = self
                .data_fields
                .iter()
                .find(|field| field.name.eq_ignore_ascii_case(required))
                .filter(|field| field.uses < 2)
            {
                issues.push(DesignCraftResourceIssue::error(
                    DesignCraftResourceIssueKind::FieldPlacement,
                    format!(
                        "Template field \"{required}\" is used {} time(s); bind it on both the front and the spine",
                        field.uses
                    ),
                ));
            }
        }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesignCraftResourceSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesignCraftResourceIssueKind {
    PageCount,
    FacingPages,
    FoldGuides,
    MissingRegion,
    MissingDataField,
    FieldPlacement,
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
        merge: &DesignCraftMergeData,
        scale: u32,
    ) -> Result<DesignCraftPngRender, IrieBookError>;
}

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

    fn ensure_supported(&self) -> Result<DesignCraftVersion, IrieBookError> {
        let version = self.executable_version()?;
        if !version.is_supported() {
            return Err(IrieBookError::DesignCraftUnavailable(format!(
                "DesignCraft {version} is too old; {MINIMUM_SUPPORTED_MAJOR}.{MINIMUM_SUPPORTED_MINOR}.0 or newer is required"
            )));
        }
        Ok(version)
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

    fn run_invocation(
        &self,
        template: &Path,
        commands: &[&str],
        export: Option<(u32, &Path)>,
    ) -> Result<Vec<Value>, IrieBookError> {
        let mut invocation = Command::new(&self.executable);
        command::remove_appimage_environment(&mut invocation);
        invocation
            .arg("run")
            .arg("--in")
            .arg(template)
            .stdin(Stdio::null());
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

        let mut named_items = Vec::new();
        for spread in &document.spreads {
            collect_named_items(&spread.items, None, &mut named_items);
        }

        Ok(DesignCraftInspection {
            archive,
            version,
            page_count: document.page_count,
            facing_pages: document.settings.facing_pages,
            page_width_pt: document.settings.page_width,
            page_height_pt: document.settings.page_height,
            fold_guides_x_pt,
            named_items,
            data_fields: fields
                .into_iter()
                .map(|field| DesignCraftDataField {
                    name: field.name,
                    kind: field.kind,
                    uses: field.uses,
                })
                .collect(),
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
        merge: &DesignCraftMergeData,
        scale: u32,
    ) -> Result<DesignCraftPngRender, IrieBookError> {
        merge.validate()?;
        if scale == 0 {
            return Err(IrieBookError::DesignCraftMerge(
                "render scale must be greater than zero".to_string(),
            ));
        }
        validate_template_archive(template)?;
        self.ensure_supported()?;

        // Stage a self-contained copy. data.source.remove strips the authoring CSV
        // link while preserving placeholders; embedLinks makes the copy independent
        // of machine-specific artwork paths. The master is never saved.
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

        let merge_command = format!(
            "data.merge={}",
            serde_json::to_string(&merge.payload()).map_err(|error| {
                IrieBookError::DesignCraftMerge(format!("could not serialize merge data: {error}"))
            })?
        );
        let merge_results =
            self.run_commands_with_export(&staged, &[&merge_command], scale, output)?;
        let raw: RawMergeResult = from_value(
            merge_results.last().ok_or_else(|| {
                IrieBookError::DesignCraftCommand("data.merge returned no result".to_string())
            })?,
            "data.merge",
        )?;
        if !raw.missing_images.is_empty() {
            return Err(IrieBookError::DesignCraftMerge(format!(
                "merged artwork is missing: {}",
                raw.missing_images.join(", ")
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
                missing_images: raw.missing_images,
                overset_stories: raw.overset_stories,
                warnings: raw.warnings,
            },
            staging_warnings: saved.warnings,
        })
    }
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

fn collect_named_items(
    items: &[RawItem],
    inherited: Option<DesignCraftRegion>,
    output: &mut Vec<DesignCraftNamedItem>,
) {
    for item in items {
        let own_region = item
            .name
            .as_deref()
            .and_then(region_from_name)
            .or(inherited);
        if let Some(name) = item
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            output.push(DesignCraftNamedItem {
                name: name.to_string(),
                kind: item.kind.clone(),
                bounds_pt: item.bounds,
                region: own_region,
            });
        }
        collect_named_items(&item.items, own_region, output);
        collect_named_items(&item.children, own_region, output);
    }
}

fn region_from_name(name: &str) -> Option<DesignCraftRegion> {
    let normalized = name.trim().to_ascii_lowercase();
    if normalized == "spine" || normalized.starts_with("spine ") {
        Some(DesignCraftRegion::Spine)
    } else if normalized == "front" || normalized.starts_with("front ") {
        Some(DesignCraftRegion::Front)
    } else if normalized == "back" || normalized.starts_with("back ") {
        Some(DesignCraftRegion::Back)
    } else if normalized == "background"
        || normalized == "full-bleed background"
        || normalized == "full bleed background"
    {
        Some(DesignCraftRegion::Background)
    } else {
        None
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

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawItem {
    name: Option<String>,
    kind: String,
    bounds: Option<[f64; 4]>,
    items: Vec<RawItem>,
    children: Vec<RawItem>,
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
struct RawMergeResult {
    records: u32,
    pages: u32,
    missing_images: Vec<String>,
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
