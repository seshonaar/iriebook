//! Acceptance: metadata conflict detection compares parsed values, not bytes.
//!
//! `dd9e1d6` fixes the case where a CRLF edition file made acceptance report
//! "changed outside the editor" although the readable value was identical.
//! These rows drive the real editor command seam and inspect the edition files:
//!
//!   * a real CRLF edition accepts translated values without a conflict;
//!   * converting an edition file to CRLF after the chapter opened is not an
//!     external edit;
//!   * a real external value change is still refused and not overwritten;
//!   * a first acceptance after an original-book refresh succeeds and writes
//!     the new value.
//!
//! They are independent of the unit tests in `translation_metadata_chapter.rs`.

use iriebook::{
    managers::{edition_manager::EditionManager, generation_locks::ChapterGenerationLocks},
    utilities::translation_chapters::ChapterId,
};
use iriebook_ui_common::{
    editorial_commands::{
        self, EditorChapterInput, EditorWriteIntent, EditorWriteRequest, MetadataRefreshRequest,
    },
    editorial_sessions::EditorialSessions,
};
use std::{fs, path::PathBuf, sync::Arc};
use tempfile::TempDir;

const TITLE: &str = "Titlu Sursa";
const AUTHOR: &str = "Autor Sursa";
const BLURB: &str = "BlurbSourceMarker";
const COPYRIGHT_LINE_1: &str = "Copyright 2025";
const COPYRIGHT_LINE_2: &str = "All rights reserved.";
const COVER: &str = "VOLSOURCE";

struct Fixture {
    _root: TempDir,
    book: PathBuf,
    manuscript: PathBuf,
    edition: PathBuf,
    sessions: EditorialSessions,
}

impl Fixture {
    /// An edition whose copyright page has an internal line break. `copyright`
    /// lets a row seed it with CRLF or LF bytes.
    fn new(copyright: &[u8]) -> Self {
        let root = TempDir::new().unwrap();
        let book = root.path().join("novel");
        fs::create_dir_all(&book).unwrap();
        let source = book.join("original.md");
        fs::write(&source, "## One\nSource one\n").unwrap();
        fs::write(
            book.join("metadata.yaml"),
            format!("title: {TITLE}\nauthor: {AUTHOR}\n"),
        )
        .unwrap();
        fs::write(book.join("blurb.md"), format!("[justify] {BLURB}.\n")).unwrap();
        fs::write(book.join("copyright.txt"), copyright).unwrap();
        fs::write(
            book.join("cover.yaml"),
            format!("# Custom cover variables for this book.\nVolumeDisplay: {COVER}\n"),
        )
        .unwrap();
        let created = EditionManager::create_edition(
            &source,
            iriebook::managers::edition_manager::CreateEditionRequest {
                folder_name: Some("english".into()),
                name: "English".into(),
                source_language: "ro".into(),
                target_language: "en".into(),
            },
        )
        .unwrap();
        let edition = created.manuscript_path.parent().unwrap().to_path_buf();
        let sessions = EditorialSessions::new(
            root.path().to_path_buf(),
            Arc::new(ChapterGenerationLocks::new()),
        );
        Self {
            _root: root,
            book,
            manuscript: created.manuscript_path,
            edition,
            sessions,
        }
    }

    fn open(&self) -> iriebook_ui_common::editorial_commands::EditorWorkspace {
        editorial_commands::open(&self.sessions, self.manuscript.to_str().unwrap()).unwrap()
    }

    fn settle(
        &self,
        workspace: &iriebook_ui_common::editorial_commands::EditorWorkspace,
        edit: Option<EditorChapterInput>,
        intent: EditorWriteIntent,
    ) -> iriebook_ui_common::editorial_commands::EditorWriteResult {
        editorial_commands::settle(
            &self.sessions,
            EditorWriteRequest {
                edition_id: workspace.edition_id,
                expected_revision: workspace.revision,
                edit,
                intent,
            },
        )
        .unwrap()
    }

    fn accept(
        &self,
        workspace: &iriebook_ui_common::editorial_commands::EditorWorkspace,
        metadata: ChapterId,
        edit: Option<EditorChapterInput>,
    ) -> iriebook_ui_common::editorial_commands::EditorWriteResult {
        self.settle(
            workspace,
            edit,
            EditorWriteIntent::Accept {
                chapter_id: metadata,
            },
        )
    }

