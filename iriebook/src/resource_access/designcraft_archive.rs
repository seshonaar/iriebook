//! DesignCraft archive envelope and version checks.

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
