//! Source-freshness surface journeys: the projection is read-only, planning persists
//! only a planned operation, and retirement goes through the open editor checkpoint.

use iriebook::managers::translation_source_update::TranslationSourceUpdateManager;
use iriebook::{
    managers::{
        editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks, source_structure::SourceStructureManager,
    },
    resource_access::{
        translation_connections::{ConnectionRecord, ConnectionSettings, TranslationConnections},
        translation_providers::ProviderKind,
        translation_store::TranslationStore,
    },
    utilities::translation::EditionManifest,
};
use iriebook_test_support::ScriptedProvider;
use iriebook_ui_common::{
    editorial_commands as api,
    editorial_sessions::EditorialSessions,
    translation_source_update::{
        SourceRetirementRequest, SourceUpdateAdvanceRequest, SourceUpdateApplyRequest,
        SourceUpdateResolutionRequest, SourceUpdateStartRequest, TranslationSourceUpdateService,
    },
};
use std::{fs, path::PathBuf, sync::Arc};
use tempfile::TempDir;

const SOURCE: &str = "## One\nAlpha source.\n\n## Two\nBeta source.\n";
struct Fixture {
    _root: TempDir,
    library: PathBuf,
    source: PathBuf,
    edition: PathBuf,
    book: PathBuf,
    editor: Arc<EditorialManager>,
    manager: Arc<TranslationSourceUpdateManager>,
    sessions: Arc<EditorialSessions>,
    connections: Arc<TranslationConnections>,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let library = root.path().join("library");
        fs::create_dir(&library).unwrap();
        let book_folder = library.join("book");
        fs::create_dir(&book_folder).unwrap();
        let source = book_folder.join("source.md");
        fs::write(&source, SOURCE).unwrap();
        let identity = TranslationStore::initialize_source(&source).unwrap();
        let edition = library.join("english");
        fs::create_dir(&edition).unwrap();
        let book = edition.join("manuscript.md");
        fs::write(&book, "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(identity.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        let editor = Arc::new(EditorialManager::default());
        editor.initialize(&source, &edition).unwrap();
        let one = editor.open(&edition).unwrap().state.chapters[0].id;
        let two = editor.open(&edition).unwrap().state.chapters[1].id;
        let drafts = Arc::new(EditorialDraftManager::new(editor.clone()));
        let mut checkpoint = drafts.start(&edition).unwrap();
        checkpoint = drafts
            .edit(&edition, &checkpoint, one, "Alpha translation.\r\n")
            .unwrap();
        checkpoint = drafts
            .edit(&edition, &checkpoint, two, "Beta translation.\r\n")
            .unwrap();
        checkpoint = drafts.flush(&edition, &checkpoint).unwrap();
        checkpoint = drafts.accept(&edition, &checkpoint, one).unwrap();
        drafts.accept(&edition, &checkpoint, two).unwrap();
        let structures = Arc::new(SourceStructureManager::new(
            drafts.clone(),
            Arc::new(iriebook::engines::translation::contracts::SourceStructures),
        ));
        let locks = Arc::new(ChapterGenerationLocks::new());
        let sessions = Arc::new(EditorialSessions::with_managers(
            library.clone(),
            editor.clone(),
            drafts,
            structures,
            locks.clone(),
        ));
        let manager = iriebook_ui_common::translation_source_update::production_manager(
            editor.clone(),
            locks,
        );
        let connections = Arc::new(TranslationConnections::new(root.path().join("connections")));
        let mut settings = ConnectionSettings::default();
        let mut record = ConnectionRecord::new("Offline", ProviderKind::Deterministic);
        record.model = "deterministic/echo".into();
        settings.roles.translator = Some(record.id);
        settings.connections.push(record);
        connections
            .save(&ConnectionSettings::default(), &settings)
            .unwrap();
        Self {
            _root: root,
            library,
            source,
            edition,
            book,
            editor,
            manager,
            sessions,
            connections,
        }
    }

