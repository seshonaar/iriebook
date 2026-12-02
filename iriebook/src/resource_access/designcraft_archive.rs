//! DesignCraft archive envelope and version checks.

use crate::utilities::cover_template::{
    TemplatePlaceholderAnchor, TemplatePlaceholderFact, TemplatePlaceholderRole,
};
use crate::utilities::error::IrieBookError;
use serde_json::Value;
use std::fmt;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

pub const DESIGNCRAFT_MIMETYPE: &str = "application/vnd.designcraft+zip";
pub const DESIGNCRAFT_FORMAT_VERSION: u64 = 2;
pub const MINIMUM_SUPPORTED_MAJOR: u32 = 0;
pub const MINIMUM_SUPPORTED_MINOR: u32 = 22;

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

#[derive(Debug, Clone, PartialEq)]
pub struct DesignCraftArchive {
    pub format_version: u64,
    pub generator: Option<String>,
    pub placeholders: Vec<TemplatePlaceholderFact>,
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
        placeholders: document_placeholders(&document),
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

/// Data-merge placeholders, with the anchored item's bounds where the anchor is
/// an item. Reading `document.json` is the only way to see these: `data.fields`
/// lists the attached source's columns, not the placeholder bindings.
pub fn document_placeholders(document: &Value) -> Vec<TemplatePlaceholderFact> {
    let Some(placeholders) = document
        .get("dataMerge")
        .and_then(|merge| merge.get("placeholders"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    placeholders
        .iter()
        .filter_map(|placeholder| {
            let field = placeholder.get("field")?.as_str()?.to_string();
            let role = match placeholder.get("role")?.as_str()? {
                "text" => TemplatePlaceholderRole::Text,
                "image" => TemplatePlaceholderRole::Image,
                "qr" => TemplatePlaceholderRole::Qr,
                "hyperlink" => TemplatePlaceholderRole::Hyperlink,
                _ => return None,
            };
            let anchor = placeholder.get("anchor")?;
            let anchor = match anchor.get("kind")?.as_str()? {
                "item" => {
                    let id = anchor.get("id")?.as_u64()?;
                    TemplatePlaceholderAnchor::Item {
                        id,
                        bounds_pt: item_bounds(document, id),
                    }
                }
                "text" => TemplatePlaceholderAnchor::Text {
                    story: anchor.get("story")?.as_u64()?,
                    start: anchor.get("start")?.as_u64()? as usize,
                    end: anchor.get("end")?.as_u64()? as usize,
                },
                _ => return None,
            };
            Some(TemplatePlaceholderFact {
                field,
                role,
                anchor,
            })
        })
        .collect()
}

fn item_bounds(document: &Value, id: u64) -> Option<[f64; 4]> {
    fn search(items: &Value, id: u64) -> Option<[f64; 4]> {
        for item in items.as_array()? {
            if item.get("id").and_then(Value::as_u64) == Some(id) {
                return item_bounds_value(item);
            }
            let children = item
                .get("children")
                .or_else(|| item.get("content").and_then(|content| content.get("items")));
            if let Some(children) = children
                && let Some(found) = search(children, id)
            {
                return Some(found);
            }
        }
        None
    }
    for spread in document.get("spreads")?.as_array()? {
        if let Some(found) = spread.get("items").and_then(|items| search(items, id)) {
            return Some(found);
        }
    }
    None
}

fn item_bounds_value(item: &Value) -> Option<[f64; 4]> {
    if let Some(bounds) = item.get("bounds").and_then(Value::as_array) {
        let mut values = [0.0; 4];
        for (index, value) in bounds.iter().take(4).enumerate() {
            values[index] = value.as_f64()?;
        }
        return Some(values);
    }
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    let subpaths = item.get("path")?.get("subpaths")?.as_array()?;
    for subpath in subpaths {
        for anchor in subpath.get("anchors")?.as_array()? {
            let point = anchor.get("p")?.as_array()?;
            let x = point.first()?.as_f64()?;
            let y = point.get(1)?.as_f64()?;
            min[0] = min[0].min(x);
            min[1] = min[1].min(y);
            max[0] = max[0].max(x);
            max[1] = max[1].max(y);
        }
    }
    (min[0].is_finite() && min[1].is_finite()).then_some([min[0], min[1], max[0], max[1]])
}

#[cfg(test)]
#[path = "designcraft_archive_tests.rs"]
mod tests;
