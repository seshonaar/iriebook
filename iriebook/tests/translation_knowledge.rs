//! Edition knowledge: revisioned direct edits, explicit status, stable identity, evidence and
//! lineage. No model is involved here.

use iriebook::{
    managers::translation_knowledge::TranslationKnowledgeManager,
    resource_access::{translation_knowledge::KnowledgeStore, translation_store::TranslationStore},
    utilities::{
        translation::{EditionId, EditionManifest},
        translation_chapters::ChapterId,
        translation_knowledge::{
            Guidance, KnowledgeEntry, KnowledgeEvidence, KnowledgeFile, KnowledgeId, KnowledgeKind,
            KnowledgeStatus, Terminology,
        },
    },
};
use std::{fs, path::PathBuf};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    edition: PathBuf,
    edition_id: EditionId,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let source = root.path().join("book");
        fs::create_dir(&source).unwrap();
        let manuscript = source.join("book.md");
        fs::write(&manuscript, "# One\nText\n").unwrap();
        let project = TranslationStore::initialize_source(&manuscript).unwrap();
        let edition = source.join("translations/english");
        fs::create_dir_all(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        let manifest = EditionManifest::new(project.source_id, "English", "ro", "en").unwrap();
        let edition_id = manifest.edition_id;
        TranslationStore::create_edition(&edition, &manifest).unwrap();
        Self {
            _root: root,
            edition,
            edition_id,
        }
    }
}

fn voice(text: &str) -> KnowledgeKind {
    KnowledgeKind::AuthorialVoice(Guidance { text: text.into() })
}

fn terminology(source: &str, preferred: &str) -> KnowledgeKind {
    KnowledgeKind::Terminology(Terminology {
        source: source.into(),
        preferred: preferred.into(),
    })
}

#[test]
fn no_knowledge_file_reads_as_none() {
    let f = Fixture::new();
    assert!(
        TranslationKnowledgeManager
            .read(&f.edition)
            .unwrap()
            .is_none()
    );
}

#[test]
fn the_first_entry_creates_a_revisioned_file() {
    let f = Fixture::new();
    let file = TranslationKnowledgeManager
        .add(
            &f.edition,
            None,
            voice("Dry, clipped narration."),
            "Author's style",
        )
        .unwrap();
    assert_eq!(file.entries.len(), 1);
    assert_eq!(file.edition_id, f.edition_id);
    assert!(!file.revision.is_nil());
    assert_eq!(file.entries[0].status, KnowledgeStatus::Active);

    let reread = TranslationKnowledgeManager
        .read(&f.edition)
        .unwrap()
        .unwrap();
    assert_eq!(reread.revision, file.revision);
    assert_eq!(reread.entries[0].rationale, "Author's style");
}

#[test]
fn a_stale_revision_is_refused() {
    let f = Fixture::new();
    let first = TranslationKnowledgeManager
        .add(&f.edition, None, voice("First."), "reason")
        .unwrap();
    let second = TranslationKnowledgeManager
        .add(&f.edition, Some(first.revision), voice("Second."), "reason")
        .unwrap();
    assert_eq!(second.entries.len(), 2);

    let error = TranslationKnowledgeManager
        .add(&f.edition, Some(first.revision), voice("Third."), "reason")
        .unwrap_err();
    assert!(
        error.to_string().contains("changed since it was loaded"),
        "{error}"
    );
}

#[test]
fn disabling_keeps_the_entry_and_its_evidence() {
    let f = Fixture::new();
    let file = TranslationKnowledgeManager
        .add(&f.edition, None, voice("Keep it."), "reason")
        .unwrap();
    let id = file.entries[0].id;
    let disabled = TranslationKnowledgeManager
        .set_status(&f.edition, file.revision, id, KnowledgeStatus::Disabled)
        .unwrap();
    assert_eq!(disabled.entries.len(), 1);
    assert_eq!(disabled.entries[0].status, KnowledgeStatus::Disabled);
    assert_eq!(disabled.entries[0].rationale, "reason");
    assert_eq!(disabled.active().count(), 0);
    assert_ne!(disabled.revision, file.revision);
}

#[test]
fn removing_is_explicit_and_keeps_the_file() {
    let f = Fixture::new();
    let one = TranslationKnowledgeManager
        .add(&f.edition, None, voice("One."), "reason one")
        .unwrap();
    let two = TranslationKnowledgeManager
        .add(
            &f.edition,
            Some(one.revision),
            terminology("camion", "truck"),
            "reason two",
        )
        .unwrap();
    let third = TranslationKnowledgeManager
        .remove(&f.edition, two.revision, one.entries[0].id)
        .unwrap();
    assert_eq!(third.entries.len(), 1);
    assert_eq!(third.entries[0].id, two.entries[1].id);
    assert!(
        TranslationKnowledgeManager
            .read(&f.edition)
            .unwrap()
            .is_some()
    );
}

