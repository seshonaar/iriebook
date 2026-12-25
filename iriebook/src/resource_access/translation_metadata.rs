//! Read the translatable metadata files of an edition and write accepted
//! translations back into them.
//!
//! The friendly chapter is only a projection: `metadata.yaml`, `blurb.md`,
//! `copyright.txt` and `cover.yaml` stay the publication inputs. This adapter
//! owns the projection and the guarded write. Conflict policy lives here too:
//! accepting refuses when a file changed outside the editor since the last
//! accepted projection, because the translator's buffer was based on a
//! different value.

use crate::{
    resource_access::atomic_write,
    utilities::{
        cover_field_config::{
            COVER_FIELDS_FILE, CoverFieldConfig, format_cover_fields, parse_cover_fields,
        },
        error::IrieBookError,
        translation_metadata::{MetadataBundle, MetadataField, MetadataFieldKey},
    },
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

pub const METADATA_FILE: &str = "metadata.yaml";
pub const BLURB_FILE: &str = "blurb.md";
pub const COPYRIGHT_FILE: &str = "copyright.txt";

/// Build the source-side document from the edition's current publication
/// files. Missing files simply omit their fields; an empty value is not worth
/// translating.
pub fn source_bundle(edition: &Path) -> Result<MetadataBundle> {
    let metadata = read_optional(edition, METADATA_FILE)?
        .map(|text| parse_metadata_yaml(&text))
        .transpose()?;
    let map = metadata.as_ref().and_then(serde_yaml::Value::as_mapping);
    let scalar = |key: &str| {
        map.and_then(|map| map.get(serde_yaml::Value::String(key.to_owned())))
            .and_then(yaml_scalar)
    };

    let mut fields = Vec::new();
    push_scalar(&mut fields, MetadataFieldKey::Title, scalar("title"));
    push_scalar(&mut fields, MetadataFieldKey::Author, scalar("author"));
    push_scalar(
        &mut fields,
        MetadataFieldKey::Series,
        scalar("belongs-to-collection"),
    );
    push_scalar(&mut fields, MetadataFieldKey::Rights, scalar("rights"));
    push_scalar(
        &mut fields,
        MetadataFieldKey::PreviousBooksHeading,
        scalar("previous-books-heading"),
    );
    push_scalar(
        &mut fields,
        MetadataFieldKey::Blurb,
        read_optional(edition, BLURB_FILE)?.map(|text| text.trim_end().to_owned()),
    );
    push_scalar(
        &mut fields,
        MetadataFieldKey::Copyright,
        read_optional(edition, COPYRIGHT_FILE)?.map(|text| text.trim_end().to_owned()),
    );
    let config = cover_config(edition)?;
    for (name, entry) in config.fields() {
        push_scalar(
            &mut fields,
            MetadataFieldKey::Cover(name.to_owned()),
            entry.value.clone(),
        );
    }

    MetadataBundle::new(fields)
}

/// Read the edition's effective cover-field configuration. A missing file is an
/// empty configuration; malformed or unsafe files fail before validation.
pub fn cover_config(edition: &Path) -> Result<CoverFieldConfig> {
    let Some(cover) = read_optional(edition, COVER_FIELDS_FILE)? else {
        return Ok(CoverFieldConfig::new());
    };
    parse_cover_fields(&cover).map_err(|error| anyhow::anyhow!("{COVER_FIELDS_FILE}: {error}"))
}

/// Validate a translated metadata projection with the edition's effective cover
/// formatting, returning the parsed translated bundle.
pub fn validate_translation(
    edition: &Path,
    text: &str,
    source: &MetadataBundle,
) -> Result<MetadataBundle> {
    let config = cover_config(edition)?;
    crate::utilities::translation_metadata::parse_translation_with_config(text, source, &config)
}

fn push_scalar(fields: &mut Vec<MetadataField>, key: MetadataFieldKey, value: Option<String>) {
    if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
        fields.push(MetadataField { key, value });
    }
}

