use super::*;
use crate::utilities::series::{
    SeriesCandidate, SeriesCandidateSet, SeriesDiscoveryIssue, SeriesIdentity, SeriesRegistration,
};
use crate::utilities::translation::{
    EditionId, EditionManifest, LanguageTag, SourceId, SourceProject, TRANSLATION_FORMAT_VERSION,
};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use uuid::Uuid;

fn source_id(value: u128) -> SourceId {
    SourceId::from_uuid(Uuid::from_u128(value))
}

fn edition_id(value: u128) -> EditionId {
    EditionId::from_uuid(Uuid::from_u128(value))
}

fn write_book(dir: &Path, title: &str, collection: Option<&str>, position: Option<u32>) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("book.md"), "# Book").unwrap();
    let mut yaml = format!("---\ntitle: {title}\nauthor: Author\n");
    if let Some(collection) = collection {
        yaml.push_str(&format!("belongs-to-collection: {collection}\n"));
    }
    if let Some(position) = position {
        yaml.push_str(&format!("group-position: {position}\n"));
    }
    yaml.push_str("---\n");
    fs::write(dir.join("metadata.yaml"), yaml).unwrap();
}

fn write_source_manifest(dir: &Path, id: SourceId) {
    let folder = dir.join(".iriebook/translations");
    fs::create_dir_all(&folder).unwrap();
    let project = SourceProject {
        format_version: TRANSLATION_FORMAT_VERSION,
        source_id: id,
        manuscript: "book.md".to_owned(),
    };
    fs::write(
        folder.join("project.json"),
        serde_json::to_string_pretty(&project).unwrap(),
    )
    .unwrap();
}

fn edition_manifest(id: EditionId, source: SourceId, target: &str) -> EditionManifest {
    EditionManifest {
        format_version: TRANSLATION_FORMAT_VERSION,
        edition_id: id,
        source_id: source,
        name: "Edition".to_owned(),
        source_language: LanguageTag::parse("en").unwrap(),
        target_language: LanguageTag::parse(target).unwrap(),
        manuscript: "book.md".to_owned(),
    }
}

fn write_edition_manifest(dir: &Path, edition: &EditionManifest) {
    let folder = dir.join(".iriebook/translation");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("edition.json"),
        serde_json::to_string_pretty(edition).unwrap(),
    )
    .unwrap();
}

fn candidate<'a>(set: &'a SeriesCandidateSet, folder: &str) -> &'a SeriesCandidate {
    set.candidates
        .iter()
        .find(|candidate| {
            candidate
                .book_path
                .parent()
                .and_then(Path::file_name)
                .and_then(|name| name.to_str())
                .is_some_and(|name| name == folder)
        })
        .unwrap_or_else(|| panic!("missing candidate {folder}"))
}

#[test]
fn discovers_original_edition_and_unregistered_candidates_without_policy() {
    let temp = TempDir::new().unwrap();
    write_book(
        &temp.path().join("original"),
        "Original",
        Some("Saga"),
        Some(1),
    );
    write_source_manifest(&temp.path().join("original"), source_id(1));
    write_book(
        &temp.path().join("edition"),
        "Edition",
        Some("Saga"),
        Some(1),
    );
    write_edition_manifest(
        &temp.path().join("edition"),
        &edition_manifest(edition_id(2), source_id(3), "ro"),
    );
    write_book(
        &temp.path().join("legacy"),
        "Legacy",
        Some("Other"),
        Some(2),
    );
    write_book(&temp.path().join("not-series"), "Not series", None, None);

    let set = WorkspaceSeriesCandidateProvider::new(temp.path().to_path_buf()).candidates();

    assert!(set.issues.is_empty(), "{:?}", set.issues);
    assert_eq!(set.candidates.len(), 3);
    assert!(matches!(
        &candidate(&set, "original").registration,
        SeriesRegistration::Registered(SeriesIdentity::Original { .. })
    ));
    assert!(matches!(
        &candidate(&set, "edition").registration,
        SeriesRegistration::Registered(SeriesIdentity::Edition {
            target_language,
            ..
        }) if target_language == &LanguageTag::parse("ro").unwrap()
    ));
    assert_eq!(
        candidate(&set, "legacy").registration,
        SeriesRegistration::Unregistered
    );
    assert_eq!(candidate(&set, "legacy").collection, "Other");
    assert_eq!(candidate(&set, "legacy").position, 2);
}

#[test]
fn both_manifests_are_a_typed_conflict() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("both");
    write_book(&folder, "Both", Some("Saga"), Some(1));
    write_source_manifest(&folder, source_id(1));
    write_edition_manifest(
        &folder,
        &edition_manifest(edition_id(2), source_id(1), "ro"),
    );

    let set = WorkspaceSeriesCandidateProvider::new(temp.path().to_path_buf()).candidates();

    assert!(
        set.candidates
            .iter()
            .all(|candidate| candidate.book_path.parent() != Some(folder.as_path()))
    );
    assert!(set.issues.iter().any(|issue| matches!(
        issue,
        SeriesDiscoveryIssue::ConflictingManifests { path } if path == &folder
    )));
}

#[test]
fn unparseable_metadata_is_an_issue_not_a_candidate() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("broken");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "---\ntitle: [unterminated\n---\n",
    )
    .unwrap();

    let set = WorkspaceSeriesCandidateProvider::new(temp.path().to_path_buf()).candidates();

    assert!(set.candidates.is_empty());
    assert!(set.issues.iter().any(|issue| matches!(
        issue,
        SeriesDiscoveryIssue::UnparseableMetadata { path }
            if path == &folder.join("metadata.yaml")
    )));
}