#[test]
fn an_unsupported_version_is_refused_by_version() {
    let f = Fixture::new();
    let folder = f.edition.join(".iriebook/translation");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("knowledge.json"),
        r#"{"format_version":0,"edition_id":"00000000-0000-0000-0000-000000000001","revision":"00000000-0000-0000-0000-000000000002","entries":[]}"#,
    )
    .unwrap();
    let error = KnowledgeStore::new(&f.edition).read().unwrap_err();
    assert!(
        error.to_string().contains("Unsupported format version 0"),
        "{error}"
    );
}

#[test]
fn a_file_from_another_edition_is_refused() {
    let f = Fixture::new();
    let foreign = KnowledgeFile::empty(EditionId::new());
    KnowledgeStore::new(&f.edition)
        .write(None, &foreign)
        .unwrap();
    let error = TranslationKnowledgeManager.read(&f.edition).unwrap_err();
    assert!(
        error.to_string().contains("belongs to a different edition"),
        "{error}"
    );
}

#[test]
fn a_category_carries_its_own_payload() {
    // A terminology tag without its pair does not deserialize; a guidance category cannot
    // smuggle one in either.
    let missing_preferred: Result<KnowledgeKind, _> =
        serde_json::from_str(r#"{"category":"terminology","source":"camion"}"#);
    assert!(missing_preferred.is_err());
    let empty_text: Result<KnowledgeKind, _> =
        serde_json::from_str(r#"{"category":"authorial_voice","text":"  "}"#);
    // Deserialization accepts the shape; validation is what refuses the empty text.
    assert!(empty_text.is_ok());
    let entry = KnowledgeEntry::new(empty_text.unwrap(), "reason", chrono::Utc::now());
    assert!(entry.is_err());
}

#[test]
fn an_entry_without_a_rationale_is_refused() {
    let error = KnowledgeEntry::new(voice("Voice."), "  ", chrono::Utc::now()).unwrap_err();
    assert!(error.to_string().contains("rationale"), "{error}");
}

#[test]
fn duplicate_identity_is_refused_rather_than_merged() {
    let mut file = KnowledgeFile::empty(EditionId::new());
    let entry = KnowledgeEntry::new(voice("Voice."), "reason", chrono::Utc::now()).unwrap();
    let duplicate = KnowledgeEntry {
        id: entry.id,
        ..entry.clone()
    };
    file.add(entry).unwrap();
    let error = file.add(duplicate).unwrap_err();
    assert!(error.to_string().contains("already exists"), "{error}");
}

#[test]
fn identity_is_not_derived_from_text() {
    let first = KnowledgeEntry::new(voice("Same text."), "reason", chrono::Utc::now()).unwrap();
    let second = KnowledgeEntry::new(voice("Same text."), "reason", chrono::Utc::now()).unwrap();
    assert_ne!(first.id, second.id);
    let _ = KnowledgeId::new();
}

#[test]
fn a_manual_edit_marks_learned_provenance_once() {
    let now = chrono::Utc::now();
    let mut entry = KnowledgeEntry::new(voice("Model wording."), "learned", now).unwrap();
    entry.evidence.push(KnowledgeEvidence::Acceptance {
        chapter: ChapterId::new(),
        acceptance: uuid::Uuid::new_v4(),
    });
    entry
        .replace(voice("Hand wording."), "edited by hand", now)
        .unwrap();
    assert_eq!(entry.evidence.len(), 2);
    assert!(matches!(
        entry.evidence[0],
        KnowledgeEvidence::Acceptance { .. }
    ));
    assert!(matches!(
        entry.evidence[1],
        KnowledgeEvidence::ManualEdit { .. }
    ));

    entry
        .replace(voice("Second hand wording."), "edited again", now)
        .unwrap();
    assert_eq!(entry.evidence.len(), 2, "the marker is not repeated");
}

#[test]
fn a_rationale_only_edit_does_not_mark_learned_wording() {
    let now = chrono::Utc::now();
    let mut entry = KnowledgeEntry::new(voice("Model wording."), "learned", now).unwrap();
    entry.evidence.push(KnowledgeEvidence::Acceptance {
        chapter: ChapterId::new(),
        acceptance: uuid::Uuid::new_v4(),
    });
    // Same wording, better explanation: the text is still exactly what was learned.
    entry
        .replace(voice("Model wording."), "clearer reason", now)
        .unwrap();
    assert_eq!(entry.evidence.len(), 1);
    assert!(matches!(
        entry.evidence[0],
        KnowledgeEvidence::Acceptance { .. }
    ));

    // Wording changes: now the marker is true.
    entry
        .replace(voice("Hand wording."), "clearer reason", now)
        .unwrap();
    assert_eq!(entry.evidence.len(), 2);
    assert!(matches!(
        entry.evidence[1],
        KnowledgeEvidence::ManualEdit { .. }
    ));
}

#[test]
fn a_manual_entry_never_claims_to_have_been_learned() {
    let now = chrono::Utc::now();
    let mut entry = KnowledgeEntry::new(voice("Written by hand."), "direct", now).unwrap();
    entry
        .replace(voice("Rewritten by hand."), "direct", now)
        .unwrap();
    assert!(
        entry.evidence.is_empty(),
        "nothing was learned, so there is no learned wording to revise"
    );
}
