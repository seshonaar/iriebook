//! Durable edition knowledge with revision-checked direct edits.
//!
//! The file is human-inspectable and travels through Git. It is not a generated artifact and
//! not a database: the store only publishes complete, validated files, and a caller saves
//! against the revision it read. Direct edits are compare-and-swap; they never merge silently.

use crate::{
    resource_access::translation_store::{atomic_write, lock, read_manifest, state_folder},
    utilities::translation_knowledge::KnowledgeFile,
};
use anyhow::{Context, Result, bail, ensure};
use std::path::PathBuf;

const PARTS: &[&str] = &[".iriebook", "translation"];
const RECORD: &str = "knowledge.json";

pub struct KnowledgeStore {
    edition: PathBuf,
}

impl KnowledgeStore {
    pub fn new(edition: impl Into<PathBuf>) -> Self {
        Self {
            edition: edition.into(),
        }
    }

    /// Read and validate the file. A missing file is `None`, not an empty file: absence and
    /// "nothing recorded yet" are the same fact, and only the writer decides to create one.
    pub fn read(&self) -> Result<Option<KnowledgeFile>> {
        let Some(root) = state_folder(&self.edition, PARTS, false)? else {
            return Ok(None);
        };
        let Some(file) = read_manifest::<KnowledgeFile>(&root.join(RECORD))? else {
            return Ok(None);
        };
        file.validate()?;
        Ok(Some(file))
    }

    /// Publish `next` only if the file on disk still matches `expected`.
    ///
    /// `expected == None` means "no file yet" and refuses to clobber one. `expected == Some`
    /// must match the stored revision exactly; the file's revision is the only concurrency
    /// token.
    pub fn write(&self, expected: Option<&KnowledgeFile>, next: &KnowledgeFile) -> Result<()> {
        next.validate()?;
        let root = state_folder(&self.edition, PARTS, true)?
            .context("Knowledge storage is unavailable")?;
        // The same book-wide writer lock as editorial and operation writes: knowledge cannot
        // interleave with a translation transaction that snapshots it.
        let book_root = state_folder(&self.edition, &[".iriebook"], false)?
            .context("Edition storage is missing")?;
        let _lock = lock(&book_root)?;
        let current = self.read()?;
        match (expected, &current) {
            (None, None) => {}
            (Some(expected), Some(current)) => ensure!(
                current.revision == expected.revision,
                "Knowledge changed since it was loaded; reload and reconcile explicitly"
            ),
            (None, Some(_)) => {
                bail!("Knowledge already exists for this edition; reload and reconcile explicitly")
            }
            (Some(_), None) => bail!(
                "Knowledge no longer exists for this edition; reload and reconcile explicitly"
            ),
        }
        atomic_write(&root.join(RECORD), next, current.is_some())
            .context("Failed to publish knowledge")
    }
}