#[test]
fn non_utf8_metadata_is_unreadable() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("binary");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("metadata.yaml"), [0xff, 0xfe, 0xfd]).unwrap();

    let set = WorkspaceSeriesCandidateProvider::new(temp.path().to_path_buf()).candidates();

    assert!(set.candidates.is_empty());
    assert!(set.issues.iter().any(|issue| matches!(
        issue,
        SeriesDiscoveryIssue::UnreadableMetadata { path }
            if path == &folder.join("metadata.yaml")
    )));
}

#[test]
fn malformed_manifest_is_an_issue_and_never_falls_back_to_unregistered() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("bad-manifest");
    write_book(&folder, "Bad", Some("Saga"), Some(1));
    let manifest = folder.join(".iriebook/translation/edition.json");
    fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    fs::write(&manifest, "{not json").unwrap();

    let set = WorkspaceSeriesCandidateProvider::new(temp.path().to_path_buf()).candidates();

    assert!(set.candidates.is_empty());
    assert!(set.issues.iter().any(|issue| matches!(
        issue,
        SeriesDiscoveryIssue::UnparseableManifest { path } if path == &folder
    )));
}

#[test]
fn both_manifest_error_never_falls_back_to_the_readable_one() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("broken-edition");
    write_book(&folder, "Broken", Some("Saga"), Some(1));
    write_source_manifest(&folder, source_id(1));
    let manifest = folder.join(".iriebook/translation/edition.json");
    fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    fs::write(&manifest, "{not json").unwrap();

    let set = WorkspaceSeriesCandidateProvider::new(temp.path().to_path_buf()).candidates();

    assert!(set.candidates.is_empty());
    assert!(set.issues.iter().any(|issue| matches!(
        issue,
        SeriesDiscoveryIssue::UnparseableManifest { path } if path == &folder
    )));
}

#[test]
fn duplicate_identity_with_divergent_fields_is_a_conflict() {
    let temp = TempDir::new().unwrap();
    let first = temp.path().join("first");
    let second = temp.path().join("second");
    write_book(&first, "First", Some("Saga"), Some(1));
    write_book(&second, "Second", Some("Saga"), Some(2));
    let manifest = edition_manifest(edition_id(9), source_id(10), "ro");
    write_edition_manifest(&first, &manifest);
    write_edition_manifest(&second, &manifest);

    let set = WorkspaceSeriesCandidateProvider::new(temp.path().to_path_buf()).candidates();

    assert!(
        set.candidates
            .iter()
            .all(|candidate| candidate.registered_identity().is_none())
    );
    assert!(set.issues.iter().any(|issue| matches!(
        issue,
        SeriesDiscoveryIssue::DuplicateIdentityConflict { identity, paths }
            if matches!(identity, SeriesIdentity::Edition { edition_id: id, .. } if *id == edition_id(9))
                && paths.len() == 2
    )));
}

#[test]
fn exact_duplicate_candidates_are_removed_deterministically() {
    let candidate = SeriesCandidate {
        book_path: PathBuf::from("same/book.md"),
        collection: "Saga".to_owned(),
        position: 1,
        title: "Same".to_owned(),
        author: "Author".to_owned(),
        registration: SeriesRegistration::Registered(SeriesIdentity::Original {
            source_id: source_id(1),
        }),
    };
    let mut set = SeriesCandidateSet {
        candidates: vec![candidate.clone(), candidate],
        issues: Vec::new(),
    };
    resolve_duplicate_identities(&mut set);
    assert_eq!(set.candidates.len(), 1);
    assert!(set.issues.is_empty());
}

#[test]
fn traversal_failure_is_an_issue() {
    let temp = TempDir::new().unwrap();
    let missing = temp.path().join("missing");
    let set = WorkspaceSeriesCandidateProvider::new(missing.clone()).candidates();

    assert!(set.candidates.is_empty());
    assert!(set.issues.iter().any(|issue| matches!(
        issue,
        SeriesDiscoveryIssue::TraversalFailure { path } if path == &missing
    )));
}

#[test]
fn current_book_folder_root_scans_siblings() {
    let temp = TempDir::new().unwrap();
    let first = temp.path().join("first");
    let current = temp.path().join("current");
    write_book(&first, "First", Some("Saga"), Some(1));
    write_source_manifest(&first, source_id(1));
    write_book(&current, "Current", Some("Saga"), Some(2));
    write_source_manifest(&current, source_id(2));

    let set = WorkspaceSeriesCandidateProvider::new(current.clone()).candidates();

    assert_eq!(set.candidates.len(), 2);
    assert_eq!(candidate(&set, "first").title, "First");
    assert_eq!(candidate(&set, "current").title, "Current");
}

#[test]
fn io_error_classification_uses_typed_unreadable_cases() {
    let path = Path::new("candidate/metadata.yaml");
    let error = anyhow::Error::new(std::io::Error::new(
        std::io::ErrorKind::PermissionDenied,
        "denied",
    ));
    assert_eq!(
        metadata_issue(path, error),
        SeriesDiscoveryIssue::UnreadableMetadata {
            path: path.to_path_buf()
        }
    );

    let error = anyhow::Error::new(std::io::Error::new(
        std::io::ErrorKind::PermissionDenied,
        "denied",
    ));
    assert_eq!(
        manifest_issue(Path::new("candidate"), error),
        SeriesDiscoveryIssue::UnreadableManifest {
            path: PathBuf::from("candidate")
        }
    );
}
