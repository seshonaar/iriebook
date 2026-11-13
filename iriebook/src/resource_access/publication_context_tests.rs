use super::*;
use crate::resource_access::translation_store::TranslationStore;
use crate::utilities::series::{SeriesIdentity, SeriesRequest};
use crate::utilities::translation::{
    EditionManifest, LanguageTag, SourceId, TRANSLATION_FORMAT_VERSION,
};
use std::fs;
use tempfile::TempDir;

fn write_book(dir: &std::path::Path, collection: Option<&str>, position: Option<u32>) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("book.md"), "# Book").unwrap();
    let mut yaml = "---\ntitle: Book\nauthor: Author\n".to_owned();
    if let Some(collection) = collection {
        yaml.push_str(&format!("belongs-to-collection: {collection}\n"));
    }
    if let Some(position) = position {
        yaml.push_str(&format!("group-position: {position}\n"));
    }
    yaml.push_str("---\n");
    fs::write(dir.join("metadata.yaml"), yaml).unwrap();
}

fn write_edition_manifest(dir: &std::path::Path, edition: &EditionManifest) {
    let folder = dir.join(".iriebook/translation");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("edition.json"),
        serde_json::to_string_pretty(edition).unwrap(),
    )
    .unwrap();
}

#[test]
fn registered_original_composes_identity_and_request() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    write_book(&folder, Some("Saga"), Some(2));
    let source = TranslationStore::initialize_source(&folder.join("book.md")).unwrap();

    let context = for_book(&folder.join("book.md"), Default::default()).unwrap();

    assert_eq!(
        context.identity,
        PublicationIdentity::Original {
            source_id: source.source_id
        }
    );
    assert_eq!(
        context.series_request(),
        SeriesRequest::Registered {
            book_path: folder.join("book.md"),
            collection: "Saga".to_owned(),
            position: 2,
            identity: SeriesIdentity::Original {
                source_id: source.source_id
            },
        }
    );
}

#[test]
fn registered_edition_composes_target_language_and_request() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    write_book(&folder, Some("Saga"), Some(2));
    let mut edition = EditionManifest::new(SourceId::new(), "Edition", "en", "ro").unwrap();
    edition.manuscript = "book.md".to_owned();
    TranslationStore::create_edition(&folder, &edition).unwrap();

    let context = for_book(&folder.join("book.md"), Default::default()).unwrap();

    assert_eq!(
        context.identity,
        PublicationIdentity::Edition {
            edition_id: edition.edition_id,
            source_id: edition.source_id,
            target_language: LanguageTag::parse("ro").unwrap(),
        }
    );
    assert_eq!(
        context.series_request(),
        SeriesRequest::Registered {
            book_path: folder.join("book.md"),
            collection: "Saga".to_owned(),
            position: 2,
            identity: SeriesIdentity::Edition {
                edition_id: edition.edition_id,
                source_id: edition.source_id,
                target_language: LanguageTag::parse("ro").unwrap(),
            },
        }
    );
}

#[test]
fn legacy_collection_book_is_unregistered() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    write_book(&folder, Some("Saga"), Some(2));

    let context = for_book(&folder.join("book.md"), Default::default()).unwrap();

    assert_eq!(context.identity, PublicationIdentity::Unregistered);
    assert_eq!(
        context.series_request(),
        SeriesRequest::Unregistered {
            book_path: folder.join("book.md"),
            collection: "Saga".to_owned(),
            position: 2,
        }
    );
}

#[test]
fn registered_book_without_series_fields_is_not_in_series() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    write_book(&folder, None, Some(2));
    let source = TranslationStore::initialize_source(&folder.join("book.md")).unwrap();

    let context = for_book(&folder.join("book.md"), Default::default()).unwrap();

    assert_eq!(
        context.identity,
        PublicationIdentity::Original {
            source_id: source.source_id
        }
    );
    assert_eq!(context.series_request(), SeriesRequest::NotInSeries);
}

#[test]
fn both_manifests_fail_composition() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    write_book(&folder, Some("Saga"), Some(2));
    let source = TranslationStore::initialize_source(&folder.join("book.md")).unwrap();
    let edition = EditionManifest {
        format_version: TRANSLATION_FORMAT_VERSION,
        edition_id: crate::utilities::translation::EditionId::new(),
        source_id: source.source_id,
        name: "Edition".to_owned(),
        source_language: LanguageTag::parse("en").unwrap(),
        target_language: LanguageTag::parse("ro").unwrap(),
        manuscript: "book.md".to_owned(),
    };
    write_edition_manifest(&folder, &edition);

    let error = for_book(&folder.join("book.md"), Default::default()).unwrap_err();

    assert!(error.to_string().contains("Conflicting source and edition"));
}

#[test]
fn malformed_current_manifest_fails_composition() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    write_book(&folder, Some("Saga"), Some(2));
    let manifest = folder.join(".iriebook/translation/edition.json");
    fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    fs::write(manifest, "{not json").unwrap();

    let error = for_book(&folder.join("book.md"), Default::default()).unwrap_err();

    assert!(
        error
            .to_string()
            .contains("Malformed or conflicted translation manifest")
    );
}

#[test]
fn series_request_is_derived_on_access_not_stored() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    write_book(&folder, Some("Saga"), Some(2));
    let source = TranslationStore::initialize_source(&folder.join("book.md")).unwrap();
    let mut context = for_book(&folder.join("book.md"), Default::default()).unwrap();

    assert!(matches!(
        context.series_request(),
        SeriesRequest::Registered {
            identity: SeriesIdentity::Original { .. },
            ..
        }
    ));

    context.identity = PublicationIdentity::Unregistered;
    assert_eq!(
        context.series_request(),
        SeriesRequest::Unregistered {
            book_path: folder.join("book.md"),
            collection: "Saga".to_owned(),
            position: 2,
        }
    );
    assert_eq!(
        PublicationIdentity::Original {
            source_id: source.source_id
        }
        .series_identity(),
        Some(SeriesIdentity::Original {
            source_id: source.source_id
        })
    );
}
