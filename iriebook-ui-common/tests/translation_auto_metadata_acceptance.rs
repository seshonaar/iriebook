//! Acceptance: the Metadata chapter joins AI drafting but never auto-accepts.
//!
//! The contract at `a263c32` has four observable promises:
//!
//!   * the Metadata chapter is a book-wide auto-translation candidate and its
//!     generation reads that chapter's own source;
//!   * a generated metadata draft is saved for review, scoped or book-wide;
//!   * a run that asks to accept still leaves metadata unaccepted, because
//!     metadata acceptance publishes `metadata.yaml`, `blurb.md`,
//!     `copyright.txt` and `cover.yaml`;
//!   * the explicit accept path is unchanged: it validates the draft and writes
//!     all four publication files.
//!
//! These rows work through the public auto-translation service and the shared
//! editorial session, then inspect the durable edition files. They do not rely
//! on the unit tests added with the feature.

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
    translation_auto::{
        AutoTranslationOutcomeView, AutoTranslationStartRequest, TranslationAutoService,
    },
    translation_generation::{TranslationGenerationService, production_manager},
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tempfile::TempDir;

/// Reader-facing source values that are unique to the metadata bundle, so a
/// draft made from a manuscript chapter cannot accidentally match them.
const SOURCE_TITLE: &str = "Titlu Sursa";
const SOURCE_AUTHOR: &str = "Autor Sursa";
const SOURCE_BLURB: &str = "BlurbSourceMarker";
const SOURCE_COPYRIGHT: &str = "CopyrightSourceMarker";
const SOURCE_COVER: &str = "VOLSOURCE";
const CHAPTER_MARKER: &str = "ManuscriptSourceMarker";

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
    library: PathBuf,
    manuscript: PathBuf,
    edition: PathBuf,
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
            format!("## Alpha\n{CHAPTER_MARKER} alpha.\n\n## Beta\n{CHAPTER_MARKER} beta.\n"),
        )
        .unwrap();
        std::fs::write(
            book.join("metadata.yaml"),
            format!("title: {SOURCE_TITLE}\nauthor: {SOURCE_AUTHOR}\n"),
        )
        .unwrap();
        std::fs::write(
            book.join("blurb.md"),
            format!("[justify] {SOURCE_BLURB}.\n"),
        )
        .unwrap();
        std::fs::write(book.join("copyright.txt"), format!("{SOURCE_COPYRIGHT}\n")).unwrap();
        std::fs::write(
            book.join("cover.yaml"),
            format!("# Custom cover variables for this book.\nVolumeDisplay: {SOURCE_COVER}\n"),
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
        // Opening allocates the metadata chapter for the edition.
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

    fn metadata_text(&self) -> (String, String) {
        let view = self.sessions.open(&self.edition).unwrap();
        let text = view
            .saved
            .metadata
            .as_ref()
            .expect("the fixture edition has metadata text");
        (text.source.clone(), text.working.clone())
    }

    fn metadata_acceptance(&self) -> AcceptanceState {
        self.sessions
            .open(&self.edition)
            .unwrap()
            .saved
            .state
            .metadata
            .as_ref()
            .expect("the fixture edition has a metadata chapter")
            .acceptance_state()
    }

    fn request(
        &self,
        include_existing: bool,
        chapter: Option<String>,
        accept: bool,
    ) -> AutoTranslationStartRequest {
        AutoTranslationStartRequest {
            book_path: self.book(),
            library_path: self.library(),
            include_existing,
            chapter,
            accept,
        }
    }

    fn save_metadata(&self, text: String) {
        let view = self.sessions.open(&self.edition).unwrap();
        let settlement = self
            .sessions
            .settle(
                view.saved.state.edition_id,
                view.checkpoint.revision,
                Some(ChapterEdit {
                    id: self.metadata(),
                    text,
                }),
                EditorialIntent::Save,
            )
            .unwrap();
        assert!(
            settlement.operation_error.is_none(),
            "{:?}",
            settlement.operation_error
        );
    }

    fn accept_metadata(&self) {
        let view = self.sessions.open(&self.edition).unwrap();
        self.sessions
            .accept(
                view.saved.state.edition_id,
                view.checkpoint.revision,
                self.metadata(),
            )
            .unwrap();
    }

    /// Bytes of the four publication inputs the metadata draft must not touch.
    fn publication_files(&self) -> Vec<(&'static str, Vec<u8>)> {
        ["metadata.yaml", "blurb.md", "copyright.txt", "cover.yaml"]
            .into_iter()
            .map(|name| (name, std::fs::read(self.edition.join(name)).unwrap()))
            .collect()
    }
}