    fn service(&self) -> TranslationSourceUpdateService {
        TranslationSourceUpdateService::new(
            self.manager.clone(),
            iriebook_ui_common::translation_source_update::production_coverage(self.editor.clone()),
            self.sessions.clone(),
            self.connections.clone(),
        )
    }

    fn book_path(&self) -> String {
        self.book.to_string_lossy().into_owned()
    }

    fn library_path(&self) -> String {
        self.library.to_string_lossy().into_owned()
    }

    /// Change One, delete Two from the observed structure, and adopt explicitly. One becomes
    /// active and stale; Two becomes retained with its old evidence.
    fn stale_and_retained(&self) -> api::EditorWorkspace {
        let opened = api::open(&self.sessions, &self.book_path()).unwrap();
        let one = opened.chapters[0].id;
        fs::write(&self.source, "## One\nAlpha revised.\n").unwrap();
        let reviewed = api::apply(
            &self.sessions,
            api::EditorRequest {
                edition_id: opened.edition_id,
                expected_revision: opened.revision,
                action: api::EditorAction::Refresh,
            },
        )
        .unwrap();
        api::apply(
            &self.sessions,
            api::EditorRequest {
                edition_id: reviewed.edition_id,
                expected_revision: reviewed.revision,
                action: api::EditorAction::Adopt {
                    review_id: reviewed.review.as_ref().unwrap().id,
                    assignments: vec![api::EditorAssignment {
                        section_index: 0,
                        previous: Some(one),
                    }],
                },
            },
        )
        .unwrap()
    }
}

#[test]
fn coverage_projection_shows_stale_changes_and_retained_chapters() {
    let f = Fixture::new();
    let workspace = f.stale_and_retained();
    let service = f.service();
    let view = service.view(&f.book_path()).unwrap();
    assert_eq!(view.stale_count, 1);
    assert_eq!(view.affected_count, 1);
    assert_eq!(view.retained_count, 1);
    assert_eq!(view.retired_count, 0);
    let one = view
        .chapters
        .iter()
        .find(|chapter| chapter.chapter == workspace.chapters[0].id.to_string())
        .unwrap();
    assert_eq!(one.status, "stale");
    assert!(one.affected);
    assert!(!one.can_retire);
    assert!(!one.can_restore);
    assert_eq!(one.unresolved_count, 1);
    assert_eq!(one.changes.len(), 1);
    assert_eq!(one.changes[0].kind, "replace");
    assert!(one.changes[0].old_text.contains("Alpha source."));
    assert!(one.changes[0].new_text.contains("Alpha revised."));
    assert!(!one.changes[0].resolved);
    let two = view
        .chapters
        .iter()
        .find(|chapter| chapter.chapter == workspace.chapters[1].id.to_string())
        .unwrap();
    assert!(two.retained);
    assert!(!two.retired);
    assert!(!two.affected);
    assert!(two.can_retire);
    assert!(!two.can_restore);
}

#[test]
fn retirement_and_restore_use_the_open_editor_checkpoint() {
    let f = Fixture::new();
    let workspace = f.stale_and_retained();
    let two = workspace.chapters[1].id;
    let service = f.service();
    let retired = service
        .set_retired(
            &f.book_path(),
            SourceRetirementRequest {
                edition_id: workspace.edition_id,
                expected_revision: workspace.revision,
                chapter: two.to_string(),
                retired: true,
            },
        )
        .unwrap();
    assert!(retired.chapters[1].retired);
    assert!(
        !fs::read_to_string(&f.book)
            .unwrap()
            .contains("Beta translation")
    );
    let view = service.view(&f.book_path()).unwrap();
    assert_eq!(view.retired_count, 1);
    assert!(
        view.chapters
            .iter()
            .any(|chapter| chapter.chapter == two.to_string() && chapter.retired)
    );

    let restored = service
        .set_retired(
            &f.book_path(),
            SourceRetirementRequest {
                edition_id: retired.edition_id,
                expected_revision: retired.revision,
                chapter: two.to_string(),
                retired: false,
            },
        )
        .unwrap();
    assert!(!restored.chapters[1].retired);
    assert!(
        fs::read_to_string(&f.book)
            .unwrap()
            .contains("Beta translation")
    );
}

