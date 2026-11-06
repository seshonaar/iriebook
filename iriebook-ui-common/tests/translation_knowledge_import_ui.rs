//! Donor import through the presentation seam: per-entry review, language disclosure and the
//! separate edition-instruction copy.

use iriebook::managers::translation_knowledge::TranslationKnowledgeManager;
use iriebook::resource_access::translation_store::TranslationStore;
use iriebook::utilities::{
    translation::EditionManifest,
    translation_knowledge::{KnowledgeKind, Terminology},
};
use iriebook_ui_common::translation_knowledge::{instructions_view, save_instructions};
use iriebook_ui_common::translation_knowledge_import::{
    KnowledgeImportDecisionInput, adopt, copy_manual_instructions, preview,
};
use std::{fs, path::PathBuf};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    library: PathBuf,
    receiver: PathBuf,
    donor: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let source = root.path().join("book/source.md");
        fs::create_dir(source.parent().unwrap()).unwrap();
        fs::write(&source, "Sursă.\n").unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let receiver = root.path().join("english");
        let donor = root.path().join("french");
        for (edition, target) in [(&receiver, "en"), (&donor, "fr")] {
            fs::create_dir(edition).unwrap();
            fs::write(edition.join("manuscript.md"), "").unwrap();
            TranslationStore::create_edition(
                edition,
                &EditionManifest::new(project.source_id, "English", "ro", target).unwrap(),
            )
            .unwrap();
        }
        let library = root.path().to_path_buf();
        Self {
            _root: root,
            library,
            receiver,
            donor,
        }
    }

    fn receiver_book(&self) -> String {
        self.receiver.join("manuscript.md").to_str().unwrap().into()
    }

    fn donor_book(&self) -> String {
        self.donor.join("manuscript.md").to_str().unwrap().into()
    }

    fn library(&self) -> String {
        self.library.to_str().unwrap().into()
    }
}

#[test]
fn donor_import_is_reviewed_per_entry_and_instructions_are_a_separate_action() {
    let f = Fixture::new();
    TranslationKnowledgeManager
        .add(
            &f.donor,
            None,
            KnowledgeKind::Terminology(Terminology {
                source: "râu".into(),
                preferred: "fleuve".into(),
            }),
            "The donor uses this term consistently.",
        )
        .unwrap();
    save_instructions(
        &f.donor_book(),
        &f.library(),
        "edition",
        None,
        "Donor guidance.",
    )
    .unwrap();

    let review = preview(&f.receiver_book(), &f.donor_book()).unwrap();
    assert_eq!(review.donor_target_language, "fr");
    assert_eq!(review.receiver_target_language, "en");
    assert_eq!(review.entries.len(), 1);
    assert!(review.entries[0].language_specific);
    assert_eq!(review.donor_path, f.donor_book());
    assert_eq!(review.entries[0].source_term.as_deref(), Some("râu"));

    // Reviewing writes nothing.
    assert!(
        TranslationKnowledgeManager
            .read(&f.receiver)
            .unwrap()
            .is_none()
    );

    let outcome = adopt(
        &f.receiver_book(),
        &review.donor_path,
        review.donor_revision.as_deref(),
        review.receiver_revision.as_deref(),
        vec![KnowledgeImportDecisionInput {
            entry: review.entries[0].id.clone(),
            accepted: true,
        }],
    )
    .unwrap();
    assert_eq!(outcome.state, "imported");
    assert_eq!(outcome.imported.len(), 1);
    assert!(
        instructions_view(&f.receiver_book(), &f.library())
            .unwrap()
            .edition
            .is_none(),
        "adoption must not copy manual instructions"
    );

    let copied =
        copy_manual_instructions(&f.receiver_book(), &f.library(), &f.donor_book(), None).unwrap();
    assert_eq!(copied.state, "copied");
    assert_eq!(
        instructions_view(&f.receiver_book(), &f.library())
            .unwrap()
            .edition
            .unwrap()
            .text,
        "Donor guidance."
    );
}

#[test]
fn no_entries_or_all_rejected_is_no_change() {
    let f = Fixture::new();
    let review = preview(&f.receiver_book(), &f.donor_book()).unwrap();
    let outcome = adopt(
        &f.receiver_book(),
        &review.donor_path,
        review.donor_revision.as_deref(),
        review.receiver_revision.as_deref(),
        Vec::new(),
    )
    .unwrap();
    assert_eq!(outcome.state, "no_change");
    assert!(
        TranslationKnowledgeManager
            .read(&f.receiver)
            .unwrap()
            .is_none()
    );
}
