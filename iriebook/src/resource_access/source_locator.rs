//! Identity-only lookup of a companion source folder.
//!
//! A translation edition records the original source it descends from by `SourceId`. The source
//! folder is found by reading manifests, never by title, a caller-supplied path, or a
//! `BookIdentity` view. The lookup is total: missing, ambiguous, conflicting and unreadable
//! evidence is typed.

use crate::{
    resource_access::{
        translation_store::TranslationStore,
        workspace_walk::{WorkspaceWalkIssue, walk_workspace_directories},
    },
    utilities::translation::{EditionId, LanguageTag, SourceId},
};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceLocatorKey {
    Original(SourceId),
    Edition(EditionId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLocation {
    pub book_folder: PathBuf,
    pub manuscript: PathBuf,
    pub identity: SourceLocatorKey,
    /// The source text language when the source is itself an edition. An original source has no
    /// language in its manifest; its owning edition supplies the source language.
    pub source_language: Option<LanguageTag>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SourceLocatorError {
    #[error("source identity {key:?} is missing")]
    Missing { key: SourceLocatorKey },
    #[error("source identity {key:?} is ambiguous")]
    Ambiguous {
        key: SourceLocatorKey,
        paths: Vec<PathBuf>,
    },
    #[error("both source and edition manifests exist at {path}")]
    ConflictingManifests { path: PathBuf },
    #[error("source manifest is unreadable at {path}")]
    UnreadableManifest { path: PathBuf },
    #[error("source manifest is unparseable at {path}")]
    UnparseableManifest { path: PathBuf },
    #[error("workspace traversal failed at {path}")]
    TraversalFailure { path: PathBuf },
}

pub trait SourceFolderLocator: Send + Sync {
    fn locate(
        &self,
        workspace_root: &Path,
        key: SourceLocatorKey,
    ) -> Result<SourceLocation, SourceLocatorError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct WorkspaceSourceFolderLocator;

impl SourceFolderLocator for WorkspaceSourceFolderLocator {
    fn locate(
        &self,
        workspace_root: &Path,
        key: SourceLocatorKey,
    ) -> Result<SourceLocation, SourceLocatorError> {
        let mut directories = Vec::new();
        let mut walk_issues = Vec::new();
        walk_workspace_directories(
            workspace_root,
            &mut |directory| directories.push(directory.to_path_buf()),
            &mut walk_issues,
        );

        let mut hits = Vec::new();
        let mut issues: Vec<SourceLocatorError> = walk_issues
            .into_iter()
            .map(|issue| match issue {
                WorkspaceWalkIssue::TraversalFailure { path } => {
                    SourceLocatorError::TraversalFailure { path }
                }
            })
            .collect();

        for directory in directories {
            match key {
                SourceLocatorKey::Original(source_id) => match original_at(&directory, source_id) {
                    Ok(Some(location)) => hits.push(location),
                    Ok(None) => {}
                    Err(error) => issues.push(error),
                },
                SourceLocatorKey::Edition(edition_id) => match edition_at(&directory, edition_id) {
                    Ok(Some(location)) => hits.push(location),
                    Ok(None) => {}
                    Err(error) => issues.push(error),
                },
            }
        }

        if !issues.is_empty() {
            issues.sort_by_key(|issue| format!("{issue:?}"));
            return Err(issues.remove(0));
        }
        match hits.len() {
            0 => Err(SourceLocatorError::Missing { key }),
            1 => Ok(hits.remove(0)),
            _ => {
                let mut paths: Vec<PathBuf> = hits
                    .into_iter()
                    .map(|location| location.book_folder)
                    .collect();
                paths.sort();
                Err(SourceLocatorError::Ambiguous { key, paths })
            }
        }
    }
}

fn original_at(
    directory: &Path,
    expected: SourceId,
) -> Result<Option<SourceLocation>, SourceLocatorError> {
    let project = directory.join(".iriebook/translations/project.json");
    if !project.exists() {
        return Ok(None);
    }
    let source = TranslationStore::load_source(directory)
        .map_err(|error| manifest_issue(&project, error))?;
    let Some(source) = source else {
        return Ok(None);
    };
    if source.source_id != expected {
        return Ok(None);
    }
    if directory
        .join(".iriebook/translation/edition.json")
        .exists()
    {
        TranslationStore::load_edition(directory).map_err(|error| {
            manifest_issue(&directory.join(".iriebook/translation/edition.json"), error)
        })?;
        return Err(SourceLocatorError::ConflictingManifests {
            path: directory.to_path_buf(),
        });
    }
    Ok(Some(SourceLocation {
        book_folder: directory.to_path_buf(),
        manuscript: directory.join(source.manuscript),
        identity: SourceLocatorKey::Original(expected),
        source_language: None,
    }))
}

fn edition_at(
    directory: &Path,
    expected: EditionId,
) -> Result<Option<SourceLocation>, SourceLocatorError> {
    let edition_path = directory.join(".iriebook/translation/edition.json");
    if !edition_path.exists() {
        return Ok(None);
    }
    let edition = TranslationStore::load_edition(directory)
        .map_err(|error| manifest_issue(&edition_path, error))?;
    let Some(edition) = edition else {
        return Ok(None);
    };
    if edition.edition_id != expected {
        return Ok(None);
    }
    if directory
        .join(".iriebook/translations/project.json")
        .exists()
    {
        TranslationStore::load_source(directory).map_err(|error| {
            manifest_issue(
                &directory.join(".iriebook/translations/project.json"),
                error,
            )
        })?;
        return Err(SourceLocatorError::ConflictingManifests {
            path: directory.to_path_buf(),
        });
    }
    Ok(Some(SourceLocation {
        book_folder: directory.to_path_buf(),
        manuscript: directory.join(edition.manuscript),
        identity: SourceLocatorKey::Edition(expected),
        source_language: Some(edition.target_language),
    }))
}

fn manifest_issue(path: &Path, error: anyhow::Error) -> SourceLocatorError {
    if error
        .chain()
        .any(|cause| cause.downcast_ref::<std::io::Error>().is_some())
    {
        SourceLocatorError::UnreadableManifest {
            path: path.to_path_buf(),
        }
    } else {
        SourceLocatorError::UnparseableManifest {
            path: path.to_path_buf(),
        }
    }
}

#[cfg(test)]
#[path = "source_locator_tests.rs"]
mod tests;
