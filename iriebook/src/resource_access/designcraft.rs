//! DesignCraft resource adapter.
//!
//! The workflow talks to this port, never to the executable directly. Inspection is
//! read-only: it opens the template in the CLI process, asks for document geometry,
//! guides, merge fields, fonts, links, and preflight, and returns one report. The
//! template archive is validated before the CLI runs so a corrupt or non-DesignCraft
//! file fails with an actionable message instead of a renderer error.

use crate::resource_access::command;
use crate::utilities::error::IrieBookError;
use serde::Deserialize;
use serde_json::Value;
use std::fmt;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use zip::ZipArchive;

pub const DESIGNCRAFT_MIMETYPE: &str = "application/vnd.designcraft+zip";
pub const DESIGNCRAFT_FORMAT_VERSION: u64 = 2;
pub const MINIMUM_SUPPORTED_MAJOR: u32 = 0;
pub const MINIMUM_SUPPORTED_MINOR: u32 = 22;
pub const DEFAULT_EXECUTABLE: &str = "designcraft-cli";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DesignCraftVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl DesignCraftVersion {
    pub fn parse(raw: &str) -> Option<Self> {
        let token = raw.split_whitespace().last()?.trim_start_matches('v');
        let core = token.split(['-', '+']).next()?;
        let mut parts = core.split('.');
        Some(Self {
            major: parts.next()?.parse().ok()?,
            minor: parts.next()?.parse().ok()?,
            patch: parts.next()?.parse().ok()?,
        })
    }

    pub fn is_supported(&self) -> bool {
        self.major > MINIMUM_SUPPORTED_MAJOR
            || (self.major == MINIMUM_SUPPORTED_MAJOR && self.minor >= MINIMUM_SUPPORTED_MINOR)
    }
}

impl fmt::Display for DesignCraftVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignCraftArchive {
    pub format_version: u64,
    pub generator: Option<String>,
}

/// Read the archive envelope without launching DesignCraft.
pub fn validate_template_archive(path: &Path) -> Result<DesignCraftArchive, IrieBookError> {
    if !path.is_file() {
        return Err(IrieBookError::DesignCraftTemplate(format!(
            "template not found: {}",
            path.display()
        )));
    }
    let file = File::open(path).map_err(|source| IrieBookError::FileRead {
        path: path.display().to_string(),
        source,
    })?;
    let mut archive = ZipArchive::new(file).map_err(|error| {
        IrieBookError::DesignCraftTemplate(format!(
            "{} is not a readable DesignCraft archive: {error}",
            path.display()
        ))
    })?;

    let mimetype = read_zip_text(&mut archive, "mimetype", path)?;
    if mimetype.trim() != DESIGNCRAFT_MIMETYPE {
        return Err(IrieBookError::DesignCraftTemplate(format!(
            "{} has mimetype {:?}; expected {DESIGNCRAFT_MIMETYPE}",
            path.display(),
            mimetype.trim()
        )));
    }

    let meta = read_zip_json(&mut archive, "meta.json", path)?;
    let format = meta
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if format != "designcraft" {
        return Err(IrieBookError::DesignCraftTemplate(format!(
            "{} meta.json format is {format:?}; expected \"designcraft\"",
            path.display()
        )));
    }
    let format_version = meta.get("version").and_then(Value::as_u64).ok_or_else(|| {
        IrieBookError::DesignCraftTemplate(format!(
            "{} meta.json has no numeric format version",
            path.display()
        ))
    })?;
    if format_version != DESIGNCRAFT_FORMAT_VERSION {
        return Err(IrieBookError::DesignCraftTemplate(format!(
            "{} uses DesignCraft format version {format_version}; this build supports {DESIGNCRAFT_FORMAT_VERSION}",
            path.display()
        )));
    }

    let document = read_zip_json(&mut archive, "document.json", path)?;
    if !document.is_object() {
        return Err(IrieBookError::DesignCraftTemplate(format!(
            "{} document.json is not an object",
            path.display()
        )));
    }

    Ok(DesignCraftArchive {
        format_version,
        generator: meta
            .get("generator")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

fn read_zip_text(
    archive: &mut ZipArchive<File>,
    entry: &str,
    path: &Path,
) -> Result<String, IrieBookError> {
    let mut file = archive.by_name(entry).map_err(|error| {
        IrieBookError::DesignCraftTemplate(format!(
            "{} is missing {entry}: {error}",
            path.display()
        ))
    })?;
    let mut text = String::new();
    file.read_to_string(&mut text).map_err(|error| {
        IrieBookError::DesignCraftTemplate(format!(
            "{} {entry} is not UTF-8: {error}",
            path.display()
        ))
    })?;
    Ok(text)
}

fn read_zip_json(
    archive: &mut ZipArchive<File>,
    entry: &str,
    path: &Path,
) -> Result<Value, IrieBookError> {
    let text = read_zip_text(archive, entry, path)?;
    serde_json::from_str(&text).map_err(|error| {
        IrieBookError::DesignCraftTemplate(format!(
            "{} {entry} is not valid JSON: {error}",
            path.display()
        ))
    })
}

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
    pub preflight: DesignCraftPreflight,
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
        for issue in &self.preflight.issues {
            let is_error = issue.severity.eq_ignore_ascii_case("error");
            let resource_issue = if is_error {
                DesignCraftResourceIssue::error(
                    DesignCraftResourceIssueKind::Preflight,
                    format!("DesignCraft preflight: {}", issue.message),
                )
            } else {
                DesignCraftResourceIssue::warning(
                    DesignCraftResourceIssueKind::Preflight,
                    format!("DesignCraft preflight: {}", issue.message),
                )
            };
            issues.push(resource_issue);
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
    Preflight,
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

/// The injected port. Consumers depend only on this trait.
pub trait DesignCraftAccess: Send + Sync {
    fn executable_version(&self) -> Result<DesignCraftVersion, IrieBookError>;
    fn inspect_template(&self, template: &Path) -> Result<DesignCraftInspection, IrieBookError>;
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

impl DesignCraftAccess for DesignCraftCli {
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
                "preflight.run",
            ],
        )?;
        if results.len() < 6 {
            return Err(IrieBookError::DesignCraftCommand(format!(
                "expected 6 inspection results, received {}",
                results.len()
            )));
        }

        let document: RawInspect = from_value(&results[0], "document.inspect")?;
        let guides: Vec<RawGuide> = from_value(&results[1], "guide.list")?;
        let fields: Vec<RawField> = from_value(&results[2], "data.fields")?;
        let fonts: Vec<RawFont> = from_value(&results[3], "font.list")?;
        let links: Vec<RawLink> = from_value(&results[4], "links.list")?;
        let preflight: RawPreflight = from_value(&results[5], "preflight.run")?;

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
            preflight: DesignCraftPreflight {
                errors: preflight.errors,
                warnings: preflight.warnings,
                issues: preflight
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
            },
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