#[test]
fn retirement_persists_checkpoint_for_the_next_refresh() {
    let f = Fixture::new();
    let workspace = f.stale_and_retained();
    let two = workspace.chapters[1].id;
    let service = f.service();
    let retired = service
        .set_retired(
            &f.book_path(),
            SourceRetirementRequest {
                edition_id: workspace.edition_id,
                expected_revision: workspace.revision,
                chapter: two.to_string(),
                retired: true,
            },
        )
        .unwrap();
    // This is the native F3 regression: the store must learn the new checkpoint, not
    // only the in-memory session, or prepare_refresh refuses the next observation.
    let refreshed = api::apply(
        &f.sessions,
        api::EditorRequest {
            edition_id: retired.edition_id,
            expected_revision: retired.revision,
            action: api::EditorAction::Refresh,
        },
    )
    .unwrap();
    assert_eq!(refreshed.checkpoint_id, retired.checkpoint_id);
    assert!(refreshed.chapters[1].retired);
}

#[tokio::test]
async fn proposal_review_applies_one_exact_edit_and_advances_coverage() {
    let f = Fixture::new();
    let workspace = f.stale_and_retained();
    let one = workspace.chapters[0].id;
    let service = f.service();
    let preview = service
        .preview(
            &f.book_path(),
            SourceUpdateStartRequest {
                chapter: one.to_string(),
                connection: None,
                library_path: f.library_path(),
            },
        )
        .unwrap();
    let operation = preview.operation.unwrap();
    let change = service
        .view(&f.book_path())
        .unwrap()
        .chapters
        .into_iter()
        .find(|chapter| chapter.chapter == one.to_string())
        .unwrap()
        .changes[0]
        .id
        .clone();
    let response = format!(
        r#"{{"edits":[{{"change":"{change}","action":"replace","target":"Alpha translation.\r\n","replacement":"Alpha revised translation.\r\n","rationale":"The source changed."}}]}}"#
    );
    f.manager
        .run(
            &f.edition,
            iriebook::utilities::chapter_operations::OperationId::try_from(operation.id.as_str())
                .unwrap(),
            &ScriptedProvider::new().succeed(response),
        )
        .await
        .unwrap();

    let proposal = service
        .proposal(&f.book_path(), &one.to_string())
        .unwrap()
        .expect("a current proposal");
    assert_eq!(proposal.operation, operation.id);
    assert_eq!(proposal.unresolved_count, 1);
    assert!(!proposal.can_advance);
    let change = &proposal.changes[0];
    assert_eq!(change.edit.as_ref().unwrap().target_state, "ready");
    assert_eq!(change.edit.as_ref().unwrap().navigation_start, Some(0));
    assert!(change.resolution.is_none());

    let applied = service
        .apply_edit(
            &f.book_path(),
            SourceUpdateApplyRequest {
                edition_id: workspace.edition_id,
                expected_revision: workspace.revision,
                operation: proposal.operation.clone(),
                edit: change.edit.as_ref().unwrap().id.clone(),
            },
        )
        .unwrap();
    assert_eq!(applied.state, "applied");
    let workspace = applied.workspace.unwrap();
    assert!(
        workspace.chapters[0]
            .text
            .contains("Alpha revised translation.")
    );
    let proposal = service
        .proposal(&f.book_path(), &one.to_string())
        .unwrap()
        .expect("proposal remains current until coverage advances");
    assert_eq!(proposal.resolved_count, 1);
    assert_eq!(proposal.stale_resolution_count, 0);
    assert!(proposal.can_advance);

    let _advanced = service
        .advance_coverage(
            &f.book_path(),
            SourceUpdateAdvanceRequest {
                edition_id: workspace.edition_id,
                expected_revision: workspace.revision,
                chapter: one.to_string(),
            },
        )
        .unwrap();
    assert!(
        service
            .proposal(&f.book_path(), &one.to_string())
            .unwrap()
            .is_none()
    );
    let coverage = service.view(&f.book_path()).unwrap();
    let one = coverage
        .chapters
        .iter()
        .find(|chapter| chapter.chapter == one.to_string())
        .unwrap();
    assert_eq!(one.status, "current");
    assert_eq!(one.unresolved_count, 0);
}

