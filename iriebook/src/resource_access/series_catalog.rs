//! Workspace discovery for edition-aware series selection.
//!
//! Discovery shapes candidates and reports every incomplete read as a typed issue. It applies no
//! collection, language, position, or title equivalence policy; that belongs to the pure engine.

use crate::resource_access::{file, translation_store::TranslationStore};
use crate::utilities::series::{
    SeriesCandidate, SeriesCandidateSet, SeriesDiscoveryIssue, SeriesIdentity, SeriesRegistration,
};
use std::fs;
use std::path::{Path, PathBuf};

pub trait SeriesCandidateProvider: Send + Sync {
    fn candidates(&self) -> SeriesCandidateSet;
}

pub struct WorkspaceSeriesCandidateProvider {
    workspace_path: PathBuf,
}

impl WorkspaceSeriesCandidateProvider {
    pub fn new(workspace_path: PathBuf) -> Self {
        Self { workspace_path }
    }
}

impl SeriesCandidateProvider for WorkspaceSeriesCandidateProvider {
    fn candidates(&self) -> SeriesCandidateSet {
        let mut set = SeriesCandidateSet::default();
        let search_root = series_search_root(&self.workspace_path);
        let mut metadata_paths = Vec::new();
        collect_metadata_paths(&search_root, &mut metadata_paths, &mut set.issues);

        for metadata_path in metadata_paths {
            if let Some(candidate) = read_candidate(&metadata_path, &mut set.issues) {
                set.candidates.push(candidate);
            }
        }

        resolve_duplicate_identities(&mut set);
        set.candidates.sort_by(|left, right| {
            left.position
                .cmp(&right.position)
                .then_with(|| left.book_path.cmp(&right.book_path))
        });
        set
    }
}

fn read_candidate(
    metadata_path: &Path,
    issues: &mut Vec<SeriesDiscoveryIssue>,
) -> Option<SeriesCandidate> {
    let book_path = metadata_path.with_file_name("book.md");
    let metadata = match file::load_metadata(&book_path) {
        Ok(Some(metadata)) => metadata,
        Ok(None) => return None,
        Err(error) => {
            issues.push(metadata_issue(metadata_path, error));
            return None;
        }
    };

    let collection = metadata.belongs_to_collection?;
    let position = metadata.group_position?;
    let folder = metadata_path.parent().unwrap_or(Path::new("."));

    let edition = match TranslationStore::load_edition(folder) {
        Ok(edition) => edition,
        Err(error) => {
            issues.push(manifest_issue(folder, error));
            return None;
        }
    };
    let source = match TranslationStore::load_source(folder) {
        Ok(source) => source,
        Err(error) => {
            issues.push(manifest_issue(folder, error));
            return None;
        }
    };

    let registration = match (edition, source) {
        (Some(_), Some(_)) => {
            issues.push(SeriesDiscoveryIssue::ConflictingManifests {
                path: folder.to_path_buf(),
            });
            return None;
        }
        (Some(edition), None) => SeriesRegistration::Registered(SeriesIdentity::Edition {
            edition_id: edition.edition_id,
            source_id: edition.source_id,
            target_language: edition.target_language,
        }),
        (None, Some(source)) => SeriesRegistration::Registered(SeriesIdentity::Original {
            source_id: source.source_id,
        }),
        (None, None) => SeriesRegistration::Unregistered,
    };

    Some(SeriesCandidate {
        book_path,
        collection,
        position,
        title: metadata.title,
        author: metadata.author,
        registration,
    })
}

fn metadata_issue(path: &Path, error: anyhow::Error) -> SeriesDiscoveryIssue {
    if is_io_error(&error) {
        SeriesDiscoveryIssue::UnreadableMetadata {
            path: path.to_path_buf(),
        }
    } else {
        SeriesDiscoveryIssue::UnparseableMetadata {
            path: path.to_path_buf(),
        }
    }
}

fn manifest_issue(path: &Path, error: anyhow::Error) -> SeriesDiscoveryIssue {
    if is_io_error(&error) {
        SeriesDiscoveryIssue::UnreadableManifest {
            path: path.to_path_buf(),
        }
    } else {
        SeriesDiscoveryIssue::UnparseableManifest {
            path: path.to_path_buf(),
        }
    }
}

fn is_io_error(error: &anyhow::Error) -> bool {
    error
        .chain()
        .any(|cause| cause.downcast_ref::<std::io::Error>().is_some())
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum SeriesIdentityKey {
    Original(crate::utilities::translation::SourceId),
    Edition(crate::utilities::translation::EditionId),
}

fn identity_key(identity: &SeriesIdentity) -> SeriesIdentityKey {
    match identity {
        SeriesIdentity::Original { source_id } => SeriesIdentityKey::Original(*source_id),
        SeriesIdentity::Edition { edition_id, .. } => SeriesIdentityKey::Edition(*edition_id),
    }
}

fn resolve_duplicate_identities(set: &mut SeriesCandidateSet) {
    let mut groups: Vec<(SeriesIdentityKey, Vec<SeriesCandidate>)> = Vec::new();
    let mut unregistered = Vec::new();

    for candidate in set.candidates.drain(..) {
        let Some(identity) = candidate.registered_identity() else {
            unregistered.push(candidate);
            continue;
        };
        let key = identity_key(identity);
        if let Some((_, group)) = groups.iter_mut().find(|(existing, _)| existing == &key) {
            group.push(candidate);
        } else {
            groups.push((key, vec![candidate]));
        }
    }

    let mut kept = unregistered;
    for (_, group) in groups {
        if group.len() == 1 {
            kept.extend(group);
            continue;
        }

        let first = &group[0];
        if group.iter().all(|candidate| candidate == first) {
            kept.push(first.clone());
            continue;
        }

        let identity = first
            .registered_identity()
            .expect("registered group contains an identity")
            .clone();
        let mut paths: Vec<PathBuf> = group
            .iter()
            .map(|candidate| candidate.book_path.clone())
            .collect();
        paths.sort();
        set.issues
            .push(SeriesDiscoveryIssue::DuplicateIdentityConflict { identity, paths });
    }

    set.candidates = kept;
}

fn series_search_root(path: &Path) -> PathBuf {
    if path.join("metadata.yaml").exists() {
        return path.parent().unwrap_or(path).to_path_buf();
    }

    path.to_path_buf()
}

fn collect_metadata_paths(
    dir: &Path,
    paths: &mut Vec<PathBuf>,
    issues: &mut Vec<SeriesDiscoveryIssue>,
) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => {
            issues.push(SeriesDiscoveryIssue::TraversalFailure {
                path: dir.to_path_buf(),
            });
            return;
        }
    };

    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                issues.push(SeriesDiscoveryIssue::TraversalFailure {
                    path: dir.to_path_buf(),
                });
                continue;
            }
        };
        let path = entry.path();

        if path.is_dir() {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if matches!(name, ".git" | "target" | "yard" | "irie" | "node_modules") {
                continue;
            }
            collect_metadata_paths(&path, paths, issues);
        } else if path.file_name().and_then(|name| name.to_str()) == Some("metadata.yaml") {
            paths.push(path);
        }
    }
}

#[cfg(test)]
#[path = "series_catalog_tests.rs"]
mod tests;
