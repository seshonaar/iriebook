//! Independent open-path acceptance for automatic editorial-history retention.
//!
//! A clean open is the production trigger; this test uses the shared session surface rather
//! than the retention manager directly. Dirty work remains an explicit-resume decision.

use iriebook::{
    managers::generation_locks::ChapterGenerationLocks,
    resource_access::{editorial_store::EditorialStore, translation_store::TranslationStore},
    utilities::translation::EditionManifest,
};
use iriebook_ui_common::{editorial_commands as api, editorial_sessions::EditorialSessions};
use std::{fs, path::PathBuf, sync::Arc};

struct Fixture {
    root: tempfile::TempDir,
    book: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("novel/source.md");
        let book = root.path().join("novel/translations/en/manuscript.md");
        fs::create_dir_all(book.parent().unwrap()).unwrap();
        fs::write(&source, "## One\n\nSource text.\n").unwrap();
        fs::write(&book, "").unwrap();
        let identity = TranslationStore::initialize_source(&source).unwrap();
        TranslationStore::create_edition(
            book.parent().unwrap(),
            &EditionManifest::new(identity.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        Self { root, book }
    }

    fn sessions(&self) -> EditorialSessions {
        EditorialSessions::new(
            self.root.path().into(),
            Arc::new(ChapterGenerationLocks::new()),
        )
    }

    fn path(&self) -> &str {
        self.book.to_str().unwrap()
    }

    fn draft_count(&self) -> usize {
        fs::read_dir(self.book.parent().unwrap().join(".iriebook/translation/drafts"))
            .map(|entries| entries.count())
            .unwrap_or(0)
    }
}

#[test]
fn repeated_clean_opens_keep_history_bounded_and_readable() {
    let f = Fixture::new();
    for _ in 0..6 {
        f.sessions().open(f.book.parent().unwrap()).unwrap();
    }
    assert!(f.draft_count() <= 3, "clean opens accumulated {} draft heads", f.draft_count());
    assert!(EditorialStore::read_state(f.book.parent().unwrap()).is_ok(),
        "retained state must remain readable");
}

#[test]
fn dirty_work_still_requires_an_explicit_resume() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let api::EditorOpening::Opened { workspace } = api::inspect_open(&sessions, f.path()).unwrap()
    else {
        panic!("a clean edition must open directly");
    };
    api::apply(
        &sessions,
        api::EditorRequest {
            edition_id: workspace.edition_id,
            expected_revision: workspace.revision,
            action: api::EditorAction::Edit {
                chapter_id: workspace.chapters[0].id,
                text: "Dirty wording.\n".into(),
            },
        },
    )
    .unwrap();

    let next = api::inspect_open(&f.sessions(), f.path()).unwrap();
    assert!(
        matches!(next, api::EditorOpening::ResumeRequired { .. }),
        "dirty work must require explicit resume after a restart: {next:?}"
    );
}
