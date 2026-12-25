//! Pure edition-metadata to cover-merge-field mapping.

use crate::utilities::cover_field_config::{
    CoverFieldConfig, CoverFieldFormatting, STANDARD_COVER_FIELDS, is_standard_cover_field,
};
use crate::utilities::isbn::Isbn;
use crate::utilities::types::BookMetadata;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CoverMergeFields {
    pub title: String,
    pub series: Option<String>,
    pub volume: Option<String>,
    /// The short spine volume line. It defaults to the Romanised metadata
    /// volume, independent of a `Volume` override, and can be overridden on its
    /// own standard standard binding.
    pub side_volume: Option<String>,
    pub author: String,
    pub blurb: Option<String>,
    /// A validated ISBN-13 display form taken from `metadata.yaml`, when one is
    /// present. This is metadata and participates in freshness snapshots.
    pub isbn: Option<String>,
    /// Book-local non-standard cover fields from `cover.yaml`, keyed by their
    /// exact DesignCraft merge-field names.
    pub extras: BTreeMap<String, String>,
    /// Effective formatting deviations from field defaults, keyed by merge
    /// field name. Defaults themselves are never stored here.
    pub field_formatting: BTreeMap<String, CoverFieldFormatting>,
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
            side_volume: None,
            author: author.into(),
            blurb: None,
            isbn: None,
            extras: BTreeMap::new(),
            field_formatting: BTreeMap::new(),
            front_artwork: None,
            wrap_artwork: None,
            isbn_barcode: None,
        }
    }

    pub fn from_metadata(metadata: &BookMetadata, blurb: Option<String>) -> Self {
        let volume = metadata.group_position.map(|position| position.to_string());
        let side_volume = volume.as_deref().and_then(roman_numeral);
        Self {
            title: metadata.title.clone(),
            series: metadata.belongs_to_collection.clone(),
            volume,
            side_volume,
            author: metadata.author.clone(),
            blurb,
            isbn: isbn_from_metadata(metadata),
            extras: BTreeMap::new(),
            field_formatting: BTreeMap::new(),
            front_artwork: None,
            wrap_artwork: None,
            isbn_barcode: None,
        }
    }

    pub fn from_metadata_with_config(
        metadata: &BookMetadata,
        blurb: Option<String>,
        config: &CoverFieldConfig,
    ) -> Self {
        Self::from_metadata(metadata, blurb).with_cover_config(config)
    }

    pub fn with_series(mut self, series: impl Into<String>) -> Self {
        self.series = Some(series.into());
        self
    }

    pub fn with_volume(mut self, volume: impl Into<String>) -> Self {
        self.volume = Some(volume.into());
        self
    }

    pub fn with_side_volume(mut self, side_volume: impl Into<String>) -> Self {
        self.side_volume = Some(side_volume.into());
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

    /// Apply the book-local sparse configuration: standard overrides replace
    /// defaults, custom entries become extra merge fields, and formatting
    /// deviations carry the effective markdown/style settings.
    pub fn with_cover_config(mut self, config: &CoverFieldConfig) -> Self {
        for field in STANDARD_COVER_FIELDS {
            let Some(value) = config.standard_override(field) else {
                continue;
            };
            match field {
                "Title" => self.title = value.to_owned(),
                "Series" => self.series = Some(value.to_owned()),
                "Volume" => self.volume = Some(value.to_owned()),
                "SideVolume" => self.side_volume = Some(value.to_owned()),
                "Author" => self.author = value.to_owned(),
                "Blurb" => self.blurb = Some(value.to_owned()),
                _ => {}
            }
        }
        self.extras = config
            .fields()
            .filter(|(name, _)| !is_standard_cover_field(name))
            .filter_map(|(name, entry)| {
                entry
                    .value
                    .as_ref()
                    .map(|value| (name.to_owned(), value.clone()))
            })
            .collect();
        self.field_formatting = config.formatting_deviations();
        self
    }

    pub fn field_formatting(&self, field: &str) -> CoverFieldFormatting {
        self.field_formatting
            .get(field)
            .cloned()
            .unwrap_or_else(|| CoverFieldFormatting::default_for(field))
    }

    pub fn side_volume(&self) -> String {
        self.side_volume.clone().unwrap_or_default()
    }

    /// The effective default text for a standard cover binding before any
    /// `cover.yaml` override. Unknown names have no default.
    pub fn standard_value(&self, field: &str) -> String {
        match field {
            "Title" => self.title.clone(),
            "Series" => self.series.clone().unwrap_or_default(),
            "Volume" => self.volume.clone().unwrap_or_default(),
            "SideVolume" => self.side_volume.clone().unwrap_or_default(),
            "Author" => self.author.clone(),
            "Blurb" => self.blurb.clone().unwrap_or_default(),
            _ => String::new(),
        }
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

fn roman_numeral(value: &str) -> Option<String> {
    let number: u32 = value.trim().parse().ok()?;
    (1..=3999)
        .contains(&number)
        .then(|| number_to_roman(number))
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

#[cfg(test)]
#[path = "cover_metadata_tests.rs"]
mod tests;
