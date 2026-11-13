//! Immutable companion proposal and append-only application records.
//!
//! Proposal files are published once under their id. Application records live in a separate
//! append-only folder and are unique per proposal. Reads validate the full record rather than
//! treating a malformed file as absent.

use crate::{
    resource_access::translation_store::{
        TranslationLockBusy, TranslationStore, TranslationWriteLock, atomic_write, lock,
        state_folder,
    },
    utilities::{
        companion_proposal::{
            COMPANION_APPLICATION_FORMAT_VERSION, COMPANION_PROPOSAL_FORMAT_VERSION,
            CompanionApplicationRecord, CompanionProposal, CompanionProposalId, CompanionViolation,
        },
        translation::EditionId,
    },
};
use anyhow::Result;
use std::{
    fmt::Debug,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum CompanionStoreError {
    #[error("companion proposal store is busy")]
    Busy,
    #[error("companion proposal record is missing")]
    Missing,
    #[error("companion proposal record is corrupt: {0}")]
    Corrupt(String),
    #[error("unsupported companion proposal format version {0}")]
    UnsupportedFormat(u32),
    #[error("companion proposal is immutable and already exists")]
    Immutable,
    #[error("companion proposal already has an application record")]
    AlreadyApplied,
    #[error("companion application record belongs to a different owner edition")]
    OwnerEditionMismatch,
    #[error("companion proposal store I/O: {0}")]
    Io(String),
    #[error(transparent)]
    Invalid(#[from] CompanionViolation),
}

/// A locked application transaction. Methods must not take the store lock again; the guard
/// owns it for the whole read/check/write/read-back/append sequence.
pub trait CompanionApplicationGuard: Send {
    fn read_proposal(
        &self,
        id: CompanionProposalId,
    ) -> Result<Option<CompanionProposal>, CompanionStoreError>;
    fn read_applications(
        &self,
        proposal: CompanionProposalId,
    ) -> Result<Vec<CompanionApplicationRecord>, CompanionStoreError>;
    fn append_application(
        &self,
        proposal: &CompanionProposal,
        record: &CompanionApplicationRecord,
    ) -> Result<(), CompanionStoreError>;
}

pub trait CompanionProposalStore: Send + Sync + Debug {
    fn publish_proposal(&self, proposal: &CompanionProposal) -> Result<(), CompanionStoreError>;
    fn read_proposal(
        &self,
        id: CompanionProposalId,
    ) -> Result<Option<CompanionProposal>, CompanionStoreError>;
    /// Read-only listing of every durable proposal. The read is all-or-nothing: a corrupt or
    /// unsupported record is typed, never silently skipped.
    fn list_proposals(&self) -> Result<Vec<CompanionProposal>, CompanionStoreError>;
    fn append_application(
        &self,
        proposal: &CompanionProposal,
        record: &CompanionApplicationRecord,
    ) -> Result<(), CompanionStoreError>;
    fn read_applications(
        &self,
        proposal: CompanionProposalId,
    ) -> Result<Vec<CompanionApplicationRecord>, CompanionStoreError>;
    fn owner_edition(&self) -> Result<EditionId, CompanionStoreError>;
    fn acquire_application_guard(
        &self,
    ) -> Result<Box<dyn CompanionApplicationGuard + '_>, CompanionStoreError>;
}

#[derive(Debug)]
pub struct LocalCompanionProposalStore {
    book_folder: PathBuf,
}

impl LocalCompanionProposalStore {
    pub fn new(book_folder: impl Into<PathBuf>) -> Self {
        Self {
            book_folder: book_folder.into(),
        }
    }

    fn root(&self, create: bool) -> Result<Option<PathBuf>, CompanionStoreError> {
        state_folder(
            &self.book_folder,
            &[".iriebook", "translation", "companion"],
            create,
        )
        .map_err(|error| CompanionStoreError::Io(error.to_string()))
    }

    fn proposal_path(root: &Path, id: CompanionProposalId) -> PathBuf {
        root.join("proposals").join(format!("{id}.json"))
    }

    fn application_folder(root: &Path, proposal: CompanionProposalId) -> PathBuf {
        root.join("applications").join(proposal.to_string())
    }
}

struct LocalApplicationGuard {
    root: PathBuf,
    owner_edition: EditionId,
    _lock: TranslationWriteLock,
}

impl CompanionApplicationGuard for LocalApplicationGuard {
    fn read_proposal(
        &self,
        id: CompanionProposalId,
    ) -> Result<Option<CompanionProposal>, CompanionStoreError> {
        read_proposal_at_root(&self.root, id)
    }

    fn read_applications(
        &self,
        proposal: CompanionProposalId,
    ) -> Result<Vec<CompanionApplicationRecord>, CompanionStoreError> {
        read_applications_at_root(&self.root, self.owner_edition, proposal)
    }

    fn append_application(
        &self,
        proposal: &CompanionProposal,
        record: &CompanionApplicationRecord,
    ) -> Result<(), CompanionStoreError> {
        append_application_at_root(&self.root, self.owner_edition, proposal, record)
    }
}

impl CompanionProposalStore for LocalCompanionProposalStore {
    fn publish_proposal(&self, proposal: &CompanionProposal) -> Result<(), CompanionStoreError> {
        proposal.validate()?;
        let root = self
            .root(true)?
            .ok_or_else(|| CompanionStoreError::Io("companion store is unavailable".into()))?;
        let _lock = lock(&root).map_err(map_lock_error)?;
        let path = Self::proposal_path(&root, proposal.id);
        if path.try_exists().map_err(io_error)? {
            return Err(CompanionStoreError::Immutable);
        }
        fs::create_dir_all(path.parent().expect("proposal path has parent")).map_err(io_error)?;
        atomic_write(&path, proposal, false)
            .map_err(|error| CompanionStoreError::Io(error.to_string()))
    }

    fn read_proposal(
        &self,
        id: CompanionProposalId,
    ) -> Result<Option<CompanionProposal>, CompanionStoreError> {
        let Some(root) = self.root(false)? else {
            return Ok(None);
        };
        read_proposal_at_root(&root, id)
    }

    fn list_proposals(&self) -> Result<Vec<CompanionProposal>, CompanionStoreError> {
        let Some(root) = self.root(false)? else {
            return Ok(Vec::new());
        };
        let folder = root.join("proposals");
        if !folder.exists() {
            return Ok(Vec::new());
        }

        let mut paths = Vec::new();
        for entry in fs::read_dir(&folder).map_err(io_error)? {
            let entry = entry.map_err(io_error)?;
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) == Some("json") {
                paths.push(path);
            }
        }
        paths.sort();

        let mut proposals: Vec<CompanionProposal> = Vec::with_capacity(paths.len());
        for path in paths {
            let Some(proposal) = read_proposal_json(&path)? else {
                continue;
            };
            proposal.validate()?;
            let file_stem = path
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or_default();
            if file_stem != proposal.id.to_string() {
                return Err(CompanionStoreError::Corrupt(
                    "proposal id does not match its file name".into(),
                ));
            }
            proposals.push(proposal);
        }
        proposals.sort_by(|left, right| {
            right
                .provenance
                .created_at
                .cmp(&left.provenance.created_at)
                .then_with(|| left.id.to_string().cmp(&right.id.to_string()))
        });
        Ok(proposals)
    }

    fn append_application(
        &self,
        proposal: &CompanionProposal,
        record: &CompanionApplicationRecord,
    ) -> Result<(), CompanionStoreError> {
        let guard = self.acquire_application_guard()?;
        guard.append_application(proposal, record)
    }

    fn read_applications(
        &self,
        proposal: CompanionProposalId,
    ) -> Result<Vec<CompanionApplicationRecord>, CompanionStoreError> {
        let owner_edition = self.owner_edition()?;
        let Some(root) = self.root(false)? else {
            return Err(CompanionStoreError::Missing);
        };
        read_applications_at_root(&root, owner_edition, proposal)
    }

    fn owner_edition(&self) -> Result<EditionId, CompanionStoreError> {
        TranslationStore::load_edition(&self.book_folder)
            .map_err(|error| CompanionStoreError::Io(error.to_string()))?
            .map(|edition| edition.edition_id)
            .ok_or(CompanionStoreError::OwnerEditionMismatch)
    }

    fn acquire_application_guard(
        &self,
    ) -> Result<Box<dyn CompanionApplicationGuard + '_>, CompanionStoreError> {
        let owner_edition = self.owner_edition()?;
        let root = self
            .root(true)?
            .ok_or_else(|| CompanionStoreError::Io("companion store is unavailable".into()))?;
        let lock = lock(&root).map_err(map_lock_error)?;
        Ok(Box::new(LocalApplicationGuard {
            root,
            owner_edition,
            _lock: lock,
        }))
    }
}

