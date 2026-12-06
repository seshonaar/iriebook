//! The friendly "Metadata" chapter used by translation editions.
//!
//! Everything a reader can see outside the manuscript — title, series, rights,
//! blurb, copyright page and the book's custom cover variables — is rendered as
//! one stable, human-readable document. The translator edits prose in place;
//! accepting the chapter parses the values back into their source files.
//!
//! The format is intentionally strict: the `##` label lines are the field
//! identities. The parser refuses unknown, duplicated, missing, or reordered
//! fields, so a typo cannot silently write to the wrong file. Values are kept
//! verbatim, including the blurb's `[left]`/`[justify]`/`**bold**` dialect.

use crate::utilities::cover_metadata::validate_cover_field_name;
use crate::utilities::cover_rich_text;
use anyhow::{Result, bail, ensure};
use std::fmt;

/// Heading that opens the rendered document. The parser ignores everything
/// before the first `##` field, including this heading and its instructions.
pub const METADATA_BUNDLE_HEADING: &str = "# Book metadata";

const INSTRUCTIONS: &str = "Translate the text under each heading. Keep the heading lines unchanged.\n\
Keep anything in [square brackets] exactly as written.";

const TITLE_LABEL: &str = "Title";
const AUTHOR_LABEL: &str = "Author";
const SERIES_LABEL: &str = "Series";
const RIGHTS_LABEL: &str = "Rights notice";
const BLURB_LABEL: &str = "Back-cover blurb";
const COPYRIGHT_LABEL: &str = "Copyright page";
const COVER_PREFIX: &str = "Cover text: ";

/// One translatable metadata field. Cover variables keep their exact
/// `cover.yaml` name because that name is also the DesignCraft merge field.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MetadataFieldKey {
    Title,
    Author,
    Series,
    Rights,
    Blurb,
    Copyright,
    Cover(String),
}

impl MetadataFieldKey {
    pub fn label(&self) -> String {
        match self {
            Self::Title => TITLE_LABEL.to_owned(),
            Self::Author => AUTHOR_LABEL.to_owned(),
            Self::Series => SERIES_LABEL.to_owned(),
            Self::Rights => RIGHTS_LABEL.to_owned(),
            Self::Blurb => BLURB_LABEL.to_owned(),
            Self::Copyright => COPYRIGHT_LABEL.to_owned(),
            Self::Cover(name) => format!("{COVER_PREFIX}{name}"),
        }
    }

    fn from_label(label: &str) -> Result<Self> {
        match label {
            TITLE_LABEL => return Ok(Self::Title),
            AUTHOR_LABEL => return Ok(Self::Author),
            SERIES_LABEL => return Ok(Self::Series),
            RIGHTS_LABEL => return Ok(Self::Rights),
            BLURB_LABEL => return Ok(Self::Blurb),
            COPYRIGHT_LABEL => return Ok(Self::Copyright),
            _ => {}
        }
        let Some(name) = label.strip_prefix(COVER_PREFIX) else {
            bail!("Unknown metadata field heading \"{label}\"");
        };
        if let Err(error) = validate_cover_field_name(name) {
            bail!("Unknown metadata field heading \"{label}\": {error}");
        }
        Ok(Self::Cover(name.to_owned()))
    }
}

