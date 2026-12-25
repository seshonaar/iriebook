//! Book-local cover field configuration stored in `cover.yaml`.
//!
//! Standard cover bindings come from edition metadata and `blurb.md`, so their
//! default values are never duplicated in the file. `cover.yaml` stores only
//! standard overrides, custom variables, and explicit formatting deviations.
//! The parser and serializer share one vocabulary with inline cover spans.

use crate::utilities::cover_style::{CoverFieldStyle, TextTransform};
use crate::utilities::cover_template::{
    FRONT_ARTWORK_FIELD, ISBN_BARCODE_FIELD, WRAP_ARTWORK_FIELD,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;

pub const COVER_FIELDS_FILE: &str = "cover.yaml";

/// Standard bindings the cover panel lists and a design may merge.
pub const STANDARD_COVER_FIELDS: [&str; 6] =
    ["Title", "Series", "Volume", "SideVolume", "Author", "Blurb"];

/// Fields owned by artwork/barcode generation, never by `cover.yaml`.
const RESERVED_FIELDS: [&str; 3] = [FRONT_ARTWORK_FIELD, WRAP_ARTWORK_FIELD, ISBN_BARCODE_FIELD];

pub fn is_standard_cover_field(name: &str) -> bool {
    STANDARD_COVER_FIELDS.contains(&name)
}

/// Rich text is on by default only for the blurb.
pub fn default_markdown(name: &str) -> bool {
    name == "Blurb"
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CoverFieldEntry {
    /// `None` uses the standard field's metadata default. For a custom field,
    /// the effective value is the empty string.
    pub value: Option<String>,
    /// `None` keeps the field's default markdown mode.
    pub markdown: Option<bool>,
    pub style: CoverFieldStyle,
}

impl CoverFieldEntry {
    pub fn resolved_formatting(&self, name: &str) -> CoverFieldFormatting {
        let mut markdown = self.markdown.unwrap_or_else(|| default_markdown(name));
        let style = self.style.clone().normalized();
        if style.has_active_transform() {
            markdown = true;
        }
        CoverFieldFormatting { markdown, style }
    }
}

/// Effective formatting for one merge field. The same shape is persisted in
/// export snapshots so changing a toggle marks old previews/exports stale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverFieldFormatting {
    pub markdown: bool,
    #[serde(default, skip_serializing_if = "CoverFieldStyle::is_empty")]
    pub style: CoverFieldStyle,
}

impl CoverFieldFormatting {
    pub fn default_for(name: &str) -> Self {
        Self {
            markdown: default_markdown(name),
            style: CoverFieldStyle::default(),
        }
    }

    /// The effective rich-text mode. An active field style is only meaningful
    /// with markup enabled, matching the configuration invariant.
    pub fn uses_markdown(&self) -> bool {
        self.markdown || self.style.has_active_transform()
    }

    /// Collapse effective formatting into the editor's closed legal states.
    pub fn choice(&self) -> CoverFieldFormattingChoice {
        if !self.uses_markdown() {
            return CoverFieldFormattingChoice::Literal;
        }
        match self.style.text_transform {
            Some(TextTransform::Uppercase) => CoverFieldFormattingChoice::Uppercase,
            Some(TextTransform::Lowercase) => CoverFieldFormattingChoice::Lowercase,
            Some(TextTransform::Capitalize) => CoverFieldFormattingChoice::Capitalize,
            _ => CoverFieldFormattingChoice::Markdown,
        }
    }
}

/// Closed formatting choices the cover field editor can persist. An active
/// transform always enables markdown; contradictory combinations are absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CoverFieldFormattingChoice {
    Literal,
    Markdown,
    Uppercase,
    Lowercase,
    Capitalize,
}

/// Explicit toggle gestures. Core owns how they move between legal states:
/// enabling uppercase enables markdown; disabling markdown leaves literal;
/// disabling uppercase leaves markdown on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CoverFieldFormattingToggle {
    Markdown,
    Uppercase,
}

impl CoverFieldFormattingChoice {
    pub fn default_for(name: &str) -> Self {
        if default_markdown(name) {
            Self::Markdown
        } else {
            Self::Literal
        }
    }

