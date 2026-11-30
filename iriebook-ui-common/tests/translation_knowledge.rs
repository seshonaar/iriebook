//! The presentation seam resolves lineage, shapes views and delegates every write to the
//! existing managers; it does not own instruction or knowledge rules.

use iriebook::resource_access::translation_store::TranslationStore;
use iriebook::utilities::translation::EditionManifest;
use iriebook_ui_common::translation_knowledge::{
    KnowledgeEntryDraft, KnowledgeKindInput, add, instructions_view, knowledge_view, remove,
    replace, save_instructions, set_status,
};
use std::{fs, path::PathBuf};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    library: PathBuf,
    manuscript: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let source = root.path().join("book/source.md");
        fs::create_dir(source.parent().unwrap()).unwrap();
        fs::write(&source, "Sursă.\n").unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = root.path().join("english");
        fs::create_dir(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        let manuscript = edition.join("manuscript.md");
        let library = root.path().to_path_buf();
        Self {
            _root: root,
            library,
            manuscript,
        }
    }

    fn book(&self) -> &str {
        self.manuscript.to_str().unwrap()
    }

    fn library(&self) -> &str {
        self.library.to_str().unwrap()
    }
}

fn guidance(text: &str) -> KnowledgeEntryDraft {
    KnowledgeEntryDraft {
        kind: KnowledgeKindInput {
            category: "authorial_voice".into(),
            text: Some(text.into()),
            source_term: None,
            preferred: None,
        },
        rationale: "The editor accepted this wording.".into(),
    }
}

fn terminology(source: &str, preferred: &str) -> KnowledgeEntryDraft {
    KnowledgeEntryDraft {
        kind: KnowledgeKindInput {
            category: "terminology".into(),
            text: None,
            source_term: Some(source.into()),
            preferred: Some(preferred.into()),
        },
        rationale: "The accepted text uses it consistently.".into(),
    }
}

#[test]
fn manual_instructions_round_trip_with_baselines() {
    let f = Fixture::new();
    let empty = instructions_view(f.book(), f.library()).unwrap();
    assert!(empty.book.is_none());
    assert!(empty.edition.is_none());

    let saved = save_instructions(f.book(), f.library(), "book", None, "Keep the irony.").unwrap();
    let book = saved.book.unwrap();
    assert_eq!(book.text, "Keep the irony.");
    let hash = book.hash;

    let saved = save_instructions(
        f.book(),
        f.library(),
        "edition",
        None,
        "Use British spelling.",
    )
    .unwrap();
    assert_eq!(saved.edition.unwrap().text, "Use British spelling.");

    let error =
        save_instructions(f.book(), f.library(), "book", Some("0"), "Changed.").unwrap_err();
    assert!(
        format!("{error:#}").contains("Snapshot reference"),
        "{error:#}"
    );
    let saved = save_instructions(
        f.book(),
        f.library(),
        "book",
        Some(&hash),
        "Keep the dry irony.",
    )
    .unwrap();
    assert_eq!(saved.book.unwrap().text, "Keep the dry irony.");
}

#[test]
fn knowledge_view_and_mutations_call_the_existing_manager() {
    let f = Fixture::new();
    let empty = knowledge_view(f.book()).unwrap();
    assert!(empty.revision.is_none());
    assert!(empty.entries.is_empty());

    let added = add(f.book(), None, guidance("Dry wit.")).unwrap();
    let revision = added.revision.clone().unwrap();
    assert_eq!(added.entries.len(), 1);
    assert_eq!(added.entries[0].category, "authorial_voice");
    assert_eq!(added.entries[0].status, "active");
    assert_eq!(added.entries[0].text.as_deref(), Some("Dry wit."));
    let first = added.entries[0].id.clone();

    let added = add(f.book(), Some(&revision), terminology("village", "sat")).unwrap();
    let revision = added.revision.clone().unwrap();
    assert_eq!(added.entries.len(), 2);
    let second = added.entries[1].id.clone();

    let replaced = replace(
        f.book(),
        Some(&revision),
        &first,
        guidance("Dry and unsentimental."),
    )
    .unwrap();
    let revision = replaced.revision.clone().unwrap();
    assert_eq!(
        replaced.entries[0].text.as_deref(),
        Some("Dry and unsentimental.")
    );

    let disabled = set_status(f.book(), Some(&revision), &second, "disabled").unwrap();
    let revision = disabled.revision.clone().unwrap();
    assert_eq!(disabled.entries[1].status, "disabled");

    let removed = remove(f.book(), Some(&revision), &second).unwrap();
    assert_eq!(removed.entries.len(), 1);
    assert_eq!(removed.entries[0].id, first);
    assert_eq!(knowledge_view(f.book()).unwrap(), removed);
}

#[test]
fn a_stale_revision_is_refused_and_the_view_remains_recoverable() {
    let f = Fixture::new();
    let first = add(f.book(), None, guidance("Dry.")).unwrap();
    let stale = first.revision.unwrap();
    let second = add(f.book(), Some(&stale), guidance("Drier.")).unwrap();
    let error = add(f.book(), Some(&stale), guidance("Driest.")).unwrap_err();
    assert!(
        format!("{error:#}").contains("changed since it was loaded"),
        "{error:#}"
    );
    assert_eq!(knowledge_view(f.book()).unwrap(), second);
}

#[test]
fn blank_guidance_is_refused_by_the_manager_not_the_adapter() {
    let f = Fixture::new();
    let mut draft = guidance("Dry.");
    draft.kind.text = Some("   ".into());
    let error = add(f.book(), None, draft).unwrap_err();
    assert!(format!("{error:#}").contains("guidance text"), "{error:#}");
    assert!(knowledge_view(f.book()).unwrap().entries.is_empty());
}

#[test]
fn unknown_categories_are_refused_before_the_manager() {
    let f = Fixture::new();
    let mut draft = guidance("Dry.");
    draft.kind.category = "vibes".into();
    let error = add(f.book(), None, draft).unwrap_err();
    assert!(
        error.to_string().contains("Unknown knowledge category"),
        "{error}"
    );
    assert!(knowledge_view(f.book()).unwrap().entries.is_empty());
}
