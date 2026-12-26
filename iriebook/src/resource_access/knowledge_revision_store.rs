//! Durable knowledge-revision proposal records.
//!
//! A record is filed under its operation identity and is **not** immutable: it carries the
//! review decisions and the publication outcome. Every transition is a compare-and-swap on the
//! record's own revision, so two reviewers cannot silently overwrite each other. The knowledge
//! file itself is published by [`super::translation_knowledge::KnowledgeStore`]; this store
//! never writes entry text.

use crate::{
    resource_access::translation_store::{
        VersionedFile, atomic_write, local_folder, lock, read_manifest, state_folder,
    },
    utilities::{
        chapter_operations::OperationId,
        knowledge_revision::{KNOWLEDGE_REVISION_FORMAT_VERSION, KnowledgeRevisionRecord},
    },
};
use anyhow::{Context, Result, ensure};
use std::path::PathBuf;

const PARTS: &[&str] = &["knowledge-revisions"];

impl VersionedFile for KnowledgeRevisionRecord {
    const FORMAT_VERSION: u32 = KNOWLEDGE_REVISION_FORMAT_VERSION;
}

pub struct KnowledgeRevisionStore {
    edition: PathBuf,
}

impl KnowledgeRevisionStore {
    pub fn new(edition: impl Into<PathBuf>) -> Self {
        Self {
            edition: edition.into(),
        }
    }

    fn read_path(&self, operation: OperationId) -> Result<Option<KnowledgeRevisionRecord>> {
        let Some(folder) = local_folder(&self.edition, PARTS, false)? else {
            return Ok(None);
        };
        let Some(record) =
            read_manifest::<KnowledgeRevisionRecord>(&folder.join(format!("{operation}.json")))?
        else {
            return Ok(None);
        };
        record.validate()?;
        ensure!(
            record.operation == operation,
            "A knowledge revision is filed under a different operation"
        );
        Ok(Some(record))
    }

    pub fn read(&self, operation: OperationId) -> Result<Option<KnowledgeRevisionRecord>> {
        self.read_path(operation)
    }

    /// Publish the first record for an operation. Existing records are never replaced by this
    /// path; later transitions use [`Self::save`].
    pub fn publish(&self, record: &KnowledgeRevisionRecord) -> Result<()> {
        record.validate()?;
        let folder = local_folder(&self.edition, PARTS, true)?
            .context("Knowledge revision storage is unavailable")?;
        let root = state_folder(&self.edition, &[".iriebook"], false)?
            .context("Edition storage is missing")?;
        let _lock = lock(&root)?;
        let path = folder.join(format!("{}.json", record.operation));
        ensure!(
            !path.try_exists()?,
            "A knowledge revision already exists for this operation"
        );
        atomic_write(&path, record, false)
    }

    /// Replace a record only if the stored record still has `expected`'s revision. The whole
    /// record is compared, so an interrupted writer cannot pass the revision check with a
    /// different decision set.
    pub fn save(
        &self,
        expected: &KnowledgeRevisionRecord,
        next: &KnowledgeRevisionRecord,
    ) -> Result<()> {
        ensure!(
            expected.operation == next.operation,
            "A knowledge revision transition cannot change identity"
        );
        ensure!(
            next.revision != expected.revision,
            "A knowledge revision transition must name a fresh revision"
        );
        next.validate()?;
        let folder = local_folder(&self.edition, PARTS, true)?
            .context("Knowledge revision storage is unavailable")?;
        let root = state_folder(&self.edition, &[".iriebook"], false)?
            .context("Edition storage is missing")?;
        let _lock = lock(&root)?;
        let current = self.read_path(next.operation)?;
        ensure!(
            current.as_ref() == Some(expected),
            "Knowledge revision changed since it was loaded; reload and reconcile explicitly"
        );
        atomic_write(&folder.join(format!("{}.json", next.operation)), next, true)
    }