#[test]
fn manual_no_change_resolution_advances_after_the_working_snapshot_is_current() {
    let f = Fixture::new();
    let workspace = f.stale_and_retained();
    let one = workspace.chapters[0].id;
    let service = f.service();
    let change = service
        .view(&f.book_path())
        .unwrap()
        .chapters
        .into_iter()
        .find(|chapter| chapter.chapter == one.to_string())
        .unwrap()
        .changes[0]
        .id
        .clone();
    let resolved = service
        .resolve_manually(
            &f.book_path(),
            SourceUpdateResolutionRequest {
                edition_id: workspace.edition_id,
                expected_revision: workspace.revision,
                chapter: one.to_string(),
                change,
                kind: "no_change_needed".into(),
                rationale: "The source edit does not affect the translation.".into(),
            },
        )
        .unwrap();
    assert_eq!(resolved.chapters[0].text, workspace.chapters[0].text);
    let coverage = service.view(&f.book_path()).unwrap();
    let one_view = coverage
        .chapters
        .iter()
        .find(|chapter| chapter.chapter == one.to_string())
        .unwrap();
    assert_eq!(one_view.status, "stale");
    assert_eq!(one_view.unresolved_count, 0);
    assert_eq!(
        one_view.changes[0].resolution.as_deref(),
        Some("no_change_needed")
    );

    let advanced = service
        .advance_coverage(
            &f.book_path(),
            SourceUpdateAdvanceRequest {
                edition_id: resolved.edition_id,
                expected_revision: resolved.revision,
                chapter: one.to_string(),
            },
        )
        .unwrap();
    assert!(advanced.chapters[0].text.contains("Alpha translation."));
    let coverage = service.view(&f.book_path()).unwrap();
    assert_eq!(coverage.chapters[0].status, "current");
}

#[test]
fn retirement_refuses_pending_wording_before_it_changes_publication() {
    let f = Fixture::new();
    let workspace = f.stale_and_retained();
    let two = workspace.chapters[1].id;
    let edited = api::apply(
        &f.sessions,
        api::EditorRequest {
            edition_id: workspace.edition_id,
            expected_revision: workspace.revision,
            action: api::EditorAction::Edit {
                chapter_id: two,
                text: "Pending wording.\r\n".into(),
            },
        },
    )
    .unwrap();
    let service = f.service();
    let error = service
        .set_retired(
            &f.book_path(),
            SourceRetirementRequest {
                edition_id: edited.edition_id,
                expected_revision: edited.revision,
                chapter: two.to_string(),
                retired: true,
            },
        )
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Save or discard pending wording")
    );
    let opened = api::open(&f.sessions, &f.book_path()).unwrap();
    assert!(!opened.chapters[1].retired);
    assert_eq!(opened.chapters[1].text, "Pending wording.\r\n");
}

#[test]
fn preview_persists_one_planned_operation_without_running_it() {
    let f = Fixture::new();
    let workspace = f.stale_and_retained();
    let one = workspace.chapters[0].id;
    let service = f.service();
    let preview = service
        .preview(
            &f.book_path(),
            SourceUpdateStartRequest {
                chapter: one.to_string(),
                connection: None,
                library_path: f.library_path(),
            },
        )
        .unwrap();
    assert_eq!(preview.state, "planned");
    let operation = preview.operation.unwrap();
    assert_eq!(operation.status, "planned");
    assert!(operation.can_resume);
    assert!(operation.can_stop);
    assert_eq!(operation.chapter, one.to_string());
    assert_eq!(operation.total_batches, 1);
    assert_eq!(operation.completed_batches, 0);
    assert_eq!(preview.summary.unwrap().change_count, 1);
    let operations = service.operations(&f.book_path()).unwrap();
    assert_eq!(operations.len(), 1);
    assert_eq!(operations[0].id, operation.id);
}
