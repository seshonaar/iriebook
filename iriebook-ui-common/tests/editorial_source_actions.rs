use iriebook::managers::generation_locks::ChapterGenerationLocks;
use iriebook::{
    resource_access::translation_store::TranslationStore, utilities::translation::EditionManifest,
};
use iriebook_ui_common::{editorial_commands as api, editorial_sessions::EditorialSessions};
use std::sync::Arc;
use std::{fs, path::PathBuf};

struct Fixture {
    root: tempfile::TempDir,
    source: PathBuf,
    book: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("novel/source.md");
        let book = root.path().join("novel/translations/en/manuscript.md");
        fs::create_dir_all(book.parent().unwrap()).unwrap();
        fs::write(&source, "## One\r\nSource one\r\n\r\n## Two\nSource two\n").unwrap();
        fs::write(&book, "").unwrap();
        let identity = TranslationStore::initialize_source(&source).unwrap();
        TranslationStore::create_edition(
            book.parent().unwrap(),
            &EditionManifest::new(identity.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        Self { root, source, book }
    }
    fn path(&self) -> &str {
        self.book.to_str().unwrap()
    }
    fn sessions(&self) -> EditorialSessions {
        EditorialSessions::new(
            self.root.path().into(),
            Arc::new(ChapterGenerationLocks::new()),
        )
    }
}

fn request(view: &api::EditorWorkspace, action: api::EditorAction) -> api::EditorRequest {
    api::EditorRequest {
        edition_id: view.edition_id,
        expected_revision: view.revision,
        action,
    }
}

fn review_request(view: &api::EditorWorkspace) -> api::EditorReviewRequest {
    api::EditorReviewRequest {
        edition_id: view.edition_id,
        expected_revision: view.revision,
        review_id: view.review.as_ref().unwrap().id,
    }
}

#[test]
fn typed_source_actions_explicitly_restore_retained_identity_and_preserve_acceptance() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = api::open(&sessions, f.path()).unwrap();
    let one = opened.chapters[0].id;
    let two = opened.chapters[1].id;
    let edited = api::apply(
        &sessions,
        request(
            &opened,
            api::EditorAction::Edit {
                chapter_id: one,
                text: "Preserved 🦇\r\n".into(),
            },
        ),
    )
    .unwrap();
    let accepted = api::apply(
        &sessions,
        request(&edited, api::EditorAction::Accept { chapter_id: one }),
    )
    .unwrap();
    let evidence = &accepted.chapters[0].acceptances;
    fs::write(&f.source, "## Two renamed\nSource two changed\n").unwrap();
    let reviewed = api::apply(&sessions, request(&accepted, api::EditorAction::Refresh)).unwrap();
    let retained = api::apply(
        &sessions,
        request(
            &reviewed,
            api::EditorAction::Adopt {
                review_id: reviewed.review.as_ref().unwrap().id,
                assignments: vec![api::EditorAssignment {
                    section_index: 0,
                    previous: Some(two),
                }],
            },
        ),
    )
    .unwrap();
    assert_eq!(retained.chapters[1].id, one);
    assert!(retained.chapters[1].retained);
    fs::write(
        &f.source,
        "## One restored\r\nSource one revised\r\n\r\n## Two renamed\nSource two changed\n",
    )
    .unwrap();
    let reviewed = api::apply(&sessions, request(&retained, api::EditorAction::Refresh)).unwrap();
    let preview = api::source_preview(&sessions, review_request(&reviewed)).unwrap();
    assert!(
        preview
            .previous
            .iter()
            .any(|chapter| chapter.id == one && chapter.saved == "Preserved 🦇\r\n")
    );
    let choices = || {
        vec![
            api::EditorAssignment {
                section_index: 0,
                previous: Some(one),
            },
            api::EditorAssignment {
                section_index: 1,
                previous: Some(two),
            },
        ]
    };
    let bytes = fs::read(&f.book).unwrap();
    let plan = api::source_plan(&sessions, review_request(&reviewed), choices()).unwrap();
    assert_eq!(plan.active[0].previous, Some(one));
    assert!(plan.retained.is_empty());
    assert_eq!(fs::read(&f.book).unwrap(), bytes);
    let restored = api::apply(
        &sessions,
        request(
            &reviewed,
            api::EditorAction::Adopt {
                review_id: plan.review_id,
                assignments: plan.active,
            },
        ),
    )
    .unwrap();
    assert_eq!(
        restored.chapters.iter().map(|c| c.id).collect::<Vec<_>>(),
        [one, two]
    );
    assert!(!restored.chapters[0].retained);
    assert_eq!(&restored.chapters[0].acceptances, evidence);
    assert_eq!(restored.chapters[0].text, "Preserved 🦇\r\n");
    assert!(restored.chapters[0].observed_source_differs);
    assert_eq!(restored.source_matches_at_last_refresh, Some(false));
    assert_eq!(fs::read(&f.book).unwrap(), bytes);
}

#[test]
fn typed_adoption_refuses_competing_manuscript_without_implicitly_resolving_it() {
    let f = Fixture::new();
    let sessions = f.sessions();
    let opened = api::open(&sessions, f.path()).unwrap();
    fs::write(&f.source, "## New\nSource change\n").unwrap();
    fs::write(&f.book, "Competing external wording\r\n").unwrap();
    let reviewed = api::apply(&sessions, request(&opened, api::EditorAction::Refresh)).unwrap();
    let plan = api::source_plan(
        &sessions,
        review_request(&reviewed),
        vec![api::EditorAssignment {
            section_index: 0,
            previous: None,
        }],
    )
    .unwrap();
    let result = api::apply(
        &sessions,
        request(
            &reviewed,
            api::EditorAction::Adopt {
                review_id: plan.review_id,
                assignments: plan.active,
            },
        ),
    );
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("competing translation")
    );
    assert_eq!(
        fs::read_to_string(&f.book).unwrap(),
        "Competing external wording\r\n"
    );
    let preserved = api::open(&sessions, f.path()).unwrap();
    assert_eq!(preserved.revision, reviewed.revision);
    assert!(preserved.review.is_some());
    assert_eq!(preserved.chapters.len(), 2);
    assert!(
        preserved
            .chapters
            .iter()
            .all(|chapter| chapter.acceptances.is_empty())
    );
}
