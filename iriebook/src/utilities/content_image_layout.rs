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
pub const CONTENT_IMAGE_FULL_PAGE_CLASS: &str = "full-page";
pub const CONTENT_IMAGE_FULL_PAGE_FIT_CLASS: &str = "full-page-fit";
pub const CONTENT_IMAGE_PRINTABLE_AREA_CLASS: &str = "printable-area";
pub const CONTENT_IMAGE_PAGE_CLASS: &str = "content-image-page";
pub const CONTENT_IMAGE_SLOT_MARKER_PREFIX: &str = "IRIE_CONTENT_IMAGE_SLOT:";

static DIMENSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?P<number>(?:\d+(?:\.\d+)?|\.\d+))(?P<unit>%|in|cm|mm|pt|px|em|rem)$")
        .expect("the content image dimension regex is valid")
});

/// Placement anchor for a `.page-break` image block inside the printable PDF page area.
///
/// The nine positions form a 3x3 grid. [`ContentImageAnchor::Center`] is the default
/// and is omitted from the sparse manifest and directive attributes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "kebab-case")]
pub enum ContentImageAnchor {
    TopLeft,
    TopCenter,
    TopRight,
    MiddleLeft,
    #[default]
    Center,
    MiddleRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl ContentImageAnchor {
    /// Canonical kebab-case vocabulary shared by the manifest, directive, and PDF filter.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::TopCenter => "top-center",
            Self::TopRight => "top-right",
            Self::MiddleLeft => "middle-left",
            Self::Center => "center",
            Self::MiddleRight => "middle-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomCenter => "bottom-center",
            Self::BottomRight => "bottom-right",
        }
    }
}

/// PDF layout container for a `.page-break` image.
///
/// `full-page` is the default and renders the image alone across the physical
/// paper sheet with no margins, running headers, footers, printed page number,
/// or caption. `printable-area` keeps the image inside the book's printable text
/// area.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "kebab-case")]
pub enum ContentImagePageContainer {
    PrintableArea,
    #[default]
    FullPage,
}

impl ContentImagePageContainer {
    /// Canonical kebab-case vocabulary shared by the manifest, directive, and PDF filter.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PrintableArea => "printable-area",
            Self::FullPage => "full-page",
        }
    }
}

/// How a full-physical-page image occupies the paper when no explicit dimensions apply.
///
/// `crop` scales to cover the whole sheet and clips overflow; `fit` scales to
/// contain the whole image with clean paper bands. Crop is the default and is
/// omitted from the sparse manifest and directive.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "kebab-case")]
pub enum ContentImagePageFill {
    #[default]
    Crop,
    Fit,
}

impl ContentImagePageFill {
    /// Canonical kebab-case vocabulary shared by the manifest, directive, and PDF filter.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Crop => "crop",
            Self::Fit => "fit",
        }
    }
}

/// Publisher-owned page slot for a `.page-break` image that is inserted without a
/// manuscript directive.
///
/// `after-dedication` places the image on the page immediately after the dedication.
/// `before-chapter` selects a chapter by its 1-based position in the published chapter
/// list (including unnumbered openings such as Prologue) and keeps a title snapshot so
/// stale selections fail publication instead of silently moving.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "slot", rename_all = "kebab-case")]
pub enum ContentImagePlacement {
    AfterDedication,
    BeforeChapter { chapter: u32, title: String },
}

impl<'de> Deserialize<'de> for ContentImagePlacement {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct PlacementMap {
            slot: String,
            #[serde(default)]
            chapter: Option<u32>,
            #[serde(default)]
            title: Option<String>,
        }

        let map = PlacementMap::deserialize(deserializer)?;
        match map.slot.as_str() {
            "after-dedication" => {
                if map.chapter.is_some() || map.title.is_some() {
                    return Err(serde::de::Error::custom(
                        "placement slot 'after-dedication' does not accept chapter or title fields",
                    ));
                }
                Ok(Self::AfterDedication)
            }
            "before-chapter" => {
                let chapter = map
                    .chapter
                    .ok_or_else(|| serde::de::Error::missing_field("chapter"))?;
                let title = map
                    .title
                    .ok_or_else(|| serde::de::Error::missing_field("title"))?;
                Ok(Self::BeforeChapter { chapter, title })
            }
            other => Err(serde::de::Error::unknown_variant(
                other,
                &["after-dedication", "before-chapter"],
            )),
        }
    }
}

impl ContentImagePlacement {
    /// Whether two placements target the same reserved page slot.
    ///
    /// Slot identity is the semantic destination (after dedication, or the chapter
    /// position), independent of a stale title snapshot.
    pub fn occupies_same_slot(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::AfterDedication, Self::AfterDedication) => true,
            (
                Self::BeforeChapter { chapter: left, .. },
                Self::BeforeChapter { chapter: right, .. },
            ) => left == right,
            _ => false,
        }
    }
}

/// Explicit layout choices for one image directive.
///
/// Blank optional fields are absent after normalization. The settings are
/// sparse: an entry with no description, dimensions, or page break is omitted
/// from the book manifest. An anchor is stored only with a printable-area page
/// break and is omitted for the default center anchor. Full-physical-page layout
/// is the default container, requires a page break when selected explicitly,
/// and always centers the image; its fill choice is stored only when it differs
/// from the default crop.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ContentImageLayoutSettings {
    pub description: Option<String>,
    pub width: Option<String>,
    pub height: Option<String>,
    pub anchor: Option<ContentImageAnchor>,
    pub page_break: bool,
    pub page_container: ContentImagePageContainer,
    pub page_fill: Option<ContentImagePageFill>,
    pub placement: Option<ContentImagePlacement>,
}

