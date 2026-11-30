use super::*;
use iriebook::{
    resource_access::{
        companion_target::{blurb_path, metadata_path},
        translation_connections::{ConnectionRecord, ConnectionSettings, TranslationConnections},
        translation_providers::ProviderKind,
        translation_store::TranslationStore,
    },
    utilities::translation::EditionManifest,
};
use std::{fs, path::Path};
use tempfile::TempDir;

struct Fixture {
    workspace: TempDir,
    owner_book: String,
    source_book: String,
}

fn fixture() -> Fixture {
    let workspace = TempDir::new().unwrap();
    let source = workspace.path().join("original");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("manuscript.md"), "# Original\n").unwrap();
    fs::write(metadata_path(&source), "title: Source title\n").unwrap();
    fs::write(blurb_path(&source), "Source blurb").unwrap();
    let project = TranslationStore::initialize_source(&source.join("manuscript.md")).unwrap();

    let owner = workspace.path().join("edition");
    fs::create_dir_all(&owner).unwrap();
    fs::write(owner.join("manuscript.md"), "# Edition\n").unwrap();
    let manifest = EditionManifest::new(project.source_id, "Edition", "ro", "en").unwrap();
    TranslationStore::create_edition(&owner, &manifest).unwrap();
    fs::write(metadata_path(&owner), "title: Edition title\nother: keep\n").unwrap();
    fs::write(blurb_path(&owner), "Edition blurb").unwrap();

    Fixture {
        workspace,
        owner_book: owner.join("manuscript.md").to_string_lossy().into_owned(),
        source_book: source.join("manuscript.md").to_string_lossy().into_owned(),
    }
}

fn service(connections: Arc<TranslationConnections>) -> CompanionTextService {
    CompanionTextService::new(connections, Arc::new(WorkspaceSourceFolderLocator))
}

fn empty_connections(workspace: &TempDir) -> Arc<TranslationConnections> {
    Arc::new(TranslationConnections::new(
        workspace.path().join("connections"),
    ))
}

#[test]
fn view_is_ready_for_an_original_source_and_one_owner_edition() {
    let fixture = fixture();
    let service = service(empty_connections(&fixture.workspace));
    let view = service.view(
        &fixture.owner_book,
        fixture.workspace.path().to_str().unwrap(),
    );

    assert!(matches!(view.owner, CompanionOwnerStateView::Ready { .. }));
    assert!(matches!(
        view.source_identity,
        Some(CompanionSourceIdentityView::Original { .. })
    ));
    assert!(matches!(
        view.title.state,
        CompanionTargetReadingStateView::Present { .. }
    ));
    assert!(matches!(
        view.blurb.state,
        CompanionTargetReadingStateView::Present { .. }
    ));
    assert!(view.proposals.is_empty());
    assert!(matches!(
        view.translator.state,
        CompanionTranslatorStateView::Missing
    ));
}

#[test]
fn original_source_is_not_an_apply_target() {
    let fixture = fixture();
    let service = service(empty_connections(&fixture.workspace));
    let view = service.view(
        &fixture.source_book,
        fixture.workspace.path().to_str().unwrap(),
    );
    assert!(matches!(
        view.owner,
        CompanionOwnerStateView::Unavailable {
            code: CompanionFailureCodeView::OwnerEditionMissing
        }
    ));
    assert!(matches!(
        view.title.state,
        CompanionTargetReadingStateView::Unavailable {
            code: CompanionFailureCodeView::OwnerEditionMissing
        }
    ));
}

#[test]
fn store_issue_is_typed_and_preserves_current_texts() {
    let fixture = fixture();
    let proposals = fixture
        .workspace
        .path()
        .join("edition/.iriebook/translation/companion/proposals");
    fs::create_dir_all(&proposals).unwrap();
    fs::write(proposals.join("corrupt.json"), "not json").unwrap();

    let service = service(empty_connections(&fixture.workspace));
    let view = service.view(
        &fixture.owner_book,
        fixture.workspace.path().to_str().unwrap(),
    );
    assert_eq!(
        view.store_issue,
        Some(CompanionFailureCodeView::StoreCorrupt)
    );
    assert!(view.proposals.is_empty());
    assert!(matches!(
        view.title.state,
        CompanionTargetReadingStateView::Present { .. }
    ));
}

#[test]
fn invalid_apply_id_returns_a_typed_action_failure() {
    let fixture = fixture();
    let service = service(empty_connections(&fixture.workspace));
    let result = service.apply(
        &fixture.owner_book,
        fixture.workspace.path().to_str().unwrap(),
        CompanionApplyRequestView {
            proposal_id: "not-a-uuid".into(),
            intent: CompanionApplyIntentView::Normal,
            confirmed_target: None,
        },
    );
    assert_eq!(
        result.failure.unwrap().code,
        CompanionFailureCodeView::InvalidProposalId
    );
    assert!(matches!(
        result.view.owner,
        CompanionOwnerStateView::Ready { .. }
    ));
}

#[test]
fn missing_rejection_is_a_typed_store_result() {
    let fixture = fixture();
    let service = service(empty_connections(&fixture.workspace));
    let result = service.reject(
        &fixture.owner_book,
        fixture.workspace.path().to_str().unwrap(),
        &CompanionProposalId::new().to_string(),
    );
    assert_eq!(
        result.failure.unwrap().code,
        CompanionFailureCodeView::StoreMissing
    );
    assert!(matches!(
        result.view.owner,
        CompanionOwnerStateView::Ready { .. }
    ));
}

#[test]
fn translator_role_is_presented_without_a_second_policy() {
    let fixture = fixture();
    let connections = empty_connections(&fixture.workspace);
    let current = connections.load().unwrap();
    let mut record = ConnectionRecord::new("Local", ProviderKind::Deterministic);
    record.model = "deterministic/echo".into();
    let mut updated: ConnectionSettings = current.clone();
    updated.connections.push(record.clone());
    updated.roles.translator = Some(record.id);
    connections.save(&current, &updated).unwrap();

    let service = service(connections);
    let view = service.view(
        &fixture.owner_book,
        fixture.workspace.path().to_str().unwrap(),
    );
    match view.translator.state {
        CompanionTranslatorStateView::Ready { name, model, .. } => {
            assert_eq!(name, "Local");
            assert_eq!(model, "deterministic/echo");
        }
        other => panic!("unexpected translator state: {other:?}"),
    }
}

#[test]
fn generation_without_a_translator_role_fails_before_dispatch() {
    let fixture = fixture();
    let service = service(empty_connections(&fixture.workspace));
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let result = runtime.block_on(service.generate(
        &fixture.owner_book,
        fixture.workspace.path().to_str().unwrap(),
        CompanionTargetView::Title,
    ));
    assert_eq!(
        result.failure.unwrap().code,
        CompanionFailureCodeView::TranslatorConnectionMissing
    );
    assert!(result.view.proposals.is_empty());
}

#[test]
fn view_never_writes_the_owner_target() {
    let fixture = fixture();
    let service = service(empty_connections(&fixture.workspace));
    let owner = Path::new(&fixture.owner_book).parent().unwrap();
    let before = fs::read(metadata_path(owner)).unwrap();
    let view = service.view(
        &fixture.owner_book,
        fixture.workspace.path().to_str().unwrap(),
    );
    assert!(matches!(
        view.source_identity,
        Some(CompanionSourceIdentityView::Original { .. })
    ));
    assert_eq!(fs::read(metadata_path(owner)).unwrap(), before);
}