async fn run(
    fixture: &Fixture,
    request: AutoTranslationStartRequest,
) -> AutoTranslationOutcomeView {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    fixture
        .auto
        .start(
            request,
            Arc::new(|_| {}),
            Box::new(move |result| {
                let _ = sender.send(result);
            }),
        )
        .unwrap();
    receiver.await.unwrap().unwrap()
}

fn assert_publication_files_unchanged(fixture: &Fixture, expected: &[(&str, Vec<u8>)]) {
    for (name, before) in expected {
        let after = std::fs::read(fixture.edition.join(name)).unwrap();
        assert_eq!(
            &after, before,
            "{name} must not change while a metadata draft is only drafted"
        );
    }
}

fn assert_draft_is_metadata_projection(fixture: &Fixture) {
    let (source, working) = fixture.metadata_text();
    assert!(
        working.contains(SOURCE_TITLE)
            && working.contains(SOURCE_BLURB)
            && working.contains(SOURCE_COVER),
        "the draft must come from the metadata source, not a manuscript chapter: {working}"
    );
    assert!(
        !working.contains(CHAPTER_MARKER),
        "a manuscript chapter must not leak into the metadata draft: {working}"
    );
    assert_eq!(
        working.trim(),
        source.trim(),
        "the offline translator echoes the metadata projection"
    );
}

#[test]
fn a_book_wide_preview_counts_the_metadata_chapter_as_a_candidate() {
    let fixture = Fixture::new();
    let metadata = fixture.metadata().to_string();
    let preview = fixture
        .auto
        .preview(&fixture.book(), &fixture.library(), false, None)
        .unwrap();

    assert_eq!(preview.total_chapters, 3, "{preview:?}");
    assert_eq!(preview.candidates, 3, "{preview:?}");
    assert_eq!(preview.needs_plan, 3, "{preview:?}");
    let row = preview
        .chapters
        .iter()
        .find(|chapter| chapter.id == metadata)
        .expect("the metadata chapter is a book-wide candidate");
    assert_eq!(row.heading.as_deref(), Some("Metadata"));
    assert_eq!(row.action, "plan", "{row:?}");
    assert_eq!(row.acceptance, "not_accepted", "{row:?}");
    assert!(
        !row.has_text,
        "an untranslated source projection is not a draft: {row:?}"
    );
    assert!(!row.source_empty, "{row:?}");
}

#[tokio::test]
async fn a_book_wide_run_drafts_metadata_and_never_accepts_it() {
    let fixture = Fixture::new();
    let metadata = fixture.metadata().to_string();
    let before = fixture.publication_files();
    assert_eq!(fixture.metadata_acceptance(), AcceptanceState::NotAccepted);

    let outcome = run(&fixture, fixture.request(false, None, true)).await;
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(
        outcome.accepted_count, 2,
        "manuscript acceptance is unchanged: {outcome:?}"
    );
    assert_eq!(outcome.applied_count, 1, "{outcome:?}");
    assert!(
        outcome
            .applied
            .iter()
            .any(|result| result.chapter == metadata),
        "the metadata draft is reported as applied: {outcome:?}"
    );
    assert!(
        outcome
            .accepted
            .iter()
            .all(|result| result.chapter != metadata),
        "the metadata draft must never be reported as accepted: {outcome:?}"
    );

    assert_eq!(
        fixture.metadata_acceptance(),
        AcceptanceState::NotAccepted,
        "a book-wide accept request still leaves metadata for a person"
    );
    assert_draft_is_metadata_projection(&fixture);
    assert_publication_files_unchanged(&fixture, &before);
    let view = fixture.sessions.open(&fixture.edition).unwrap();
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
async fn a_scoped_metadata_run_is_the_only_work_and_accept_true_is_still_not_acceptance() {
    let fixture = Fixture::new();
    let metadata = fixture.metadata().to_string();
    let before = fixture.publication_files();

    let preview = fixture
        .auto
        .preview(&fixture.book(), &fixture.library(), false, Some(&metadata))
        .unwrap();
    assert_eq!(preview.total_chapters, 1, "{preview:?}");
    assert_eq!(preview.candidates, 1, "{preview:?}");
    assert_eq!(preview.chapters[0].id, metadata);

    // The editor's Draft with AI sends accept=false, but the service must not
    // publish metadata files even if a caller asks to accept.
    let outcome = run(
        &fixture,
        fixture.request(false, Some(metadata.clone()), true),
    )
    .await;
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.accepted_count, 0, "{outcome:?}");
    assert_eq!(outcome.applied_count, 1, "{outcome:?}");
    assert_eq!(outcome.applied[0].chapter, metadata);
    assert_eq!(outcome.applied[0].state, "applied");
    assert_eq!(fixture.metadata_acceptance(), AcceptanceState::NotAccepted);
    assert_draft_is_metadata_projection(&fixture);
    assert_publication_files_unchanged(&fixture, &before);
}

