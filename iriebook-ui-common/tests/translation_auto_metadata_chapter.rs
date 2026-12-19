//! The Metadata chapter participates in AI drafting, but a generated metadata
//! draft is never auto-accepted: accepting it publishes `metadata.yaml`,
//! `blurb.md`, `copyright.txt` and `cover.yaml`, so a person still reviews it.

use iriebook::{
    engines::translation::contracts::SourceStructures,
    managers::{
        edition_manager::{CreateEditionRequest, EditionManager},
        editorial_drafts::EditorialDraftManager,
        editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks,
        source_structure::SourceStructureManager,
    },
    resource_access::{
        translation_connections::{ConnectionRecord, CredentialVault, TranslationConnections},
        translation_providers::ProviderKind,
    },
    utilities::{
        editorial::AcceptanceState, editorial_drafts::ChapterEdit, translation_chapters::ChapterId,
    },
};
use iriebook_ui_common::{
    editorial_sessions::{EditorialIntent, EditorialSessions},
    translation_auto::{AutoTranslationIntent, AutoTranslationRequest, TranslationAutoService},
    translation_generation::{TranslationGenerationService, production_manager},
};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

#[derive(Default)]
struct MemoryVault(Mutex<std::collections::HashMap<String, String>>);

impl CredentialVault for MemoryVault {
    fn store(&self, account: &str, secret: &str) -> Result<(), String> {
        self.0.lock().unwrap().insert(account.into(), secret.into());
        Ok(())
    }

    fn retrieve(&self, account: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(account).cloned())
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        self.0.lock().unwrap().remove(account);
        Ok(())
    }
}

struct Fixture {
    _root: TempDir,
    library: std::path::PathBuf,
    manuscript: std::path::PathBuf,
    edition: std::path::PathBuf,
    sessions: Arc<EditorialSessions>,
    auto: Arc<TranslationAutoService>,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let book = root.path().join("novel");
        std::fs::create_dir_all(&book).unwrap();
        let source = book.join("original.md");
        std::fs::write(
            &source,
            "## One\nFirst chapter source.\n\n## Two\nSecond chapter source.\n",
        )
        .unwrap();
        std::fs::write(
            book.join("metadata.yaml"),
            "title: Rebeliunea\nauthor: Andrei\n",
        )
        .unwrap();
        std::fs::write(book.join("blurb.md"), "[justify] Un text.\n").unwrap();
        std::fs::write(
            book.join("cover.yaml"),
            "# Custom cover variables for this book.\nVolumeDisplay: CARTEA I\n",
        )
        .unwrap();
        let created = EditionManager::create_edition(
            &source,
            CreateEditionRequest {
                folder_name: Some("english".into()),
                name: "English".into(),
                source_language: "ro".into(),
                target_language: "en".into(),
            },
        )
        .unwrap();
        let edition = created.manuscript_path.parent().unwrap().to_path_buf();

        let editorial = Arc::new(EditorialManager::default());
        let drafts = Arc::new(EditorialDraftManager::new(editorial.clone()));
        let structures = Arc::new(SourceStructureManager::new(
            drafts.clone(),
            Arc::new(SourceStructures),
        ));
        let locks = Arc::new(ChapterGenerationLocks::new());
        let sessions = Arc::new(EditorialSessions::with_managers(
            root.path().to_path_buf(),
            editorial.clone(),
            drafts,
            structures,
            locks.clone(),
        ));
        // Opening is what adds/allocates the metadata chapter for the edition.
        sessions.open(&edition).unwrap();

        let connections_root = root.path().join("machine");
        std::fs::create_dir(&connections_root).unwrap();
        let connections = Arc::new(TranslationConnections::with_vault(
            connections_root,
            Arc::new(MemoryVault::default()),
        ));
        let settings = connections.load().unwrap();
        let mut updated = settings.clone();
        let mut record = ConnectionRecord::new("Offline", ProviderKind::Deterministic);
        record.model = "deterministic/echo".into();
        updated.connections.push(record.clone());
        updated.roles.translator = Some(record.id);
        connections.save(&settings, &updated).unwrap();

        let generation = Arc::new(TranslationGenerationService::new(
            production_manager(editorial, locks),
            connections,
        ));
        let auto = Arc::new(TranslationAutoService::new(generation, sessions.clone()));

        let library = root.path().to_path_buf();
        Self {
            _root: root,
            library,
            manuscript: created.manuscript_path,
            edition,
            sessions,
            auto,
        }
    }

    fn book(&self) -> String {
        self.manuscript.to_string_lossy().into_owned()
    }

    fn library(&self) -> String {
        self.library.to_string_lossy().into_owned()
    }

    fn metadata(&self) -> ChapterId {
        self.sessions
            .open(&self.edition)
            .unwrap()
            .saved
            .state
            .metadata
            .as_ref()
            .expect("the fixture edition has a metadata chapter")
            .id
    }

    fn metadata_working(&self) -> String {
        self.sessions
            .open(&self.edition)
            .unwrap()
            .saved
            .metadata
            .as_ref()
            .expect("the fixture edition has a metadata chapter")
            .working
            .clone()
    }

    fn book_request(&self, include_existing: bool) -> AutoTranslationRequest {
        AutoTranslationRequest {
            book_path: self.book(),
            library_path: self.library(),
            intent: AutoTranslationIntent::TranslateRemaining { include_existing },
        }
    }

    fn draft_request(&self, chapter: String) -> AutoTranslationRequest {
        AutoTranslationRequest {
            book_path: self.book(),
            library_path: self.library(),
            intent: AutoTranslationIntent::DraftChapter { chapter },
        }
    }
}

