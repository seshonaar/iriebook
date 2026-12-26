//! Per-image directive layout settings stored in `content-images.yaml`.
//!
//! The manifest is sparse: only images with an explicit description, width,
//! height, or page-break choice have an entry. Core owns validation, the v1
//! YAML schema, and directive attribute vocabulary; presentation only renders
//! the structured fields and sends explicit choices back.

use crate::utilities::error::IrieBookError;
use regex::Regex;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;
use std::sync::LazyLock;

pub const CONTENT_IMAGES_MANIFEST_FILE: &str = "content-images.yaml";
pub const CONTENT_IMAGES_MANIFEST_VERSION: u32 = 1;
pub const CONTENT_IMAGE_PAGE_BREAK_CLASS: &str = "page-break";

static DIMENSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?P<number>(?:\d+(?:\.\d+)?|\.\d+))(?P<unit>%|in|cm|mm|pt|px|em|rem)$")
        .expect("the content image dimension regex is valid")
});

/// Explicit layout choices for one image directive.
///
/// Blank optional fields are absent after normalization. The settings are
/// sparse: an entry with no description, dimensions, or page break is omitted
/// from the book manifest.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ContentImageLayoutSettings {
    pub description: Option<String>,
    pub width: Option<String>,
    pub height: Option<String>,
    pub page_break: bool,
}

impl ContentImageLayoutSettings {
    /// Validate and normalize user choices.
    ///
    /// Descriptions are trimmed and may not contain `]` or control characters
    /// because the directive grammar closes on `]`. Dimensions are positive
    /// lengths with a supported unit and are normalized to lowercase units.
    /// Blank values become absent fields.
    pub fn normalized(&self) -> Result<Self, IrieBookError> {
        let description = normalize_description(self.description.as_deref())?;
        let width = normalize_dimension(self.width.as_deref(), "width")?;
        let height = normalize_dimension(self.height.as_deref(), "height")?;
        Ok(Self {
            description,
            width,
            height,
            page_break: self.page_break,
        })
    }

    /// Whether this entry carries no explicit layout choice.
    pub fn is_empty(&self) -> bool {
        self.description.is_none()
            && self.width.is_none()
            && self.height.is_none()
            && !self.page_break
    }
}

fn normalize_description(value: Option<&str>) -> Result<Option<String>, IrieBookError> {
    let Some(trimmed) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if trimmed.contains(']') || trimmed.chars().any(char::is_control) {
        return Err(IrieBookError::ContentImage(
            "Content image description cannot contain ']' or line breaks and control characters"
                .to_string(),
        ));
    }
    Ok(Some(trimmed.to_string()))
}

fn normalize_dimension(value: Option<&str>, field: &str) -> Result<Option<String>, IrieBookError> {
    let Some(trimmed) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let lowered = trimmed.to_ascii_lowercase();
    let Some(captures) = DIMENSION.captures(&lowered) else {
        return Err(IrieBookError::ContentImage(format!(
            "Invalid content image {field} '{trimmed}': expected a positive length such as 60% or 2in using %, in, cm, mm, pt, px, em, or rem"
        )));
    };
    let number_text = captures
        .name("number")
        .expect("dimension number is captured")
        .as_str();
    let number = number_text.parse::<f64>().map_err(|_| {
        IrieBookError::ContentImage(format!(
            "Invalid content image {field} '{trimmed}': expected a positive length such as 60% or 2in"
        ))
    })?;
    if !number.is_finite() || number <= 0.0 {
        return Err(IrieBookError::ContentImage(format!(
            "Invalid content image {field} '{trimmed}': length must be greater than zero"
        )));
    }
    let unit = captures
        .name("unit")
        .expect("dimension unit is captured")
        .as_str();
    Ok(Some(format!("{number_text}{unit}")))
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestDocument {
    version: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    images: BTreeMap<String, ManifestEntry>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    width: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    height: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    page_break: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl ManifestEntry {
    fn from_settings(settings: &ContentImageLayoutSettings) -> Self {
        Self {
            description: settings.description.clone(),
            width: settings.width.clone(),
            height: settings.height.clone(),
            page_break: settings.page_break,
        }
    }

    fn into_settings(self) -> ContentImageLayoutSettings {
        ContentImageLayoutSettings {
            description: self.description,
            width: self.width,
            height: self.height,
            page_break: self.page_break,
        }
    }
}

/// Parse a `content-images.yaml` document into normalized sparse layout entries.
///
/// Book-relative keys are checked by the resource adapter, which owns safe
/// `images/...` path resolution.
pub fn parse_content_image_layout_manifest(
    yaml: &str,
) -> Result<BTreeMap<String, ContentImageLayoutSettings>, String> {
    let document: ManifestDocument = serde_yaml::from_str(yaml)
        .map_err(|error| format!("{CONTENT_IMAGES_MANIFEST_FILE} is not valid YAML: {error}"))?;
    if document.version != CONTENT_IMAGES_MANIFEST_VERSION {
        return Err(format!(
            "{CONTENT_IMAGES_MANIFEST_FILE} must use version {CONTENT_IMAGES_MANIFEST_VERSION} (found {})",
            document.version
        ));
    }
    let mut entries = BTreeMap::new();
    for (relative_path, entry) in document.images {
        let normalized = entry.into_settings().normalized().map_err(|error| {
            format!("{CONTENT_IMAGES_MANIFEST_FILE} entry '{relative_path}': {error}")
        })?;
        if normalized.is_empty() {
            return Err(format!(
                "{CONTENT_IMAGES_MANIFEST_FILE} entry '{relative_path}' has no layout settings; omit empty entries"
            ));
        }
        entries.insert(relative_path, normalized);
    }
    Ok(entries)
}

/// Serialize normalized sparse layout entries as `content-images.yaml` v1.
///
/// The document is parsed again before returning so the saved file always uses
/// the same vocabulary the reader accepts.
pub fn format_content_image_layout_manifest(
    entries: &BTreeMap<String, ContentImageLayoutSettings>,
) -> Result<String, String> {
    let mut canonical = BTreeMap::new();
    let mut images = BTreeMap::new();
    for (relative_path, settings) in entries {
        let normalized = settings.normalized().map_err(|error| {
            format!("{CONTENT_IMAGES_MANIFEST_FILE} entry '{relative_path}': {error}")
        })?;
        if normalized.is_empty() {
            return Err(format!(
                "{CONTENT_IMAGES_MANIFEST_FILE} entry '{relative_path}' has no layout settings; omit empty entries"
            ));
        }
        images.insert(
            relative_path.clone(),
            ManifestEntry::from_settings(&normalized),
        );
        canonical.insert(relative_path.clone(), normalized);
    }
    let document = ManifestDocument {
        version: CONTENT_IMAGES_MANIFEST_VERSION,
        images,
    };
    let body = serde_yaml::to_string(&document)
        .map_err(|error| format!("{CONTENT_IMAGES_MANIFEST_FILE} could not be written: {error}"))?;
    let text = format!("# Content image layout settings for this book.\n{body}");
    let reparsed = parse_content_image_layout_manifest(&text)?;
    if reparsed != canonical {
        return Err(format!(
            "{CONTENT_IMAGES_MANIFEST_FILE} could not round-trip through YAML; remove unsupported characters from the layout settings"
        ));
    }
    Ok(text)
}

#[cfg(test)]
#[path = "content_image_layout_tests.rs"]
mod tests;