fn read_proposal_at_root(
    root: &Path,
    id: CompanionProposalId,
) -> Result<Option<CompanionProposal>, CompanionStoreError> {
    let path = LocalCompanionProposalStore::proposal_path(root, id);
    match read_proposal_json(&path)? {
        Some(proposal) => {
            proposal.validate()?;
            if proposal.id != id {
                return Err(CompanionStoreError::Corrupt(
                    "proposal id does not match its file name".into(),
                ));
            }
            Ok(Some(proposal))
        }
        None => Ok(None),
    }
}

fn read_applications_at_root(
    root: &Path,
    owner_edition: EditionId,
    proposal_id: CompanionProposalId,
) -> Result<Vec<CompanionApplicationRecord>, CompanionStoreError> {
    let Some(proposal) = read_proposal_at_root(root, proposal_id)? else {
        return Err(CompanionStoreError::Missing);
    };
    let folder = LocalCompanionProposalStore::application_folder(root, proposal.id);
    if !folder.exists() {
        return Ok(Vec::new());
    }
    let mut records = Vec::new();
    for entry in fs::read_dir(&folder).map_err(io_error)? {
        let entry = entry.map_err(io_error)?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("json") {
            continue;
        }
        let Some(record) = read_application_json(&path)? else {
            continue;
        };
        if record.owner_edition != owner_edition {
            return Err(CompanionStoreError::OwnerEditionMismatch);
        }
        record.validate(&proposal)?;
        records.push(record);
    }
    records.sort_by_key(|record| record.applied_at);
    Ok(records)
}

