//! Pure EPUB metadata policy.
//!
//! Raw package facts become the library's `BookMetadata`. No I/O, cover conversion, AST
//! or front-matter decisions belong here.

use crate::resource_access::epub_package::{EpubMetaFacts, EpubPackage};
use crate::utilities::types::{BookMetadata, Identifier};

pub struct EpubMetadataMapper;

impl EpubMetadataMapper {
    pub fn map(package: &EpubPackage, source_stem: &str) -> BookMetadata {
        let title = package
            .metadata
            .titles
            .iter()
            .find(|title| !title.trim().is_empty())
            .map(|title| title.trim().to_string())
            .or_else(|| {
                let stem = source_stem.trim();
                (!stem.is_empty()).then(|| stem.to_string())
            })
            .unwrap_or_else(|| "Untitled Book".to_string());

        let author = package
            .metadata
            .creators
            .iter()
            .find(|creator| !creator.trim().is_empty())
            .map(|creator| creator.trim().to_string())
            .unwrap_or_else(|| "Unknown Author".to_string());

        let language = package
            .metadata
            .languages
            .iter()
            .find(|language| !language.trim().is_empty())
            .map(|language| language.trim().to_string());

        let rights = package
            .metadata
            .rights
            .iter()
            .find(|rights| !rights.trim().is_empty())
            .map(|rights| rights.trim().to_string());

        let identifiers = package
            .metadata
            .identifiers
            .iter()
            .filter(|identifier| !identifier.value.trim().is_empty())
            .map(|identifier| Identifier {
                scheme: identifier.scheme.clone(),
                text: Some(identifier.value.trim().to_string()),
            })
            .collect::<Vec<_>>();

        let (belongs_to_collection, group_position) = series(package);

        BookMetadata {
            title,
            author,
            belongs_to_collection,
            group_position,
            language,
            rights,
            cover_image: package.cover.as_ref().map(|_| "cover.jpg".to_string()),
            identifier: (!identifiers.is_empty()).then_some(identifiers),
            title_page_style: None,
            title_page_series_star: None,
            scene_break: None,
            previous_books_enabled: None,
            previous_books_heading: None,
        }
    }
}

fn series(package: &EpubPackage) -> (Option<String>, Option<u32>) {
    let meta = &package.metadata.meta;

    if let Some(collection) = meta.iter().find(|entry| {
        entry.property.as_deref() == Some("belongs-to-collection") && text_value(entry).is_some()
    }) {
        let name = text_value(collection).map(|name| name.trim().to_string());
        let position = collection
            .id
            .as_ref()
            .and_then(|id| {
                let refines = format!("#{id}");
                meta.iter().find(|entry| {
                    entry.property.as_deref() == Some("group-position")
                        && entry.refines.as_deref() == Some(refines.as_str())
                })
            })
            .or_else(|| {
                meta.iter()
                    .find(|entry| entry.property.as_deref() == Some("group-position"))
            })
            .and_then(parse_position);
        if name.is_some() {
            return (name, position);
        }
    }

    let legacy_name = meta
        .iter()
        .find(|entry| entry.name.as_deref() == Some("calibre:series"))
        .and_then(|entry| entry.content.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let legacy_position = meta
        .iter()
        .find(|entry| entry.name.as_deref() == Some("calibre:series_index"))
        .and_then(parse_position);
    (legacy_name, legacy_position)
}

fn text_value(entry: &EpubMetaFacts) -> Option<&str> {
    entry
        .value
        .as_deref()
        .or(entry.content.as_deref())
        .filter(|value| !value.trim().is_empty())
}

fn parse_position(entry: &EpubMetaFacts) -> Option<u32> {
    text_value(entry).and_then(|value| {
        value
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|position| position.is_finite() && *position >= 0.0)
            .map(|position| position as u32)
    })
}

#[cfg(test)]
#[path = "epub_metadata_tests.rs"]
mod tests;