    fn refresh(
        &self,
        workspace: &iriebook_ui_common::editorial_commands::EditorWorkspace,
    ) -> iriebook_ui_common::editorial_commands::EditorWriteResult {
        self.settle(workspace, None, EditorWriteIntent::RefreshMetadata)
    }

    fn file(&self, name: &str) -> String {
        fs::read_to_string(self.edition.join(name)).unwrap()
    }
}

fn metadata_chapter(
    workspace: &iriebook_ui_common::editorial_commands::EditorWorkspace,
) -> &iriebook_ui_common::editorial_commands::EditorChapter {
    workspace
        .chapters
        .first()
        .expect("the metadata chapter is first")
}

fn translated(source: &str, replacements: &[(&str, &str)]) -> String {
    replacements
        .iter()
        .fold(source.to_owned(), |text, (from, to)| text.replace(from, to))
}

fn assert_no_conflict(settlement: &iriebook_ui_common::editorial_commands::EditorWriteResult) {
    assert!(
        settlement.operation_error.is_none(),
        "acceptance must not report a conflict: {:?}",
        settlement.operation_error
    );
}

#[test]
fn a_real_crlf_edition_accepts_translated_values_without_a_line_ending_conflict() {
    let crlf_copyright = format!("{COPYRIGHT_LINE_1}\r\n{COPYRIGHT_LINE_2}\r\n");
    let fixture = Fixture::new(crlf_copyright.as_bytes());
    assert!(
        fixture.file("copyright.txt").contains("\r\n"),
        "the edition must really carry CRLF bytes"
    );

    let opened = fixture.open();
    let metadata = metadata_chapter(&opened);
    let text = translated(
        &metadata.source,
        &[
            (TITLE, "Translated Title"),
            (AUTHOR, "Translated Author"),
            (BLURB, "BlurbTranslated"),
            (COPYRIGHT_LINE_1, "CopyrightTranslated"),
            (COPYRIGHT_LINE_2, "TermsTranslated"),
            (COVER, "VOLTRANSLATED"),
        ],
    );

    let accepted = fixture.accept(
        &opened,
        metadata.id,
        Some(EditorChapterInput {
            id: metadata.id,
            text,
        }),
    );
    assert_no_conflict(&accepted);
    let chapter = accepted
        .workspace
        .chapters
        .iter()
        .find(|chapter| chapter.id == metadata.id)
        .unwrap();
    assert!(chapter.accepted, "the metadata chapter is accepted");

    let metadata_yaml = fixture.file("metadata.yaml");
    assert!(
        metadata_yaml.contains("Translated Title"),
        "{metadata_yaml}"
    );
    assert!(
        metadata_yaml.contains("Translated Author"),
        "{metadata_yaml}"
    );
    let blurb = fixture.file("blurb.md");
    assert!(blurb.contains("BlurbTranslated"), "{blurb}");
    assert!(blurb.contains("[justify]"), "{blurb}");
    let copyright = fixture.file("copyright.txt");
    assert!(copyright.contains("CopyrightTranslated"), "{copyright}");
    assert!(copyright.contains("TermsTranslated"), "{copyright}");
    let cover = fixture.file("cover.yaml");
    assert!(cover.contains("VOLTRANSLATED"), "{cover}");
}

#[test]
fn converting_an_edition_file_to_crlf_is_not_an_external_edit() {
    let fixture = Fixture::new(format!("{COPYRIGHT_LINE_1}\n{COPYRIGHT_LINE_2}\n").as_bytes());
    let opened = fixture.open();
    let metadata = metadata_chapter(&opened);

    // Same readable value, different bytes. Only the line endings changed.
    fs::write(
        fixture.edition.join("copyright.txt"),
        format!("{COPYRIGHT_LINE_1}\r\n{COPYRIGHT_LINE_2}\r\n"),
    )
    .unwrap();

    let text = translated(&metadata.source, &[(TITLE, "Translated Title")]);
    let accepted = fixture.accept(
        &opened,
        metadata.id,
        Some(EditorChapterInput {
            id: metadata.id,
            text,
        }),
    );
    assert_no_conflict(&accepted);
    assert!(fixture.file("metadata.yaml").contains("Translated Title"));
    let copyright = fixture.file("copyright.txt").replace("\r\n", "\n");
    assert_eq!(
        copyright,
        format!("{COPYRIGHT_LINE_1}\n{COPYRIGHT_LINE_2}\n"),
        "the copyright value survives the line-ending-only change"
    );
}