fn append_application_at_root(
    root: &Path,
    owner_edition: EditionId,
    proposal: &CompanionProposal,
    record: &CompanionApplicationRecord,
) -> Result<(), CompanionStoreError> {
    proposal.validate()?;
    let proposal_path = LocalCompanionProposalStore::proposal_path(root, proposal.id);
    let stored = read_proposal_json(&proposal_path)?.ok_or(CompanionStoreError::Missing)?;
    stored.validate()?;
    if stored != *proposal {
        return Err(CompanionStoreError::Corrupt(
            "caller proposal does not match the persisted proposal".into(),
        ));
    }
    if record.owner_edition != owner_edition {
        return Err(CompanionStoreError::OwnerEditionMismatch);
    }
    record.validate(&stored)?;
    let folder = LocalCompanionProposalStore::application_folder(root, proposal.id);
    fs::create_dir_all(&folder).map_err(io_error)?;
    for entry in fs::read_dir(&folder).map_err(io_error)? {
        let entry = entry.map_err(io_error)?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("json") {
            // A killed atomic write can leave a `.tmp-*` file here. `read_applications`
            // deliberately ignores it; append must do the same or it would falsely report
            // AlreadyApplied and wedge crash recovery forever.
            continue;
        }
        if let Some(existing) = read_application_json(&path)? {
            if existing.owner_edition != owner_edition {
                return Err(CompanionStoreError::OwnerEditionMismatch);
            }
            return Err(CompanionStoreError::AlreadyApplied);
        }
    }
    let path = folder.join(format!("{}.json", record.id));
    atomic_write(&path, record, false).map_err(|error| CompanionStoreError::Io(error.to_string()))
}

fn read_text(path: &Path) -> Result<Option<String>, CompanionStoreError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error(error)),
    }
}

/// Peek the raw version before typed deserialization. A v1 proposal would otherwise fail on
/// the v2 generation fields and be reported as corruption, which is the wrong refusal.
fn read_proposal_json(path: &Path) -> Result<Option<CompanionProposal>, CompanionStoreError> {
    let Some(text) = read_text(path)? else {
        return Ok(None);
    };
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| CompanionStoreError::Corrupt(error.to_string()))?;
    let version = value
        .get("format_version")
        .and_then(serde_json::Value::as_u64)
        .and_then(|version| u32::try_from(version).ok())
        .ok_or_else(|| {
            CompanionStoreError::Corrupt("companion proposal has no readable format_version".into())
        })?;
    if version != COMPANION_PROPOSAL_FORMAT_VERSION {
        return Err(CompanionStoreError::UnsupportedFormat(version));
    }
    serde_json::from_value(value)
        .map(Some)
        .map_err(|error| CompanionStoreError::Corrupt(error.to_string()))
}

fn read_application_json(
    path: &Path,
) -> Result<Option<CompanionApplicationRecord>, CompanionStoreError> {
    let Some(text) = read_text(path)? else {
        return Ok(None);
    };
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| CompanionStoreError::Corrupt(error.to_string()))?;
    let version = value
        .get("format_version")
        .and_then(serde_json::Value::as_u64)
        .and_then(|version| u32::try_from(version).ok())
        .ok_or_else(|| {
            CompanionStoreError::Corrupt(
                "companion application has no readable format_version".into(),
            )
        })?;
    if version != COMPANION_APPLICATION_FORMAT_VERSION {
        return Err(CompanionStoreError::UnsupportedFormat(version));
    }
    serde_json::from_value(value)
        .map(Some)
        .map_err(|error| CompanionStoreError::Corrupt(error.to_string()))
}

fn map_lock_error(error: anyhow::Error) -> CompanionStoreError {
    if error.downcast_ref::<TranslationLockBusy>().is_some() {
        CompanionStoreError::Busy
    } else {
        CompanionStoreError::Io(error.to_string())
    }
}

fn io_error(error: std::io::Error) -> CompanionStoreError {
    CompanionStoreError::Io(error.to_string())
}

#[allow(dead_code)]
fn _assert_error_is_send_sync() {
    fn assert<T: Send + Sync>() {}
    assert::<CompanionStoreError>();
}

#[cfg(test)]
#[path = "companion_proposal_store_tests.rs"]
mod tests;