    /// Every readable record, oldest first. An unreadable record is an error, never silently
    /// skipped: a review that cannot be interpreted must not look absent.
    pub fn list(&self) -> Result<Vec<KnowledgeRevisionRecord>> {
        let Some(folder) = local_folder(&self.edition, PARTS, false)? else {
            return Ok(Vec::new());
        };
        let mut records = Vec::new();
        for entry in std::fs::read_dir(&folder)? {
            let path = entry?.path();
            if path.extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|value| value.to_str()) else {
                continue;
            };
            let operation = OperationId::try_from(stem).with_context(|| {
                format!(
                    "Knowledge revision file name is not an operation id: {}",
                    path.display()
                )
            })?;
            if let Some(record) = self.read_path(operation)? {
                records.push(record);
            }
        }
        records.sort_by_key(|record| record.created_at);
        Ok(records)
    }

    /// The one record that has addressed an acceptance, if any. This is the duplicate-learning
    /// guard's durable source: an acceptance is learned once, whether the review accepted or
    /// rejected every item.
    pub fn for_acceptance(
        &self,
        acceptance: uuid::Uuid,
    ) -> Result<Option<KnowledgeRevisionRecord>> {
        Ok(self
            .list()?
            .into_iter()
            .find(|record| record.acceptance == acceptance))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        resource_access::translation_store::TranslationStore,
        utilities::{
            editorial::SnapshotId,
            knowledge_revision::{
                KnowledgeChangeId, KnowledgeDecision, KnowledgeRevisionBaseline,
                KnowledgeRevisionStatus,
            },
            translation::EditionManifest,
            translation_chapters::ChapterId,
            translation_knowledge::KnowledgeFile,
        },
    };
    use std::fs;
    use tempfile::TempDir;
    use uuid::Uuid;

    fn fixture() -> (TempDir, PathBuf, uuid::Uuid, KnowledgeFile) {
        let root = TempDir::new().unwrap();
        let source = root.path().join("source.md");
        fs::write(&source, "Sursă.\n").unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = root.path().join("edition");
        fs::create_dir(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        let manifest = EditionManifest::new(project.source_id, "English", "ro", "en").unwrap();
        let edition_id = manifest.edition_id;
        TranslationStore::create_edition(&edition, &manifest).unwrap();
        let knowledge = KnowledgeFile::empty(edition_id);
        (root, edition, Uuid::new_v4(), knowledge)
    }

    fn record(
        edition: PathBuf,
        acceptance: uuid::Uuid,
        knowledge: KnowledgeFile,
    ) -> KnowledgeRevisionRecord {
        let manifest = TranslationStore::load_edition(&edition).unwrap().unwrap();
        KnowledgeRevisionRecord::new(
            OperationId::new(),
            manifest.edition_id,
            ChapterId::new(),
            acceptance,
            KnowledgeRevisionBaseline {
                knowledge_revision: None,
                knowledge: None,
                instructions: None,
                source_manuscript: SnapshotId::for_text("source"),
                chapter_source: SnapshotId::for_text("chapter"),
                accepted: SnapshotId::for_text("accepted"),
                proposal: None,
                source_language: "ro".into(),
                target_language: "en".into(),
                review_language: "en".into(),
            },
            knowledge,
            chrono::Utc::now(),
        )
        .unwrap()
    }

    #[test]
    fn publish_is_filed_under_the_operation_and_cannot_be_replaced() {
        let (_root, edition, acceptance, knowledge) = fixture();
        let record = record(edition.clone(), acceptance, knowledge);
        let store = KnowledgeRevisionStore::new(&edition);
        store.publish(&record).unwrap();
        assert_eq!(store.read(record.operation).unwrap().unwrap(), record);
        assert!(store.publish(&record).is_err());
    }

    #[test]
    fn reads_do_not_take_the_writer_lease() {
        let (_root, edition, acceptance, knowledge) = fixture();
        let record = record(edition.clone(), acceptance, knowledge);
        let store = KnowledgeRevisionStore::new(&edition);
        store.publish(&record).unwrap();
        let root = edition.join(".iriebook");
        let _held = lock(&root).unwrap();
        assert_eq!(store.read(record.operation).unwrap().unwrap(), record);
        assert_eq!(store.list().unwrap(), vec![record]);
    }

    #[test]
    fn save_is_a_compare_and_swap() {
        let (_root, edition, acceptance, knowledge) = fixture();
        let mut record = record(edition.clone(), acceptance, knowledge);
        let store = KnowledgeRevisionStore::new(&edition);
        store.publish(&record).unwrap();
        let old = record.clone();
        record.propose(Vec::new(), chrono::Utc::now()).unwrap();
        store.save(&old, &record).unwrap();
        assert_eq!(
            store.read(record.operation).unwrap().unwrap().status,
            KnowledgeRevisionStatus::Proposed
        );
        let mut stale = record.clone();
        stale
            .decide(
                &[KnowledgeDecision {
                    change: KnowledgeChangeId::new(),
                    accepted: true,
                }],
                chrono::Utc::now(),
            )
            .ok();
        // A caller that read the old revision cannot overwrite the new one.
        assert!(store.save(&old, &stale).is_err());
    }

    #[test]
    fn a_copied_record_is_refused_rather_than_read_under_another_name() {
        let (_root, edition, acceptance, knowledge) = fixture();
        let record = record(edition.clone(), acceptance, knowledge);
        let store = KnowledgeRevisionStore::new(&edition);
        store.publish(&record).unwrap();
        let folder = edition
            .join(".iriebook")
            .join("local")
            .join("translation")
            .join("knowledge-revisions");
        let copy = folder.join(format!("{}.json", OperationId::new()));
        std::fs::copy(folder.join(format!("{}.json", record.operation)), &copy).unwrap();
        assert!(store.list().is_err());
    }

    #[test]
    fn acceptance_lookup_is_the_duplicate_guard() {
        let (_root, edition, acceptance, knowledge) = fixture();
        let store = KnowledgeRevisionStore::new(&edition);
        let first = record(edition.clone(), acceptance, knowledge.clone());
        store.publish(&first).unwrap();
        assert_eq!(
            store.for_acceptance(acceptance).unwrap().unwrap().operation,
            first.operation
        );
        let other = record(edition.clone(), Uuid::new_v4(), knowledge);
        store.publish(&other).unwrap();
        assert_eq!(
            store.for_acceptance(acceptance).unwrap().unwrap().operation,
            first.operation
        );
    }
}