fn yaml_scalar(value: &serde_yaml::Value) -> Option<String> {
    match value {
        serde_yaml::Value::String(text) => Some(text.clone()),
        serde_yaml::Value::Number(number) => Some(number.to_string()),
        serde_yaml::Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

/// Write the accepted bundle into the edition files.
///
/// `previously_applied` is the bundle of the last acceptance, or `None` when
/// the files still carry their seeded source values. A value changed outside
/// the editor is refused instead of overwritten. Re-applying the same bundle
/// is a no-op, so a retry after a partial failure stays safe.
pub fn apply(
    edition: &Path,
    source: &MetadataBundle,
    translated: &MetadataBundle,
    previously_applied: Option<&MetadataBundle>,
) -> Result<()> {
    // Compare parsed projections, not raw file text: an edition may carry CRLF line endings
    // while the captured source and translated chapter are normalized to LF.
    let current = normalized(&source_bundle(edition)?)?;
    let translated_normalized = normalized(translated)?;
    if projection_matches(&translated_normalized, &current) {
        return Ok(());
    }
    let expected = normalized(previously_applied.unwrap_or(source))?;
    for (name, value) in projection(&expected) {
        ensure!(
            current.get(&name).unwrap_or_default() == value,
            "{} changed outside the editor since the metadata chapter was opened; \
             refresh and translate the new value instead of overwriting it",
            describe(&name)
        );
    }

    write_metadata(edition, translated)?;
    write_optional_text(edition, BLURB_FILE, translated.blurb())?;
    write_optional_text(edition, COPYRIGHT_FILE, translated.copyright())?;
    write_cover_fields(edition, translated)?;
    Ok(())
}

/// Parse the rendered bundle so CRLF/LF and trailing value whitespace compare alike.
fn normalized(bundle: &MetadataBundle) -> Result<MetadataBundle> {
    crate::utilities::translation_metadata::parse(&crate::utilities::translation_metadata::render(
        bundle,
    ))
}

fn projection(bundle: &MetadataBundle) -> Vec<(MetadataFieldKey, String)> {
    bundle
        .fields()
        .iter()
        .map(|field| (field.key.clone(), field.value.clone()))
        .collect()
}

fn projection_matches(bundle: &MetadataBundle, current: &MetadataBundle) -> bool {
    projection(bundle)
        .iter()
        .all(|(key, value)| current.get(key).unwrap_or_default() == value)
}

fn describe(key: &MetadataFieldKey) -> String {
    match key {
        MetadataFieldKey::Cover(name) => format!("{COVER_FIELDS_FILE} field {name}"),
        other => other.label(),
    }
}

fn write_metadata(edition: &Path, bundle: &MetadataBundle) -> Result<()> {
    let path = edition.join(METADATA_FILE);
    let mut value = match read_optional(edition, METADATA_FILE)? {
        Some(text) => parse_metadata_yaml(&text)?,
        None => serde_yaml::Value::Mapping(Default::default()),
    };
    let map = value
        .as_mapping_mut()
        .with_context(|| format!("{METADATA_FILE} must be a YAML mapping"))?;
    set_scalar(map, "title", bundle.title());
    set_scalar(map, "author", bundle.author());
    set_series(map, bundle.series());
    set_scalar(map, "rights", bundle.rights());
    set_scalar(
        map,
        "previous-books-heading",
        bundle.previous_books_heading(),
    );
    let text = serde_yaml::to_string(&value)?;
    safe_write(&path, edition, text.as_bytes())
}

fn set_scalar(map: &mut serde_yaml::Mapping, key: &str, value: Option<&str>) {
    let Some(value) = value else {
        return;
    };
    let key = serde_yaml::Value::String(key.to_owned());
    if value.trim().is_empty() {
        map.remove(&key);
    } else {
        map.insert(key, serde_yaml::Value::String(value.to_owned()));
    }
}

fn set_series(map: &mut serde_yaml::Mapping, value: Option<&str>) {
    set_scalar(map, "belongs-to-collection", value);
}

fn write_optional_text(edition: &Path, file: &str, value: Option<&str>) -> Result<()> {
    let Some(value) = value else {
        return Ok(());
    };
    let path = edition.join(file);
    let mut text = value.to_owned();
    if !text.ends_with('\n') {
        text.push('\n');
    }
    safe_write(&path, edition, text.as_bytes())
}

fn write_cover_fields(edition: &Path, bundle: &MetadataBundle) -> Result<()> {
    let mut config = cover_config(edition)?;
    let mut changed = false;
    for (name, value) in bundle.cover_fields() {
        let mut entry = config.get(name).cloned().unwrap_or_default();
        entry.value = Some(value.to_owned());
        config.insert(name.to_owned(), entry);
        changed = true;
    }
    if !changed {
        return Ok(());
    }
    let text = format_cover_fields(&config).map_err(|error| anyhow::anyhow!("{error}"))?;
    safe_write(&edition.join(COVER_FIELDS_FILE), edition, text.as_bytes())
}

fn parse_metadata_yaml(text: &str) -> Result<serde_yaml::Value> {
    // Frontmatter fences are legal in the book editor but not two YAML
    // documents for `serde_yaml`.
    let body = text
        .trim_start_matches('\u{feff}')
        .lines()
        .filter(|line| *line != "---")
        .collect::<Vec<_>>()
        .join("\n");
    serde_yaml::from_str(&body).with_context(|| format!("{METADATA_FILE} is not valid YAML"))
}

fn read_optional(edition: &Path, file: &str) -> Result<Option<String>> {
    let path = safe_join(edition, file)?;
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            bail!("{} must not be a symlink", path.display())
        }
        Ok(metadata) if metadata.file_type().is_file() => Ok(Some(fs::read_to_string(&path)?)),
        Ok(_) => bail!("{} must be a regular file", path.display()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn safe_join(edition: &Path, file: &str) -> Result<PathBuf> {
    ensure!(
        Path::new(file)
            .components()
            .all(|component| matches!(component, Component::Normal(_))),
        "Metadata file name must stay inside the edition"
    );
    Ok(edition.join(file))
}

fn safe_write(path: &Path, edition: &Path, bytes: &[u8]) -> Result<()> {
    ensure!(
        path.starts_with(edition),
        "Metadata writes must stay inside the edition"
    );
    if let Ok(metadata) = fs::symlink_metadata(path) {
        ensure!(
            !metadata.file_type().is_symlink(),
            "{} must not be a symlink",
            path.display()
        );
    }
    let guard = |candidate: &Path| -> Result<(), IrieBookError> {
        if !candidate.starts_with(edition) {
            return Err(IrieBookError::FileWrite {
                path: candidate.display().to_string(),
                source: std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "metadata path escaped the edition",
                ),
            });
        }
        if let Ok(metadata) = fs::symlink_metadata(candidate)
            && metadata.file_type().is_symlink()
        {
            return Err(IrieBookError::FileWrite {
                path: candidate.display().to_string(),
                source: std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "metadata files must not be symlinks",
                ),
            });
        }
        Ok(())
    };
    atomic_write::write(path, bytes, Some(&guard))?;
    Ok(())
}

#[cfg(test)]
#[path = "translation_metadata_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "translation_metadata_style_tests.rs"]
mod style_tests;
