//! Pure edition-metadata to cover-merge-field mapping.

use crate::utilities::cover_template::ISBN_BARCODE_FIELD;
use crate::utilities::isbn::Isbn;
use crate::utilities::types::BookMetadata;
use std::collections::BTreeMap;

pub const COVER_FIELDS_FILE: &str = "cover.yaml";
pub const VOLUME_DISPLAY_FIELD: &str = "VolumeDisplay";
pub const SIDE_VOLUME_DISPLAY_FIELD: &str = "SideVolumeDisplay";
const RESERVED_FIELDS: [&str; 8] = [
    "Title",
    "Series",
    "Volume",
    "Author",
    "Blurb",
    crate::utilities::cover_template::FRONT_ARTWORK_FIELD,
    crate::utilities::cover_template::WRAP_ARTWORK_FIELD,
    ISBN_BARCODE_FIELD,
];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CoverMergeFields {
    pub title: String,
    pub series: Option<String>,
    pub volume: Option<String>,
    pub author: String,
    pub blurb: Option<String>,
    /// A validated ISBN-13 display form taken from `metadata.yaml`, when one is
    /// present. This is metadata and participates in freshness snapshots.
    pub isbn: Option<String>,
    /// Book-local cover fields from `cover.yaml`, keyed by their exact
    /// DesignCraft merge-field names.
    pub extras: BTreeMap<String, String>,
    /// Absolute paths to the staged raw artwork for this render. `None` is sent
    /// as the intentional blank. These are render inputs, not metadata, and do
    /// not enter metadata snapshots.
    pub front_artwork: Option<std::path::PathBuf>,
    pub wrap_artwork: Option<std::path::PathBuf>,
    /// Generated for the wrap only when `isbn` is present. Never stored as book
    /// data and never part of the metadata snapshot.
    pub isbn_barcode: Option<std::path::PathBuf>,
}

impl CoverMergeFields {
    pub fn new(title: impl Into<String>, author: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            series: None,
            volume: None,
            author: author.into(),
            blurb: None,
            isbn: None,
            extras: BTreeMap::new(),
            front_artwork: None,
            wrap_artwork: None,
            isbn_barcode: None,
        }
    }

    pub fn from_metadata(metadata: &BookMetadata, blurb: Option<String>) -> Self {
        Self {
            title: metadata.title.clone(),
            series: metadata.belongs_to_collection.clone(),
            volume: metadata.group_position.map(|position| position.to_string()),
            author: metadata.author.clone(),
            blurb,
            isbn: isbn_from_metadata(metadata),
            extras: BTreeMap::new(),
            front_artwork: None,
            wrap_artwork: None,
            isbn_barcode: None,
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

    pub fn with_isbn(mut self, isbn: impl Into<String>) -> Self {
        self.isbn = Some(isbn.into());
        self
    }

    /// Prefer the ISBN a print profile prints on its own copyright page. The
    /// profile ISBN wins over edition metadata; an absent or invalid profile
    /// ISBN leaves the metadata ISBN untouched, so an unusable field stays
    /// silent instead of blocking the wrap.
    pub fn with_print_isbn(mut self, isbn: Option<&str>) -> Self {
        if let Some(display) = isbn
            .and_then(|raw| Isbn::parse(raw).ok())
            .map(|parsed| parsed.display().to_string())
        {
            self.isbn = Some(display);
        }
        self
    }

    pub fn with_isbn_barcode(mut self, path: impl Into<std::path::PathBuf>) -> Self {
        self.isbn_barcode = Some(path.into());
        self
    }

    pub fn with_extra(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.extras.insert(key.into(), value.into());
        self
    }

    pub fn with_extras(mut self, extras: BTreeMap<String, String>) -> Self {
        self.extras = extras;
        self
    }

    /// The volume line the template sees. A `VolumeDisplay` key in
    /// `cover.yaml` wins; otherwise the raw volume is the fallback.
    pub fn volume_display(&self) -> String {
        self.extras
            .get(VOLUME_DISPLAY_FIELD)
            .cloned()
            .unwrap_or_else(|| self.volume.clone().unwrap_or_default())
    }

    /// The short volume line a spine can use. An explicit `SideVolumeDisplay`
    /// in `cover.yaml` wins; otherwise the trailing Roman numeral of the display
    /// line is used (`CARTEA XVII` -> `XVII`), then the raw numeric volume
    /// (`17` -> `XVII`). The long front display line never reaches a narrow
    /// spine frame on its own.
    pub fn side_volume_display(&self) -> String {
        if let Some(explicit) = self.extras.get(SIDE_VOLUME_DISPLAY_FIELD) {
            return explicit.clone();
        }
        if let Some(roman) = self
            .extras
            .get(VOLUME_DISPLAY_FIELD)
            .and_then(|display| trailing_roman_numeral(display))
        {
            return roman;
        }
        self.volume
            .as_deref()
            .and_then(roman_numeral)
            .unwrap_or_default()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.title.trim().is_empty() {
            return Err("the merge record needs a non-empty Title".to_string());
        }
        if self.author.trim().is_empty() {
            return Err("the merge record needs a non-empty Author".to_string());
        }
        Ok(())
    }
}

/// Pick the first valid ISBN from metadata identifiers whose scheme names an
/// ISBN. Prefer a hyphenated ISBN-13 display form when both forms are present.
fn isbn_from_metadata(metadata: &BookMetadata) -> Option<String> {
    let parsed: Vec<Isbn> = metadata
        .identifier
        .iter()
        .flatten()
        .filter(|identifier| {
            identifier
                .scheme
                .as_deref()
                .is_some_and(|scheme| scheme.to_ascii_lowercase().contains("isbn"))
        })
        .filter_map(|identifier| identifier.text.as_deref())
        .filter_map(|text| Isbn::parse(text).ok())
        .collect();
    parsed
        .iter()
        .find(|isbn| isbn.display().contains('-'))
        .or_else(|| parsed.first())
        .map(|isbn| isbn.display().to_string())
}

fn trailing_roman_numeral(text: &str) -> Option<String> {
    let token = text.split_whitespace().last()?;
    let number = roman_to_number(token)?;
    let canonical = number_to_roman(number);
    canonical.eq_ignore_ascii_case(token).then_some(canonical)
}

fn roman_numeral(value: &str) -> Option<String> {
    let number: u32 = value.trim().parse().ok()?;
    (1..=3999)
        .contains(&number)
        .then(|| number_to_roman(number))
}

fn roman_to_number(text: &str) -> Option<u32> {
    let mut total = 0u32;
    let mut previous = 0u32;
    for character in text.chars().rev() {
        let value = match character.to_ascii_uppercase() {
            'I' => 1,
            'V' => 5,
            'X' => 10,
            'L' => 50,
            'C' => 100,
            'D' => 500,
            'M' => 1000,
            _ => return None,
        };
        if value < previous {
            total = total.checked_sub(value)?;
        } else {
            total = total.checked_add(value)?;
            previous = value;
        }
    }
    (1..=3999).contains(&total).then_some(total)
}

fn number_to_roman(mut value: u32) -> String {
    const NUMERALS: &[(u32, &str)] = &[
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
    let mut roman = String::new();
    for (amount, numeral) in NUMERALS {
        while value >= *amount {
            roman.push_str(numeral);
            value -= amount;
        }
    }
    roman
}

/// Validate one DesignCraft merge-field name supplied by a book.
///
/// The parser and the Cover tab editor share this so a name that can be read
/// cannot become unwritable, or the reverse.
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
            "{COVER_FIELDS_FILE} field {key:?} is reserved for edition metadata"
        ));
    }
    Ok(())
}