impl fmt::Display for MetadataFieldKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cover(name) => write!(formatter, "cover variable {name}"),
            other => formatter.write_str(&other.label()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataField {
    pub key: MetadataFieldKey,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MetadataBundle {
    fields: Vec<MetadataField>,
}

impl MetadataBundle {
    pub fn new(fields: Vec<MetadataField>) -> Result<Self> {
        let mut seen = std::collections::HashSet::new();
        for field in &fields {
            ensure!(
                seen.insert(field.key.clone()),
                "Metadata field {} appears more than once",
                field.key
            );
            reject_embedded_heading(&field.value)?;
        }
        Ok(Self { fields })
    }

    pub fn fields(&self) -> &[MetadataField] {
        &self.fields
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    pub fn get(&self, key: &MetadataFieldKey) -> Option<&str> {
        self.fields
            .iter()
            .find(|field| &field.key == key)
            .map(|field| field.value.as_str())
    }

    pub fn title(&self) -> Option<&str> {
        self.get(&MetadataFieldKey::Title)
    }

    pub fn author(&self) -> Option<&str> {
        self.get(&MetadataFieldKey::Author)
    }

    pub fn series(&self) -> Option<&str> {
        self.get(&MetadataFieldKey::Series)
    }

    pub fn rights(&self) -> Option<&str> {
        self.get(&MetadataFieldKey::Rights)
    }

    pub fn blurb(&self) -> Option<&str> {
        self.get(&MetadataFieldKey::Blurb)
    }

    pub fn copyright(&self) -> Option<&str> {
        self.get(&MetadataFieldKey::Copyright)
    }

    pub fn cover_field(&self, name: &str) -> Option<&str> {
        self.get(&MetadataFieldKey::Cover(name.to_owned()))
    }

    /// Custom cover variables in their stable order, excluding nothing: the
    /// bundle already decides which variables are user-facing.
    pub fn cover_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.fields.iter().filter_map(|field| match &field.key {
            MetadataFieldKey::Cover(name) => Some((name.as_str(), field.value.as_str())),
            _ => None,
        })
    }

    pub fn keys(&self) -> impl Iterator<Item = &MetadataFieldKey> {
        self.fields.iter().map(|field| &field.key)
    }
}

fn reject_embedded_heading(value: &str) -> Result<()> {
    for line in value.lines() {
        ensure!(
            !line.starts_with("## "),
            "Metadata values cannot contain a line that starts with \"## \""
        );
    }
    Ok(())
}

/// Render the bundle as the chapter the translator edits.
pub fn render(bundle: &MetadataBundle) -> String {
    let mut text = String::from(METADATA_BUNDLE_HEADING);
    text.push_str("\n\n");
    text.push_str(INSTRUCTIONS);
    text.push('\n');
    for field in bundle.fields() {
        text.push_str("\n## ");
        text.push_str(&field.key.label());
        text.push_str("\n\n");
        text.push_str(field.value.trim_end_matches(['\n', '\r']));
        text.push('\n');
    }
    text
}

/// Parse a standalone bundle. Used for the source side and for validation.
pub fn parse(text: &str) -> Result<MetadataBundle> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut fields: Vec<MetadataField> = Vec::new();
    let mut current: Option<(MetadataFieldKey, Vec<&str>)> = None;
    for line in normalized.split('\n') {
        if let Some(label) = line.strip_prefix("## ") {
            let key = MetadataFieldKey::from_label(label.trim())?;
            if let Some((key, lines)) = current.take() {
                fields.push(MetadataField {
                    key,
                    value: finish_value(&lines),
                });
            }
            ensure!(
                !fields.iter().any(|field| field.key == key),
                "Metadata field {} appears more than once",
                key
            );
            current = Some((key, Vec::new()));
        } else if let Some((_, lines)) = current.as_mut() {
            lines.push(line);
        }
    }
    if let Some((key, lines)) = current.take() {
        fields.push(MetadataField {
            key,
            value: finish_value(&lines),
        });
    }
    ensure!(
        !fields.is_empty(),
        "Metadata chapter has no \"## \" field headings"
    );
    MetadataBundle::new(fields)
}

fn finish_value(lines: &[&str]) -> String {
    let mut start = 0;
    let mut end = lines.len();
    while start < end && lines[start].trim().is_empty() {
        start += 1;
    }
    while end > start && lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    lines[start..end].join("\n").trim_end().to_owned()
}

/// Parse the translator's document and require exactly the source fields in
/// the source order. Returns the typed values ready to write back.
pub fn parse_translation(text: &str, source: &MetadataBundle) -> Result<MetadataBundle> {
    let translated = parse(text)?;
    ensure!(
        translated.keys().eq(source.keys()),
        "Metadata fields must stay in the same order as the source chapter"
    );
    for (original, current) in source.fields().iter().zip(&translated.fields) {
        ensure!(
            original.value.trim().is_empty() || !current.value.trim().is_empty(),
            "Metadata field {} needs a translation; it cannot be empty",
            original.key
        );
    }
    validate_blurb(source, &translated)?;
    Ok(translated)
}

fn validate_blurb(source: &MetadataBundle, translated: &MetadataBundle) -> Result<()> {
    let Some(source_blurb) = source.blurb() else {
        return Ok(());
    };
    let translated_blurb = translated
        .blurb()
        .ok_or_else(|| anyhow::anyhow!("The blurb is missing from the translated metadata"))?;
    cover_rich_text::parse(translated_blurb)
        .map_err(|error| anyhow::anyhow!("Back-cover blurb: {error}"))?;
    let expected = bracket_tokens(source_blurb);
    let actual = bracket_tokens(translated_blurb);
    ensure!(
        expected == actual,
        "Back-cover blurb must keep the square-bracket markers unchanged; expected {} but found {}",
        render_tokens(&expected),
        render_tokens(&actual)
    );
    Ok(())
}

/// Unescaped `[...]` tokens in document order. The blurb dialect only gives
/// meaning to paragraph-start markers, but keeping every token identical is
/// the simplest rule the translator can follow and the safest to verify.
pub fn bracket_tokens(value: &str) -> Vec<String> {
    let characters: Vec<char> = value.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < characters.len() {
        match characters[index] {
            '\\' => index += 2,
            '[' => {
                if let Some(close) = characters[index + 1..].iter().position(|c| *c == ']') {
                    let end = index + 1 + close;
                    tokens.push(characters[index..=end].iter().collect());
                    index = end + 1;
                } else {
                    index += 1;
                }
            }
            _ => index += 1,
        }
    }
    tokens
}

fn render_tokens(tokens: &[String]) -> String {
    if tokens.is_empty() {
        "none".to_owned()
    } else {
        tokens.join(" ")
    }
}

#[cfg(test)]
#[path = "translation_metadata_tests.rs"]
mod tests;
