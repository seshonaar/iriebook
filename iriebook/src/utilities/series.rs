//! Pure edition-aware series values shared by discovery, selection, and publication.
//!
//! These values carry no I/O and no selection policy. The engine in
//! `engines::translation::series_selection` owns equivalence rules; the resource in
//! `resource_access::series_catalog` owns workspace discovery.

use crate::utilities::translation::{EditionId, LanguageTag, SourceId};
use std::path::{Path, PathBuf};

/// Stable registration identity for one series candidate.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SeriesIdentity {
    Original {
        source_id: SourceId,
    },
    Edition {
        edition_id: EditionId,
        source_id: SourceId,
        target_language: LanguageTag,
    },
}

/// A candidate's registration state. Unregistered legacy books still count as originals for
/// original-book selection; edition selection skips them and reports that fact rather than
/// silently treating them as nonexistent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeriesRegistration {
    Registered(SeriesIdentity),
    Unregistered,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesCandidate {
    pub book_path: PathBuf,
    pub collection: String,
    pub position: u32,
    pub title: String,
    pub author: String,
    pub registration: SeriesRegistration,
}

impl SeriesCandidate {
    pub fn registered_identity(&self) -> Option<&SeriesIdentity> {
        match &self.registration {
            SeriesRegistration::Registered(identity) => Some(identity),
            SeriesRegistration::Unregistered => None,
        }
    }
}

/// The complete discovery result. Issues are never hidden in the candidate list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SeriesCandidateSet {
    pub candidates: Vec<SeriesCandidate>,
    pub issues: Vec<SeriesDiscoveryIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeriesDiscoveryIssue {
    UnreadableMetadata {
        path: PathBuf,
    },
    UnparseableMetadata {
        path: PathBuf,
    },
    UnreadableManifest {
        path: PathBuf,
    },
    UnparseableManifest {
        path: PathBuf,
    },
    ConflictingManifests {
        path: PathBuf,
    },
    DuplicateIdentityConflict {
        identity: SeriesIdentity,
        paths: Vec<PathBuf>,
    },
    TraversalFailure {
        path: PathBuf,
    },
}

/// One typed request shared by CLI and UI callers. The request is derived from the canonical
/// `PublicationIdentity` plus metadata; it is never a second identity source.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SeriesRequest {
    Registered {
        book_path: PathBuf,
        collection: String,
        position: u32,
        identity: SeriesIdentity,
    },
    /// A legacy book with series metadata but no source manifest. It participates as an
    /// original book.
    Unregistered {
        book_path: PathBuf,
        collection: String,
        position: u32,
    },
    NotInSeries,
}

impl SeriesRequest {
    pub fn from_parts(
        book_path: &Path,
        collection: Option<&str>,
        position: Option<u32>,
        identity: Option<&SeriesIdentity>,
    ) -> Self {
        match (collection, position, identity) {
            (Some(collection), Some(position), Some(identity)) => Self::Registered {
                book_path: book_path.to_path_buf(),
                collection: collection.to_owned(),
                position,
                identity: identity.clone(),
            },
            (Some(collection), Some(position), None) => Self::Unregistered {
                book_path: book_path.to_path_buf(),
                collection: collection.to_owned(),
                position,
            },
            _ => Self::NotInSeries,
        }
    }

    pub fn book_path(&self) -> Option<&Path> {
        match self {
            Self::Registered { book_path, .. } | Self::Unregistered { book_path, .. } => {
                Some(book_path)
            }
            Self::NotInSeries => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SeriesSelection {
    pub selected: Vec<SeriesCandidate>,
    pub status: SeriesStatus,
    pub issues: Vec<SeriesDiscoveryIssue>,
    pub facts: Vec<SeriesFact>,
}

impl SeriesSelection {
    pub fn terminal(status: SeriesStatus) -> Self {
        Self {
            status,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SeriesStatus {
    #[default]
    NotInSeries,
    NoPreviousBooks,
    MissingEquivalent {
        target_language: LanguageTag,
    },
    Selected,
    Incomplete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeriesFact {
    UnregisteredCandidatesSkipped { count: usize },
}
