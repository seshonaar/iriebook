use super::*;
use crate::utilities::translation::{EditionManifest, SourceProject, TRANSLATION_FORMAT_VERSION};
use std::fs;
use tempfile::TempDir;

fn workspace() -> TempDir {
    TempDir::new().unwrap()
}

fn original(root: &Path, name: &str, source_id: SourceId) -> PathBuf {
    let folder = root.join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("manuscript.md"), "# Book\n").unwrap();
    fs::write(folder.join("metadata.yaml"), "title: Same title\n").unwrap();
    let project = SourceProject {
        format_version: TRANSLATION_FORMAT_VERSION,
        source_id,
        manuscript: "manuscript.md".into(),
    };
    let state = folder.join(".iriebook/translations");
    fs::create_dir_all(&state).unwrap();
    fs::write(
        state.join("project.json"),
        serde_json::to_vec(&project).unwrap(),
    )
    .unwrap();
    folder
}

fn edition(root: &Path, name: &str, edition_id: EditionId, source_id: SourceId) -> PathBuf {
    let folder = root.join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("manuscript.md"), "# Book\n").unwrap();
    let mut manifest = EditionManifest::new(source_id, "Book", "ro", "en").unwrap();
    manifest.edition_id = edition_id;
    TranslationStore::create_edition(&folder, &manifest).unwrap();
    folder
}

#[test]
fn locates_original_and_edition_by_identity() {
    let temp = workspace();
    let root = temp.path();
    let source_id = SourceId::new();
    let source = original(root, "source", source_id);
    let edition_id = EditionId::new();
    let edition = edition(root, "edition", edition_id, source_id);

    let locator = WorkspaceSourceFolderLocator;
    let located = locator
        .locate(root, SourceLocatorKey::Original(source_id))
        .unwrap();
    assert_eq!(located.book_folder, fs::canonicalize(&source).unwrap());
    assert_eq!(
        located.manuscript,
        located.book_folder.join("manuscript.md")
    );
    assert_eq!(located.identity, SourceLocatorKey::Original(source_id));
    assert!(located.source_language.is_none());

    let located = locator
        .locate(root, SourceLocatorKey::Edition(edition_id))
        .unwrap();
    assert_eq!(located.book_folder, fs::canonicalize(&edition).unwrap());
    assert_eq!(located.source_language.unwrap().as_str(), "en");
}

#[test]
fn missing_identity_is_not_title_or_path_matching() {
    let temp = workspace();
    let root = temp.path();
    original(root, "source", SourceId::new());
    let missing = SourceId::new();
    assert_eq!(
        WorkspaceSourceFolderLocator
            .locate(root, SourceLocatorKey::Original(missing))
            .unwrap_err(),
        SourceLocatorError::Missing {
            key: SourceLocatorKey::Original(missing),
        }
    );
}

#[test]
fn duplicate_identity_is_ambiguous_with_paths() {
    let temp = workspace();
    let root = temp.path();
    let source_id = SourceId::new();
    let first = original(root, "first", source_id);
    let second = original(root, "second", source_id);
    let mut paths = vec![
        fs::canonicalize(first).unwrap(),
        fs::canonicalize(second).unwrap(),
    ];
    paths.sort();
    assert_eq!(
        WorkspaceSourceFolderLocator
            .locate(root, SourceLocatorKey::Original(source_id))
            .unwrap_err(),
        SourceLocatorError::Ambiguous {
            key: SourceLocatorKey::Original(source_id),
            paths,
        }
    );
}

#[test]
fn conflicting_source_and_edition_manifests_are_typed() {
    let temp = workspace();
    let root = temp.path();
    let source_id = SourceId::new();
    let folder = original(root, "both", source_id);
    let mut manifest = EditionManifest::new(source_id, "Book", "ro", "en").unwrap();
    let edition_id = EditionId::new();
    manifest.edition_id = edition_id;
    manifest.validate().unwrap();
    let state = folder.join(".iriebook/translation");
    fs::create_dir_all(&state).unwrap();
    fs::write(
        state.join("edition.json"),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();

    for key in [
        SourceLocatorKey::Original(source_id),
        SourceLocatorKey::Edition(edition_id),
    ] {
        assert_eq!(
            WorkspaceSourceFolderLocator.locate(root, key).unwrap_err(),
            SourceLocatorError::ConflictingManifests {
                path: fs::canonicalize(&folder).unwrap(),
            }
        );
    }
}

#[test]
fn malformed_manifest_is_unparseable() {
    let temp = workspace();
    let root = temp.path();
    let folder = original(root, "source", SourceId::new());
    let path = folder.join(".iriebook/translations/project.json");
    fs::write(&path, "not json").unwrap();
    assert_eq!(
        WorkspaceSourceFolderLocator
            .locate(root, SourceLocatorKey::Original(SourceId::new()))
            .unwrap_err(),
        SourceLocatorError::UnparseableManifest {
            path: fs::canonicalize(path).unwrap(),
        }
    );
}

#[test]
fn missing_workspace_is_a_traversal_failure() {
    let temp = workspace();
    let missing = temp.path().join("missing");
    assert_eq!(
        WorkspaceSourceFolderLocator
            .locate(&missing, SourceLocatorKey::Original(SourceId::new()))
            .unwrap_err(),
        SourceLocatorError::TraversalFailure { path: missing }
    );
}