#[test]
fn a_real_external_value_change_still_refuses_acceptance() {
    let fixture = Fixture::new(format!("{COPYRIGHT_LINE_1}\n{COPYRIGHT_LINE_2}\n").as_bytes());
    let opened = fixture.open();
    let metadata = metadata_chapter(&opened);

    // A person changed the title in the edition file, outside the editor.
    fs::write(
        fixture.edition.join("metadata.yaml"),
        format!("title: External Title\nauthor: {AUTHOR}\n"),
    )
    .unwrap();

    let text = translated(&metadata.source, &[(TITLE, "Translated Title")]);
    let refused = fixture.accept(
        &opened,
        metadata.id,
        Some(EditorChapterInput {
            id: metadata.id,
            text,
        }),
    );
    let error = refused
        .operation_error
        .as_deref()
        .expect("a real external change must be refused");
    assert!(
        error.contains("changed outside the editor"),
        "the refusal names the conflict: {error}"
    );
    assert!(
        error.contains("Title"),
        "the refusal names the field: {error}"
    );

    let metadata_yaml = fixture.file("metadata.yaml");
    assert!(
        metadata_yaml.contains("title: External Title"),
        "the external value is not overwritten: {metadata_yaml}"
    );
    let chapter = refused
        .workspace
        .chapters
        .iter()
        .find(|chapter| chapter.id == metadata.id)
        .unwrap();
    assert!(!chapter.accepted, "a refused acceptance is not recorded");
}

#[test]
fn first_acceptance_after_an_original_book_refresh_succeeds() {
    let fixture = Fixture::new(format!("{COPYRIGHT_LINE_1}\n{COPYRIGHT_LINE_2}\n").as_bytes());
    let opened = fixture.open();
    let metadata = metadata_chapter(&opened);
    assert!(
        fixture.file("copyright.txt").contains(COPYRIGHT_LINE_1),
        "the edition starts on the original copyright"
    );

    // The original book changes after the edition was created but before the
    // first acceptance. Refresh brings the new value into the chapter.
    fs::write(
        fixture.book.join("copyright.txt"),
        "Copyright 2026\nNew terms.\n",
    )
    .unwrap();
    let preview = editorial_commands::metadata_refresh_preview(
        &fixture.sessions,
        MetadataRefreshRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
        },
    )
    .unwrap();
    let copyright = preview
        .fields
        .iter()
        .find(|field| field.label == "Copyright page")
        .expect("the refresh preview names the changed copyright");
    assert_eq!(copyright.action, "changed");

    let refreshed = fixture.refresh(&opened);
    assert_no_conflict(&refreshed);
    let refreshed_metadata = refreshed
        .workspace
        .chapters
        .iter()
        .find(|chapter| chapter.id == metadata.id)
        .unwrap();
    assert!(
        refreshed_metadata.text.contains("Copyright 2026"),
        "the untranslated copyright follows the refreshed source: {}",
        refreshed_metadata.text
    );
    assert!(
        fixture.file("copyright.txt").contains(COPYRIGHT_LINE_1),
        "refresh alone does not publish"
    );

    let accepted = fixture.accept(&refreshed.workspace, metadata.id, None);
    assert_no_conflict(&accepted);
    let chapter = accepted
        .workspace
        .chapters
        .iter()
        .find(|chapter| chapter.id == metadata.id)
        .unwrap();
    assert!(chapter.accepted);
    let copyright = fixture.file("copyright.txt");
    assert!(copyright.contains("Copyright 2026"), "{copyright}");
    assert!(copyright.contains("New terms."), "{copyright}");
    assert!(!copyright.contains(COPYRIGHT_LINE_1), "{copyright}");
}