#[test]
fn a_book_wide_preview_includes_the_untranslated_metadata_chapter() {
    let fixture = Fixture::new();
    let metadata_id = fixture.metadata().to_string();
    let preview = fixture.auto.preview(&fixture.book_request(false)).unwrap();

    assert_eq!(preview.total_chapters, 3, "{preview:?}");
    assert_eq!(preview.candidates, 3, "{preview:?}");
    assert_eq!(preview.needs_plan, 3, "{preview:?}");
    let metadata = preview
        .chapters
        .iter()
        .find(|chapter| chapter.id == metadata_id)
        .expect("the metadata chapter must be in the auto-translation plan");
    assert_eq!(metadata.heading.as_deref(), Some("Metadata"));
    assert_eq!(metadata.action, "plan", "{metadata:?}");
    assert_eq!(metadata.acceptance, "not_accepted", "{metadata:?}");
    assert!(
        !metadata.has_text,
        "the untouched source projection is not translated text: {metadata:?}"
    );
    assert!(!metadata.source_empty);
}

#[tokio::test]
async fn a_book_wide_run_drafts_metadata_and_never_accepts_it() {
    let fixture = Fixture::new();
    let metadata_id = fixture.metadata();
    // A human draft must be overwritten only because this run opted in.
    let view = fixture.sessions.open(&fixture.edition).unwrap();
    let human = fixture
        .metadata_working()
        .replace("Rebeliunea", "Draft uman");
    let settlement = fixture
        .sessions
        .settle(
            view.saved.state.edition_id,
            view.checkpoint.revision,
            Some(ChapterEdit {
                id: metadata_id,
                text: human,
            }),
            EditorialIntent::Save,
        )
        .unwrap();
    assert!(settlement.operation_error.is_none());

    let (sender, receiver) = tokio::sync::oneshot::channel();
    fixture
        .auto
        .start(
            fixture.book_request(true),
            Arc::new(|_| {}),
            Box::new(move |result| {
                let _ = sender.send(result);
            }),
        )
        .unwrap();
    let outcome = receiver.await.unwrap().unwrap();
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.accepted_count, 2, "{outcome:?}");
    assert_eq!(outcome.applied_count, 1, "{outcome:?}");
    assert!(
        outcome
            .applied
            .iter()
            .any(|result| result.chapter == metadata_id.to_string()),
        "the metadata draft must be reported as applied: {outcome:?}"
    );
    assert!(
        outcome
            .accepted
            .iter()
            .all(|result| result.chapter != metadata_id.to_string()),
        "a generated metadata draft must never be reported as accepted: {outcome:?}"
    );

    let view = fixture.sessions.open(&fixture.edition).unwrap();
    let metadata = view.saved.state.metadata.as_ref().unwrap();
    assert_ne!(
        metadata.acceptance_state(),
        AcceptanceState::Current,
        "the metadata draft still needs a person to accept it"
    );
    assert_eq!(
        view.saved.metadata.as_ref().unwrap().working,
        view.saved.metadata.as_ref().unwrap().source,
        "the deterministic draft replaces the opted-in human draft with the source projection"
    );
    assert!(
        view.saved
            .state
            .chapters
            .iter()
            .all(|chapter| chapter.acceptance_state() == AcceptanceState::Current),
        "manuscript chapters still complete normally"
    );
}

#[tokio::test]
async fn a_scoped_metadata_draft_runs_only_that_chapter_and_stays_unaccepted() {
    let fixture = Fixture::new();
    let metadata_id = fixture.metadata().to_string();
    let preview = fixture
        .auto
        .preview(&fixture.draft_request(metadata_id.clone()))
        .unwrap();
    assert_eq!(preview.total_chapters, 1, "{preview:?}");
    assert_eq!(preview.candidates, 1, "{preview:?}");
    assert_eq!(preview.chapters[0].id, metadata_id);

    let (sender, receiver) = tokio::sync::oneshot::channel();
    fixture
        .auto
        .start(
            fixture.draft_request(metadata_id.clone()),
            Arc::new(|_| {}),
            Box::new(move |result| {
                let _ = sender.send(result);
            }),
        )
        .unwrap();
    let outcome = receiver.await.unwrap().unwrap();
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.applied_count, 1, "{outcome:?}");
    assert_eq!(outcome.accepted_count, 0, "{outcome:?}");
    let view = fixture.sessions.open(&fixture.edition).unwrap();
    assert_ne!(
        view.saved
            .state
            .metadata
            .as_ref()
            .unwrap()
            .acceptance_state(),
        AcceptanceState::Current
    );
}
