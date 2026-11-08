//! Immutable, versioned source-update proposal publication.
//!
//! A proposal is filed under its operation identity and never replaced: a new attempt is a
//! new operation and a new file. Reads validate the format version, the proposal's own
//! invariants, the complete `SourceChangeSet` it carries, and the operation it is filed
//! under. A directory cannot smuggle an unchecked change set into a proposal.

use crate::{
    resource_access::translation_store::{
        VersionedFile, atomic_write, lock, read_manifest, state_folder,
    },
    utilities::{
        chapter_operations::OperationId,
        source_update_proposal::{SOURCE_UPDATE_PROPOSAL_FORMAT_VERSION, SourceUpdateProposal},
    },
};
use anyhow::{Context, Result, ensure};
use std::path::PathBuf;

const PARTS: &[&str] = &[".iriebook", "translation", "source-updates"];

impl VersionedFile for SourceUpdateProposal {
    const FORMAT_VERSION: u32 = SOURCE_UPDATE_PROPOSAL_FORMAT_VERSION;
}

pub struct SourceUpdateProposalStore {
    edition: PathBuf,
}

impl SourceUpdateProposalStore {
    pub fn new(edition: impl Into<PathBuf>) -> Self {
        Self {
            edition: edition.into(),
        }
    }

    /// Publish a validated proposal under its operation identity. Existing proposals are
    /// never replaced: immutability is enforced by refusing the write.
    pub fn publish(&self, proposal: &SourceUpdateProposal) -> Result<()> {
        proposal.validate()?;
        let folder = state_folder(&self.edition, PARTS, true)?
            .context("Source-update proposal storage is unavailable")?;
        let root = state_folder(&self.edition, &[".iriebook"], false)?
            .context("Edition storage is missing")?;
        let _lock = lock(&root)?;
        let path = folder.join(format!("{}.json", proposal.provenance.operation));
        ensure!(
            !path.try_exists()?,
            "A source-update proposal already exists for this operation; proposals are immutable"
        );
        atomic_write(&path, proposal, false)
    }

    pub fn read(&self, operation: OperationId) -> Result<Option<SourceUpdateProposal>> {
        let Some(folder) = state_folder(&self.edition, PARTS, false)? else {
            return Ok(None);
        };
        let Some(proposal) =
            read_manifest::<SourceUpdateProposal>(&folder.join(format!("{operation}.json")))?
        else {
            return Ok(None);
        };
        proposal.validate()?;
        ensure!(
            proposal.provenance.operation == operation,
            "A source-update proposal is filed under a different operation"
        );
        Ok(Some(proposal))
    }

    /// Every readable proposal, oldest first. An unreadable proposal is an error, not
    /// silently skipped: a directory that cannot be interpreted must not look empty.
    pub fn list(&self) -> Result<Vec<SourceUpdateProposal>> {
        let Some(folder) = state_folder(&self.edition, PARTS, false)? else {
            return Ok(Vec::new());
        };
        let mut proposals = Vec::new();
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
                    "Source-update proposal file name is not an operation id: {}",
                    path.display()
                )
            })?;
            if let Some(proposal) = self.read(operation)? {
                proposals.push(proposal);
            }
        }
        proposals.sort_by_key(|proposal| proposal.provenance.created_at);
        Ok(proposals)
    }
}
