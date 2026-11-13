use super::*;
use crate::{
    resource_access::{
        companion_target::{blurb_path, metadata_path},
        source_locator::WorkspaceSourceFolderLocator,
        translation_store::TranslationStore,
    },
    utilities::{companion_proposal::CompanionSourceIdentity, translation::EditionManifest},
};
use std::fs;
use tempfile::TempDir;

struct Fixture {
    workspace: TempDir,
    owner: PathBuf,
    source_folder: PathBuf,
    source_id: crate::utilities::translation::SourceId,
}

fn fixture() -> Fixture {
    let workspace = TempDir::new().unwrap();
    let root = workspace.path();
    let source_folder = root.join("original");
    fs::create_dir_all(&source_folder).unwrap();
    fs::write(source_folder.join("manuscript.md"), "# Original\n").unwrap();
    fs::write(metadata_path(&source_folder), "title: Original title\n").unwrap();
    fs::write(blurb_path(&source_folder), "Original blurb").unwrap();
    let project =
        TranslationStore::initialize_source(&source_folder.join("manuscript.md")).unwrap();

    let owner = root.join("edition");
    fs::create_dir_all(&owner).unwrap();
    fs::write(owner.join("manuscript.md"), "# Edition\n").unwrap();
    let manifest = EditionManifest::new(project.source_id, "Edition", "ro", "en").unwrap();
    TranslationStore::create_edition(&owner, &manifest).unwrap();
    fs::write(metadata_path(&owner), "title: Edition title\n").unwrap();

    Fixture {
        workspace,
        owner,
        source_folder,
        source_id: project.source_id,
    }
}

#[test]
fn opens_one_owner_and_source_context() {
    let fixture = fixture();
    let context = LocalCompanionBookContext::open(
        &fixture.owner,
        fixture.workspace.path(),
        &WorkspaceSourceFolderLocator,
    )
    .unwrap();

    assert_eq!(
        context.source_identity,
        CompanionSourceIdentity::Original {
            source_id: fixture.source_id
        }
    );
    assert_eq!(context.source_language.as_str(), "ro");
    assert_eq!(context.target_language.as_str(), "en");
    assert_eq!(
        context.title_target.edition_id().unwrap(),
        context.owner_edition
    );
    assert_eq!(
        context.blurb_target.edition_id().unwrap(),
        context.owner_edition
    );
    assert_eq!(
        context.store.owner_edition().unwrap(),
        context.owner_edition
    );
    assert_eq!(
        context
            .source
            .read_snapshot(context.title_target.target())
            .unwrap()
            .text,
        "Original title"
    );
    assert!(fixture.source_folder.is_dir());
}

#[test]
fn original_target_has_no_owner_edition() {
    let fixture = fixture();
    let error = LocalCompanionBookContext::open(
        &fixture.source_folder,
        fixture.workspace.path(),
        &WorkspaceSourceFolderLocator,
    )
    .unwrap_err();
    assert!(matches!(error, CompanionContextError::OwnerEditionMissing));
}

#[test]
fn missing_source_is_a_typed_locator_failure() {
    let workspace = TempDir::new().unwrap();
    let owner = workspace.path().join("edition");
    fs::create_dir_all(&owner).unwrap();
    fs::write(owner.join("manuscript.md"), "# Edition\n").unwrap();
    let manifest = EditionManifest::new(
        crate::utilities::translation::SourceId::new(),
        "Edition",
        "ro",
        "en",
    )
    .unwrap();
    TranslationStore::create_edition(&owner, &manifest).unwrap();

    let error =
        LocalCompanionBookContext::open(&owner, workspace.path(), &WorkspaceSourceFolderLocator)
            .unwrap_err();
    assert!(matches!(error, CompanionContextError::Locator(_)));
}
