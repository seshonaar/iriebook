//! Direct knowledge editing with revision-checked writes.
//!
//! Every act reads the current file, refuses a stale baseline, applies one explicit change and
//! publishes a new revision. Nothing here calls a model, merges silently, or removes evidence.

use crate::{
    resource_access::translation_knowledge::KnowledgeStore,
    resource_access::translation_store::TranslationStore,
    utilities::translation_knowledge::{
        KnowledgeEntry, KnowledgeFile, KnowledgeId, KnowledgeKind, KnowledgeStatus,
    },
};
use anyhow::{Context, Result, bail, ensure};
use chrono::Utc;
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Default, Clone, Copy)]
pub struct TranslationKnowledgeManager;

impl TranslationKnowledgeManager {
    /// The edition's knowledge, or `None` when nothing has been recorded yet. Lineage is checked
    /// here rather than in the store: the store verifies the file's own shape, the manager knows
    /// which edition it belongs to.
    pub fn read(&self, edition: &Path) -> Result<Option<KnowledgeFile>> {
        let Some(file) = KnowledgeStore::new(edition).read()? else {
            return Ok(None);
        };
        let manifest =
            TranslationStore::load_edition(edition)?.context("Edition manifest is missing")?;
        ensure!(
            file.edition_id == manifest.edition_id,
            "Knowledge belongs to a different edition"
        );
        Ok(Some(file))
    }

    pub fn add(
        &self,
        edition: &Path,
        expected: Option<Uuid>,
        kind: KnowledgeKind,
        rationale: impl Into<String>,
    ) -> Result<KnowledgeFile> {
        let now = Utc::now();
        let store = KnowledgeStore::new(edition);
        let current = self.read(edition)?;
        let mut next = match (&current, expected) {
            (None, None) => KnowledgeFile::empty(self.edition_id(edition)?),
            (Some(file), Some(revision)) => {
                ensure!(
                    file.revision == revision,
                    "Knowledge changed since it was loaded; reload and reconcile explicitly"
                );
                file.clone()
            }
            (None, Some(_)) => bail!(
                "Knowledge no longer exists for this edition; reload and reconcile explicitly"
            ),
            (Some(_), None) => {
                bail!("Knowledge already exists for this edition; reload and reconcile explicitly")
            }
        };
        next.add(KnowledgeEntry::new(kind, rationale, now)?)?;
        store.write(current.as_ref(), &next)?;
        Ok(next)
    }

    pub fn replace(
        &self,
        edition: &Path,
        expected: Uuid,
        id: KnowledgeId,
        kind: KnowledgeKind,
        rationale: impl Into<String>,
    ) -> Result<KnowledgeFile> {
        self.change(edition, expected, |file| {
            file.replace(id, kind, rationale, Utc::now())
        })
    }

    pub fn set_status(
        &self,
        edition: &Path,
        expected: Uuid,
        id: KnowledgeId,
        status: KnowledgeStatus,
    ) -> Result<KnowledgeFile> {
        self.change(edition, expected, |file| {
            file.set_status(id, status, Utc::now())
        })
    }

    pub fn remove(&self, edition: &Path, expected: Uuid, id: KnowledgeId) -> Result<KnowledgeFile> {
        self.change(edition, expected, |file| file.remove(id))
    }

    fn change(
        &self,
        edition: &Path,
        expected: Uuid,
        apply: impl FnOnce(&mut KnowledgeFile) -> Result<()>,
    ) -> Result<KnowledgeFile> {
        let store = KnowledgeStore::new(edition);
        let current = self
            .read(edition)?
            .context("Knowledge has not been recorded for this edition")?;
        ensure!(
            current.revision == expected,
            "Knowledge changed since it was loaded; reload and reconcile explicitly"
        );
        let mut next = current.clone();
        apply(&mut next)?;
        store.write(Some(&current), &next)?;
        Ok(next)
    }

    fn edition_id(&self, edition: &Path) -> Result<crate::utilities::translation::EditionId> {
        let manifest =
            TranslationStore::load_edition(edition)?.context("Edition manifest is missing")?;
        Ok(manifest.edition_id)
    }
}