impl ContentImageLayoutSettings {
    /// Validate and normalize user choices.
    ///
    /// Descriptions are trimmed and may not contain `]` or control characters
    /// because the directive grammar closes on `]`. Dimensions are positive
    /// lengths with a supported unit and are normalized to lowercase units.
    /// Blank values become absent fields. Printable area requires a page break
    /// and accepts the anchor grid. The default full physical page rejects a
    /// non-center anchor and keeps only the non-default fit fill choice. An
    /// anchor is cleared without a page break; a page fill choice requires full
    /// physical page with a page break.
    pub fn normalized(&self) -> Result<Self, IrieBookError> {
        if !self.page_break && self.page_container == ContentImagePageContainer::PrintableArea {
            return Err(IrieBookError::ContentImage(
                "Content image page container can only be set when page break is selected"
                    .to_string(),
            ));
        }
        if self.page_fill.is_some()
            && (!self.page_break || self.page_container != ContentImagePageContainer::FullPage)
        {
            return Err(IrieBookError::ContentImage(
                "Content image page fill can only be set with full physical page layout"
                    .to_string(),
            ));
        }
        let description = normalize_description(self.description.as_deref())?;
        let width = normalize_dimension(self.width.as_deref(), "width")?;
        let height = normalize_dimension(self.height.as_deref(), "height")?;
        let anchor = normalize_anchor(self.anchor, self.page_break, self.page_container)?;
        let page_fill = match self.page_fill {
            Some(ContentImagePageFill::Fit) => Some(ContentImagePageFill::Fit),
            Some(ContentImagePageFill::Crop) | None => None,
        };
        let placement = normalize_placement(self.placement.clone(), self.page_break)?;
        Ok(Self {
            description,
            width,
            height,
            anchor,
            page_break: self.page_break,
            page_container: self.page_container,
            page_fill,
            placement,
        })
    }

    /// Whether this entry carries no explicit layout choice.
    pub fn is_empty(&self) -> bool {
        self.description.is_none()
            && self.width.is_none()
            && self.height.is_none()
            && self.anchor.is_none()
            && !self.page_break
            && self.page_container == ContentImagePageContainer::FullPage
            && self.page_fill.is_none()
            && self.placement.is_none()
    }
}

fn normalize_anchor(
    anchor: Option<ContentImageAnchor>,
    page_break: bool,
    page_container: ContentImagePageContainer,
) -> Result<Option<ContentImageAnchor>, IrieBookError> {
    match (anchor, page_break) {
        (None | Some(ContentImageAnchor::Center), _) => Ok(None),
        (Some(_), false) => Err(IrieBookError::ContentImage(
            "Content image anchor can only be set when page break is selected".to_string(),
        )),
        (Some(_), true) if page_container == ContentImagePageContainer::FullPage => {
            Err(IrieBookError::ContentImage(
                "Content image anchor cannot be set with full physical page layout".to_string(),
            ))
        }
        (Some(anchor), true) => Ok(Some(anchor)),
    }
}

fn normalize_placement(
    placement: Option<ContentImagePlacement>,
    page_break: bool,
) -> Result<Option<ContentImagePlacement>, IrieBookError> {
    let Some(placement) = placement else {
        return Ok(None);
    };
    if !page_break {
        return Err(IrieBookError::ContentImage(
            "Content image page placement can only be set when page break is selected".to_string(),
        ));
    }
    match placement {
        ContentImagePlacement::AfterDedication => Ok(Some(ContentImagePlacement::AfterDedication)),
        ContentImagePlacement::BeforeChapter { chapter, title } => {
            if chapter == 0 {
                return Err(IrieBookError::ContentImage(
                    "Content image page placement chapter must be at least 1".to_string(),
                ));
            }
            let title = title.trim();
            if title.is_empty() || title.chars().any(char::is_control) {
                return Err(IrieBookError::ContentImage(
                    "Content image page placement chapter title cannot be empty or contain line breaks and control characters"
                        .to_string(),
                ));
            }
            Ok(Some(ContentImagePlacement::BeforeChapter {
                chapter,
                title: title.to_string(),
            }))
        }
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    anchor: Option<ContentImageAnchor>,
    #[serde(default, skip_serializing_if = "is_false")]
    page_break: bool,
    #[serde(default, skip_serializing_if = "is_full_page_container")]
    page_container: ContentImagePageContainer,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    page_fill: Option<ContentImagePageFill>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    placement: Option<ContentImagePlacement>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_full_page_container(value: &ContentImagePageContainer) -> bool {
    *value == ContentImagePageContainer::FullPage
}

impl ManifestEntry {
    fn from_settings(settings: &ContentImageLayoutSettings) -> Self {
        Self {
            description: settings.description.clone(),
            width: settings.width.clone(),
            height: settings.height.clone(),
            anchor: settings.anchor,
            page_break: settings.page_break,
            page_container: settings.page_container,
            page_fill: settings.page_fill,
            placement: settings.placement.clone(),
        }
    }

    fn into_settings(self) -> ContentImageLayoutSettings {
        ContentImageLayoutSettings {
            description: self.description,
            width: self.width,
            height: self.height,
            anchor: self.anchor,
            page_break: self.page_break,
            page_container: self.page_container,
            page_fill: self.page_fill,
            placement: self.placement,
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