    pub fn markdown(self) -> bool {
        !matches!(self, Self::Literal)
    }

    pub fn uppercase(self) -> bool {
        matches!(self, Self::Uppercase)
    }

    pub fn toggled(self, toggle: CoverFieldFormattingToggle) -> Self {
        match toggle {
            CoverFieldFormattingToggle::Markdown => {
                if self.markdown() {
                    Self::Literal
                } else {
                    Self::Markdown
                }
            }
            CoverFieldFormattingToggle::Uppercase => {
                if self.uppercase() {
                    Self::Markdown
                } else {
                    Self::Uppercase
                }
            }
        }
    }

    fn parts(self) -> (bool, Option<TextTransform>) {
        match self {
            Self::Literal => (false, None),
            Self::Markdown => (true, None),
            Self::Uppercase => (true, Some(TextTransform::Uppercase)),
            Self::Lowercase => (true, Some(TextTransform::Lowercase)),
            Self::Capitalize => (true, Some(TextTransform::Capitalize)),
        }
    }
}

/// One edited value plus its explicit formatting choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverFieldEdit {
    pub value: String,
    pub formatting: CoverFieldFormattingChoice,
}

fn apply_formatting_choice(
    name: &str,
    entry: &mut CoverFieldEntry,
    choice: CoverFieldFormattingChoice,
) {
    let (markdown, transform) = choice.parts();
    entry.markdown = (markdown != default_markdown(name)).then_some(markdown);
    entry.style.text_transform = transform;
    entry.style = entry.style.clone().normalized();
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CoverFieldConfig {
    fields: BTreeMap<String, CoverFieldEntry>,
}

impl CoverFieldConfig {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn fields(&self) -> impl Iterator<Item = (&str, &CoverFieldEntry)> {
        self.fields
            .iter()
            .map(|(name, entry)| (name.as_str(), entry))
    }

    pub fn get(&self, name: &str) -> Option<&CoverFieldEntry> {
        self.fields.get(name)
    }

    pub fn insert(
        &mut self,
        name: impl Into<String>,
        entry: CoverFieldEntry,
    ) -> Option<CoverFieldEntry> {
        self.fields.insert(name.into(), entry)
    }

    pub fn remove(&mut self, name: &str) -> Option<CoverFieldEntry> {
        self.fields.remove(name)
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    /// The saved override for a standard field. Blank values use the derived
    /// metadata default and are not overrides.
    pub fn standard_override(&self, name: &str) -> Option<&str> {
        self.fields
            .get(name)
            .and_then(|entry| entry.value.as_deref())
            .filter(|value| !value.trim().is_empty())
    }

    /// Non-standard entries in name order, including formatting-only entries
    /// so the editor can show and preserve them.
    pub fn custom_entries(&self) -> impl Iterator<Item = (&str, &CoverFieldEntry)> {
        self.fields
            .iter()
            .filter(|(name, _)| !is_standard_cover_field(name))
            .map(|(name, entry)| (name.as_str(), entry))
    }

    /// Values of non-standard variables in name order, for compatibility with
    /// the custom-only variable command.
    pub fn custom_values(&self) -> BTreeMap<String, String> {
        self.custom_entries()
            .filter_map(|(name, entry)| {
                entry
                    .value
                    .as_ref()
                    .map(|value| (name.to_owned(), value.clone()))
            })
            .collect()
    }

    /// Apply a complete set of editor values and explicit formatting choices.
    /// Standard entries keep only non-blank overrides; custom entries are
    /// replaced by `custom`. Other style properties on existing entries are
    /// preserved, and defaults are never persisted.
    pub fn with_editor_values(
        &self,
        standard: &BTreeMap<String, CoverFieldEdit>,
        custom: &BTreeMap<String, CoverFieldEdit>,
    ) -> Self {
        let mut next = CoverFieldConfig::new();
        for name in STANDARD_COVER_FIELDS {
            let Some(edit) = standard.get(name) else {
                continue;
            };
            let mut entry = self.fields.get(name).cloned().unwrap_or_default();
            entry.value = (!edit.value.trim().is_empty()).then(|| edit.value.clone());
            apply_formatting_choice(name, &mut entry, edit.formatting);
            if let Some(normalized) = normalized_entry(name, entry) {
                next.fields.insert(name.to_owned(), normalized);
            }
        }
        for (name, edit) in custom {
            let mut entry = self
                .fields
                .get(name)
                .filter(|_| !is_standard_cover_field(name))
                .cloned()
                .unwrap_or_default();
            entry.value = Some(edit.value.clone());
            apply_formatting_choice(name, &mut entry, edit.formatting);
            if let Some(normalized) = normalized_entry(name, entry) {
                next.fields.insert(name.clone(), normalized);
            }
        }
        next
    }

    /// Replace custom variables while preserving standard overrides, standard
    /// formatting, and the formatting of an edited custom variable.
    pub fn with_custom_values(&self, values: &BTreeMap<String, String>) -> Self {
        let mut next = CoverFieldConfig::new();
        for (name, entry) in &self.fields {
            if is_standard_cover_field(name) {
                next.fields.insert(name.clone(), entry.clone());
            }
        }
        for (name, value) in values {
            let existing = self
                .fields
                .get(name)
                .filter(|_| !is_standard_cover_field(name))
                .cloned()
                .unwrap_or_default();
            let mut entry = existing;
            entry.value = Some(value.clone());
            if let Some(normalized) = normalized_entry(name, entry) {
                next.fields.insert(name.clone(), normalized);
            }
        }
        next
    }

    pub fn resolved_formatting(&self, name: &str) -> CoverFieldFormatting {
        let default = CoverFieldFormatting::default_for(name);
        let Some(entry) = self.fields.get(name) else {
            return default;
        };
        entry.resolved_formatting(name)
    }

    /// Only formatting that differs from the field default, so snapshots stay
    /// sparse and changing a toggle always changes the digest.
    pub fn formatting_deviations(&self) -> BTreeMap<String, CoverFieldFormatting> {
        let mut deviations = BTreeMap::new();
        for (name, entry) in &self.fields {
            let effective = entry.resolved_formatting(name);
            if effective != CoverFieldFormatting::default_for(name) {
                deviations.insert(name.clone(), effective);
            }
        }
        deviations
    }
}

/// Validate one DesignCraft merge-field name supplied by a book.
///
/// The parser and the Cover tab editor share this so a name that can be read
/// cannot become unwritable, or the reverse. Standard names are valid here:
/// they are how a book overrides a metadata binding. Artwork and barcode slots
/// stay reserved for generation.
pub fn validate_cover_field_name(key: &str) -> Result<(), String> {
    if key.is_empty() || key.len() > 64 {
        return Err(format!(
            "{COVER_FIELDS_FILE} field names must be 1 to 64 characters"
        ));
    }
    if !key
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-'))
    {
        return Err(format!(
            "{COVER_FIELDS_FILE} field {key:?} may only use letters, digits, '_' and '-'"
        ));
    }
    if !key
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
    {
        return Err(format!(
            "{COVER_FIELDS_FILE} field {key:?} must start with a letter"
        ));
    }
    if RESERVED_FIELDS.contains(&key) {
        return Err(format!(
            "{COVER_FIELDS_FILE} field {key:?} is reserved for cover artwork generation"
        ));
    }
    Ok(())
}

/// Custom variable rows may not edit a standard binding; standard rows own
/// those names.
pub fn validate_custom_variable_name(key: &str) -> Result<(), String> {
    validate_cover_field_name(key)?;
    if is_standard_cover_field(key) {
        return Err(format!(
            "{COVER_FIELDS_FILE} field {key:?} is a standard cover variable and cannot be added as a custom variable"
        ));
    }
    Ok(())
}

/// Serialize the normalized sparse field configuration back to `cover.yaml`.
/// The generated document is parsed again before returning, so a saved file is
/// always one the render path can read.
pub fn format_cover_fields(config: &CoverFieldConfig) -> Result<String, String> {
    let mut canonical = CoverFieldConfig::new();
    let mut yaml = serde_yaml::Mapping::new();
    for (name, entry) in config.fields() {
        validate_cover_field_name(name)?;
        validate_entry(name, entry)?;
        let Some(entry) = normalized_entry(name, entry.clone()) else {
            continue;
        };
        let value = entry_to_yaml(&entry);
        yaml.insert(serde_yaml::Value::String(name.to_owned()), value);
        canonical.fields.insert(name.to_owned(), entry);
    }
    let body = serde_yaml::to_string(&serde_yaml::Value::Mapping(yaml))
        .map_err(|error| format!("{COVER_FIELDS_FILE} could not be written: {error}"))?;
    let text = format!("# Cover variables for this book.\n{body}");
    let reparsed = parse_cover_fields(&text)?;
    if !same_normalized(&reparsed, &canonical) {
        return Err(format!(
            "{COVER_FIELDS_FILE} could not round-trip through YAML; edit the value to remove unsupported characters"
        ));
    }
    Ok(text)
}

/// Parse the optional book-local `cover.yaml` bag. Values may be legacy
/// scalars or sparse mappings with `value`, `markdown`, and `style`.
pub fn parse_cover_fields(yaml: &str) -> Result<CoverFieldConfig, String> {
    let value: serde_yaml::Value = serde_yaml::from_str(yaml)
        .map_err(|error| format!("{COVER_FIELDS_FILE} is not valid YAML: {error}"))?;
    if value.is_null() {
        return Ok(CoverFieldConfig::new());
    }
    let mapping = value.as_mapping().ok_or_else(|| {
        format!("{COVER_FIELDS_FILE} must be a mapping of cover fields to values")
    })?;

    let mut config = CoverFieldConfig::new();
    for (key, value) in mapping {
        let key = key
            .as_str()
            .ok_or_else(|| format!("{COVER_FIELDS_FILE} keys must be strings (found {key:?})"))?;
        validate_cover_field_name(key)?;
        let entry = parse_entry(key, value)?;
        validate_entry(key, &entry)?;
        config.fields.insert(key.to_owned(), entry);
    }
    Ok(config)
}

fn parse_entry(key: &str, value: &serde_yaml::Value) -> Result<CoverFieldEntry, String> {
    if !value.is_mapping() {
        let text = scalar_text(value).ok_or_else(|| {
            format!("{COVER_FIELDS_FILE} field {key:?} must be a scalar value or a mapping with value, markdown, and style")
        })?;
        return Ok(CoverFieldEntry {
            value: Some(text),
            ..CoverFieldEntry::default()
        });
    }
    let mapping = value.as_mapping().expect("mapping checked above");
    let mut entry = CoverFieldEntry::default();
    for (property, property_value) in mapping {
        let property = property.as_str().ok_or_else(|| {
            format!("{COVER_FIELDS_FILE} field {key:?} entry keys must be strings")
        })?;
        match property {
            "value" => {
                let text = scalar_text(property_value).ok_or_else(|| {
                    format!("{COVER_FIELDS_FILE} field {key:?} value must be a scalar value")
                })?;
                entry.value = Some(text);
            }
            "markdown" => {
                let flag = property_value.as_bool().ok_or_else(|| {
                    format!("{COVER_FIELDS_FILE} field {key:?} markdown must be true or false")
                })?;
                entry.markdown = Some(flag);
            }
            "style" => {
                entry.style = parse_style(key, property_value)?;
            }
            other => {
                return Err(format!(
                    "{COVER_FIELDS_FILE} field {key:?} has unknown entry key {other:?}; use value, markdown, or style"
                ));
            }
        }
    }
    Ok(entry)
}

fn parse_style(key: &str, value: &serde_yaml::Value) -> Result<CoverFieldStyle, String> {
    if value.is_null() {
        return Ok(CoverFieldStyle::default());
    }
    let mapping = value
        .as_mapping()
        .ok_or_else(|| format!("{COVER_FIELDS_FILE} field {key:?} style must be a mapping"))?;
    let mut style = CoverFieldStyle::default();
    for (property, property_value) in mapping {
        let property = property.as_str().ok_or_else(|| {
            format!("{COVER_FIELDS_FILE} field {key:?} style keys must be strings")
        })?;
        match property {
            "text-transform" => {
                let raw = property_value.as_str().ok_or_else(|| {
                    format!(
                        "{COVER_FIELDS_FILE} field {key:?} style text-transform must be none, uppercase, lowercase, or capitalize"
                    )
                })?;
                let transform = TextTransform::parse(raw).ok_or_else(|| {
                    format!(
                        "{COVER_FIELDS_FILE} field {key:?} has unsupported text-transform {raw:?}; use none, uppercase, lowercase, or capitalize"
                    )
                })?;
                style.text_transform = transform.is_active().then_some(transform);
            }
            other => {
                return Err(format!(
                    "{COVER_FIELDS_FILE} field {key:?} has unsupported style property {other:?}; use text-transform"
                ));
            }
        }
    }
    Ok(style.normalized())
}

fn validate_entry(key: &str, entry: &CoverFieldEntry) -> Result<(), String> {
    if entry.markdown == Some(false) && entry.style.has_active_transform() {
        return Err(format!(
            "{COVER_FIELDS_FILE} field {key:?} cannot disable markdown while text-transform is set"
        ));
    }
    Ok(())
}

fn normalized_entry(key: &str, mut entry: CoverFieldEntry) -> Option<CoverFieldEntry> {
    entry.style = entry.style.normalized();
    if is_standard_cover_field(key)
        && entry
            .value
            .as_deref()
            .is_some_and(|value| value.trim().is_empty())
    {
        entry.value = None;
    }
    let default_markdown = default_markdown(key);
    if entry.markdown == Some(default_markdown) {
        entry.markdown = None;
    }
    if entry.value.is_none() && entry.markdown.is_none() && entry.style.is_empty() {
        return None;
    }
    Some(entry)
}

fn entry_to_yaml(entry: &CoverFieldEntry) -> serde_yaml::Value {
    let is_scalar = entry.markdown.is_none() && entry.style.is_empty();
    if is_scalar {
        return serde_yaml::Value::String(entry.value.clone().unwrap_or_default());
    }
    let mut mapping = serde_yaml::Mapping::new();
    if let Some(value) = &entry.value {
        mapping.insert(
            serde_yaml::Value::String("value".to_owned()),
            serde_yaml::Value::String(value.clone()),
        );
    }
    if let Some(markdown) = entry.markdown {
        mapping.insert(
            serde_yaml::Value::String("markdown".to_owned()),
            serde_yaml::Value::Bool(markdown),
        );
    }
    if let Some(transform) = entry
        .style
        .text_transform
        .filter(|transform| transform.is_active())
    {
        let mut style = serde_yaml::Mapping::new();
        style.insert(
            serde_yaml::Value::String("text-transform".to_owned()),
            serde_yaml::Value::String(transform.as_str().to_owned()),
        );
        mapping.insert(
            serde_yaml::Value::String("style".to_owned()),
            serde_yaml::Value::Mapping(style),
        );
    }
    serde_yaml::Value::Mapping(mapping)
}

fn scalar_text(value: &serde_yaml::Value) -> Option<String> {
    match value {
        serde_yaml::Value::String(text) => Some(text.clone()),
        serde_yaml::Value::Number(number) => Some(number.to_string()),
        serde_yaml::Value::Bool(flag) => Some(flag.to_string()),
        serde_yaml::Value::Null => Some(String::new()),
        _ => None,
    }
}

fn same_normalized(left: &CoverFieldConfig, right: &CoverFieldConfig) -> bool {
    let normalize = |config: &CoverFieldConfig| {
        let mut fields = BTreeMap::new();
        for (name, entry) in config.fields() {
            if let Some(entry) = normalized_entry(name, entry.clone()) {
                fields.insert(name.to_owned(), entry);
            }
        }
        fields
    };
    normalize(left) == normalize(right)
}

#[cfg(test)]
#[path = "cover_field_config_tests.rs"]
mod tests;