/// Serialize the editor's field map back to `cover.yaml`.
///
/// Values are written as strings, so a number-looking tagline stays text. The
/// generated document is parsed again before it is returned: a value the UI can
/// save is always a value the render path can read.
pub fn format_cover_extras(fields: &BTreeMap<String, String>) -> Result<String, String> {
    for key in fields.keys() {
        validate_cover_field_name(key)?;
    }
    let body = serde_yaml::to_string(fields)
        .map_err(|error| format!("{COVER_FIELDS_FILE} could not be written: {error}"))?;
    let text = format!("# Custom cover variables for this book.\n{body}");
    let reparsed = parse_cover_extras(&text)?;
    if reparsed != *fields {
        return Err(format!(
            "{COVER_FIELDS_FILE} could not round-trip through YAML; edit the value to remove unsupported characters"
        ));
    }
    Ok(text)
}

/// Parse the optional book-local `cover.yaml` bag. Keys are used verbatim as
/// DesignCraft merge-field names; values must be scalars.
pub fn parse_cover_extras(yaml: &str) -> Result<BTreeMap<String, String>, String> {
    let value: serde_yaml::Value = serde_yaml::from_str(yaml)
        .map_err(|error| format!("{COVER_FIELDS_FILE} is not valid YAML: {error}"))?;
    if value.is_null() {
        return Ok(BTreeMap::new());
    }
    let mapping = value.as_mapping().ok_or_else(|| {
        format!("{COVER_FIELDS_FILE} must be a mapping of cover fields to values")
    })?;

    let mut fields = BTreeMap::new();
    for (key, value) in mapping {
        let key = key
            .as_str()
            .ok_or_else(|| format!("{COVER_FIELDS_FILE} keys must be strings (found {key:?})"))?;
        validate_cover_field_name(key)?;
        let text = match value {
            serde_yaml::Value::String(text) => text.clone(),
            serde_yaml::Value::Number(number) => number.to_string(),
            serde_yaml::Value::Bool(flag) => flag.to_string(),
            serde_yaml::Value::Null => String::new(),
            _ => {
                return Err(format!(
                    "{COVER_FIELDS_FILE} field {key:?} must be a scalar value"
                ));
            }
        };
        fields.insert(key.to_string(), text);
    }
    Ok(fields)
}

#[cfg(test)]
#[path = "cover_metadata_tests.rs"]
mod tests;