#[tokio::test]
async fn a_human_metadata_draft_survives_unless_the_run_opts_in() {
    let fixture = Fixture::new();
    let metadata = fixture.metadata().to_string();
    let human = fixture
        .metadata_text()
        .1
        .replace(SOURCE_TITLE, "HumanDraftTitle");
    fixture.save_metadata(human.clone());
    let before = fixture.publication_files();

    let preview = fixture
        .auto
        .preview(&fixture.book(), &fixture.library(), false, None)
        .unwrap();
    let row = preview
        .chapters
        .iter()
        .find(|chapter| chapter.id == metadata)
        .expect("the edited metadata chapter stays in the plan");
    assert_eq!(row.action, "skip_existing", "{row:?}");
    assert!(row.has_text, "{row:?}");

    let outcome = run(&fixture, fixture.request(false, None, true)).await;
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.accepted_count, 2, "{outcome:?}");
    assert_eq!(outcome.applied_count, 0, "{outcome:?}");
    assert_eq!(
        outcome.total_candidates, 2,
        "the human metadata draft is not a candidate: {outcome:?}"
    );
    assert!(
        outcome
            .applied
            .iter()
            .all(|result| result.chapter != metadata),
        "the human metadata draft is not drafted over: {outcome:?}"
    );
    assert_eq!(
        fixture.metadata_text().1.trim(),
        human.trim(),
        "the human draft must be untouched"
    );
    assert_publication_files_unchanged(&fixture, &before);

    // Explicitly opting in may replace the draft, but still does not accept it.
    let outcome = run(&fixture, fixture.request(true, None, true)).await;
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.applied_count, 1, "{outcome:?}");
    assert_eq!(fixture.metadata_acceptance(), AcceptanceState::NotAccepted);
    assert_draft_is_metadata_projection(&fixture);
    assert_publication_files_unchanged(&fixture, &before);
}

#[tokio::test]
async fn accepting_the_metadata_draft_by_hand_still_publishes_all_four_files() {
    let fixture = Fixture::new();
    let metadata = fixture.metadata().to_string();
    let before = fixture.publication_files();

    let outcome = run(&fixture, fixture.request(true, Some(metadata), false)).await;
    assert_eq!(outcome.state, "completed", "{outcome:?}");
    assert_eq!(outcome.applied_count, 1, "{outcome:?}");
    assert_eq!(fixture.metadata_acceptance(), AcceptanceState::NotAccepted);
    assert_publication_files_unchanged(&fixture, &before);

    let translated = fixture
        .metadata_text()
        .1
        .replace(SOURCE_TITLE, "Translated Title")
        .replace(SOURCE_AUTHOR, "Translated Author")
        .replace(SOURCE_BLURB, "BlurbTranslated")
        .replace(SOURCE_COPYRIGHT, "CopyrightTranslated")
        .replace(SOURCE_COVER, "VOLTRANSLATED");
    fixture.save_metadata(translated);
    assert_publication_files_unchanged(&fixture, &before);

    fixture.accept_metadata();
    assert_eq!(
        fixture.metadata_acceptance(),
        AcceptanceState::Current,
        "manual acceptance remains the explicit publication step"
    );

    let metadata_yaml = std::fs::read_to_string(fixture.edition.join("metadata.yaml")).unwrap();
    assert!(
        metadata_yaml.contains("Translated Title"),
        "{metadata_yaml}"
    );
    assert!(
        metadata_yaml.contains("Translated Author"),
        "{metadata_yaml}"
    );
    let blurb = std::fs::read_to_string(fixture.edition.join("blurb.md")).unwrap();
    assert!(blurb.contains("BlurbTranslated"), "{blurb}");
    assert!(
        blurb.contains("[justify]"),
        "the rich-text marker is kept: {blurb}"
    );
    let copyright = std::fs::read_to_string(fixture.edition.join("copyright.txt")).unwrap();
    assert!(copyright.contains("CopyrightTranslated"), "{copyright}");
    let cover = std::fs::read_to_string(fixture.edition.join("cover.yaml")).unwrap();
    assert!(cover.contains("VOLTRANSLATED"), "{cover}");
}
