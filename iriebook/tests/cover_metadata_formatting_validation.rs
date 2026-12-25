use iriebook::{
    managers::{editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager},
    resource_access::translation_store::TranslationStore,
    utilities::translation::EditionManifest,
};
use std::{fs, path::PathBuf};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    source: PathBuf,
    edition: PathBuf,
}

impl Fixture {
    fn new(cover_yaml: &str, blurb: &str) -> Self {
        let root = TempDir::new().unwrap();
        let book = root.path().join("book");
        fs::create_dir(&book).unwrap();
        let source = book.join("manuscript.md");
        fs::write(&source, "## One\nOriginal\n\n## Two\nSecond\n").unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = book.join("translations/english");
        fs::create_dir_all(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        let manifest = EditionManifest::new(project.source_id, "English", "ro", "en").unwrap();
        TranslationStore::create_edition(&edition, &manifest).unwrap();
        fs::write(
            edition.join("metadata.yaml"),
            "title: Source Title\nauthor: Source Author\nbelongs-to-collection: Source Series\nlanguage: ro\n",
        )
        .unwrap();
        fs::write(edition.join("blurb.md"), blurb).unwrap();
        fs::write(edition.join("cover.yaml"), cover_yaml).unwrap();
        Self {
            _root: root,
            source,
            edition,
        }
    }
}

#[test]
fn disabled_blurb_markdown_literal_markup_passes_state_and_metadata_acceptance() {
    let f = Fixture::new("Blurb:\n  markdown: false\n", "**open literal\n");
    let initialized = EditorialManager::default()
        .initialize(&f.source, &f.edition)
        .unwrap();
    assert!(
        initialized.state.metadata.is_some(),
        "fixture must include a metadata chapter"
    );
    assert!(EditorialManager::default().open(&f.edition).is_ok());
    assert!(
        EditorialManager::default()
            .open_readonly(&f.edition)
            .is_ok()
    );

    let drafts = EditorialDraftManager::default();
    let started = drafts.start(&f.edition).unwrap();
    let metadata_id = started.baseline.metadata.as_ref().unwrap().id;
    let metadata = drafts.metadata_text(&f.edition, &started).unwrap().unwrap();
    assert!(metadata.text.contains("**open literal"));
    let edited_text = metadata
        .text
        .replace("**open literal", "[middle] **open literal");
    let edited = drafts
        .edit(&f.edition, &started, metadata_id, &edited_text)
        .unwrap();
    let flushed = drafts.flush(&f.edition, &edited).unwrap();
    let accepted = drafts.accept(&f.edition, &flushed, metadata_id).unwrap();

    assert_eq!(
        fs::read_to_string(f.edition.join("blurb.md")).unwrap(),
        "[middle] **open literal\n"
    );
    assert_eq!(
        EditorialManager::default().open(&f.edition).unwrap().state,
        accepted.baseline
    );
}

#[test]
fn enabled_custom_markdown_malformed_markup_is_refused_by_manager_validation() {
    let f = Fixture::new(
        "Tagline:\n  value: Old **tag**\n  markdown: true\n",
        "Plain blurb.\n",
    );
    let initialized = EditorialManager::default()
        .initialize(&f.source, &f.edition)
        .unwrap();
    assert!(initialized.state.metadata.is_some());

    let drafts = EditorialDraftManager::default();
    let started = drafts.start(&f.edition).unwrap();
    let metadata_id = started.baseline.metadata.as_ref().unwrap().id;
    let metadata = drafts.metadata_text(&f.edition, &started).unwrap().unwrap();
    assert!(metadata.text.contains("Cover text: Tagline"));
    let malformed = metadata.text.replace("Old **tag**", "New **tag");
    let edited = drafts
        .edit(&f.edition, &started, metadata_id, &malformed)
        .unwrap();

    let flush_error = drafts.flush(&f.edition, &edited).unwrap_err();
    let flush_message = format!("{flush_error:#}");
    assert!(
        flush_message.contains("Tagline"),
        "flushed state validation must use the edition formatting: {flush_message}"
    );
    let accept_error = drafts.accept(&f.edition, &edited, metadata_id).unwrap_err();
    let accept_message = format!("{accept_error:#}");
    assert!(
        accept_message.contains("Tagline"),
        "metadata acceptance must use the edition formatting: {accept_message}"
    );
    assert_eq!(
        fs::read_to_string(f.edition.join("cover.yaml")).unwrap(),
        "Tagline:\n  value: Old **tag**\n  markdown: true\n"
    );
}
