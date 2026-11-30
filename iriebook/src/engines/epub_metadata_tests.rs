use super::EpubMetadataMapper;
use crate::resource_access::epub_package::{
    EpubCover, EpubIdentifierFacts, EpubMetaFacts, EpubMetadataFacts, EpubPackage,
};

fn package(metadata: EpubMetadataFacts, cover: Option<EpubCover>) -> EpubPackage {
    EpubPackage {
        version: Some("3.0".into()),
        metadata,
        spine: Vec::new(),
        toc: Vec::new(),
        cover,
        encryption: Vec::new(),
        stylesheets: Vec::new(),
        content_documents: Vec::new(),
        nav_path: None,
    }
}

fn meta(property: Option<&str>, name: Option<&str>, value: Option<&str>) -> EpubMetaFacts {
    EpubMetaFacts {
        id: None,
        property: property.map(str::to_string),
        name: name.map(str::to_string),
        content: None,
        value: value.map(str::to_string),
        refines: None,
    }
}

#[test]
fn maps_epub3_metadata_and_series() {
    let mut collection = meta(Some("belongs-to-collection"), None, Some("Fixture Series"));
    collection.id = Some("series".into());
    let mut position = meta(Some("group-position"), None, Some("2"));
    position.refines = Some("#series".into());

    let metadata = EpubMetadataFacts {
        titles: vec![" Book ".into()],
        creators: vec![" Author ".into()],
        languages: vec!["en-US".into()],
        identifiers: vec![EpubIdentifierFacts {
            scheme: Some("ISBN".into()),
            value: "978".into(),
        }],
        rights: vec!["Copyright".into()],
        meta: vec![collection, position],
    };
    let cover = EpubCover {
        path: "EPUB/images/cover.png".into(),
        media_type: Some("image/png".into()),
        bytes: b"cover".to_vec(),
    };

    let mapped = EpubMetadataMapper::map(&package(metadata, Some(cover)), "fallback");

    assert_eq!(mapped.title, "Book");
    assert_eq!(mapped.author, "Author");
    assert_eq!(mapped.language.as_deref(), Some("en-US"));
    assert_eq!(mapped.rights.as_deref(), Some("Copyright"));
    assert_eq!(
        mapped.belongs_to_collection.as_deref(),
        Some("Fixture Series")
    );
    assert_eq!(mapped.group_position, Some(2));
    assert_eq!(mapped.cover_image.as_deref(), Some("cover.jpg"));
    assert_eq!(
        mapped.identifier.as_ref().unwrap()[0].scheme.as_deref(),
        Some("ISBN")
    );
    assert_eq!(
        mapped.identifier.as_ref().unwrap()[0].text.as_deref(),
        Some("978")
    );
}

#[test]
fn maps_legacy_calibre_series() {
    let mut series = meta(None, Some("calibre:series"), None);
    series.content = Some("Legacy Series".into());
    let mut position = meta(None, Some("calibre:series_index"), None);
    position.content = Some("3.4".into());

    let metadata = EpubMetadataFacts {
        titles: vec!["Old".into()],
        creators: Vec::new(),
        meta: vec![series, position],
        ..Default::default()
    };

    let mapped = EpubMetadataMapper::map(&package(metadata, None), "");

    assert_eq!(mapped.author, "Unknown Author");
    assert_eq!(
        mapped.belongs_to_collection.as_deref(),
        Some("Legacy Series")
    );
    assert_eq!(mapped.group_position, Some(3));
    assert_eq!(mapped.cover_image, None);
    assert_eq!(mapped.identifier, None);
}

#[test]
fn falls_back_to_the_source_stem_and_untitled() {
    let empty = EpubMetadataFacts::default();
    let mapped = EpubMetadataMapper::map(&package(empty.clone(), None), "my-book");
    assert_eq!(mapped.title, "my-book");
    assert_eq!(mapped.author, "Unknown Author");

    let mapped = EpubMetadataMapper::map(&package(empty, None), "   ");
    assert_eq!(mapped.title, "Untitled Book");
}

#[test]
fn maps_first_nonempty_values_and_ignores_bad_positions() {
    let mut position = meta(Some("group-position"), None, Some("not a number"));
    position.refines = Some("#series".into());
    let mut collection = meta(Some("belongs-to-collection"), None, Some("Series"));
    collection.id = Some("series".into());

    let metadata = EpubMetadataFacts {
        titles: vec!["".into(), "First".into()],
        creators: vec!["".into(), "Author".into()],
        languages: vec!["".into(), "ro-RO".into()],
        identifiers: vec![EpubIdentifierFacts {
            scheme: None,
            value: "".into(),
        }],
        rights: vec!["".into(), "Rights".into()],
        meta: vec![collection, position],
    };

    let mapped = EpubMetadataMapper::map(&package(metadata, None), "fallback");

    assert_eq!(mapped.title, "First");
    assert_eq!(mapped.author, "Author");
    assert_eq!(mapped.language.as_deref(), Some("ro-RO"));
    assert_eq!(mapped.rights.as_deref(), Some("Rights"));
    assert_eq!(mapped.group_position, None);
    assert_eq!(mapped.identifier, None);
}
