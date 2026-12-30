//! Pure edition-aware series equivalence rules.
//!
//! Discovery is a resource concern; selection is the algorithm that decides which registered
//! candidates are previous books for one request. It performs no I/O and returns candidates, not
//! renderer-shaped `SeriesBook` values.
//!
//! Unregistered legacy books still participate in original-book selection as originals because
//! they predate source manifests; translated editions always compare registered editions.

use crate::utilities::series::{
    SeriesCandidate, SeriesCandidateSet, SeriesFact, SeriesIdentity, SeriesRegistration,
    SeriesRequest, SeriesSelection, SeriesStatus,
};
use std::collections::HashSet;

pub fn select_series_previous_books(
    request: &SeriesRequest,
    candidate_set: SeriesCandidateSet,
) -> SeriesSelection {
    match request {
        SeriesRequest::NotInSeries => SeriesSelection::terminal(SeriesStatus::NotInSeries),
        SeriesRequest::Unregistered {
            collection,
            position,
            ..
        } => select_originals(collection, *position, None, candidate_set),
        SeriesRequest::Registered {
            collection,
            position,
            identity,
            ..
        } => match identity {
            SeriesIdentity::Original { .. } => {
                select_originals(collection, *position, Some(identity), candidate_set)
            }
            SeriesIdentity::Edition { .. } => {
                select_editions(collection, *position, identity, candidate_set)
            }
        },
    }
}

fn select_originals(
    collection: &str,
    position: u32,
    identity: Option<&SeriesIdentity>,
    candidate_set: SeriesCandidateSet,
) -> SeriesSelection {
    let SeriesCandidateSet { candidates, issues } = candidate_set;
    let mut selected: Vec<SeriesCandidate> = candidates
        .into_iter()
        .filter(|candidate| candidate.collection == collection && candidate.position < position)
        .filter(|candidate| match &candidate.registration {
            SeriesRegistration::Unregistered => true,
            SeriesRegistration::Registered(candidate_identity) => {
                matches!(candidate_identity, SeriesIdentity::Original { .. })
                    && identity.is_none_or(|current| candidate_identity != current)
            }
        })
        .collect();

    sort_and_deduplicate(&mut selected);
    let status = if !selected.is_empty() {
        SeriesStatus::Selected
    } else if !issues.is_empty() {
        SeriesStatus::Incomplete
    } else {
        SeriesStatus::NoPreviousBooks
    };

    SeriesSelection {
        selected,
        status,
        issues,
        facts: Vec::new(),
    }
}

fn select_editions(
    collection: &str,
    position: u32,
    identity: &SeriesIdentity,
    candidate_set: SeriesCandidateSet,
) -> SeriesSelection {
    let SeriesCandidateSet { candidates, issues } = candidate_set;
    let mut unregistered_skipped = 0;
    let mut registered_in_range = Vec::new();

    for candidate in candidates {
        if candidate.collection != collection || candidate.position >= position {
            continue;
        }
        match &candidate.registration {
            SeriesRegistration::Unregistered => unregistered_skipped += 1,
            SeriesRegistration::Registered(candidate_identity) => {
                if candidate_identity == identity {
                    continue;
                }
                registered_in_range.push(candidate);
            }
        }
    }

    let mut selected: Vec<SeriesCandidate> = registered_in_range
        .iter()
        .filter(|candidate| matches_edition_language(identity, candidate.registered_identity()))
        .cloned()
        .collect();

    sort_and_deduplicate(&mut selected);

    let status = if !selected.is_empty() {
        SeriesStatus::Selected
    } else if !issues.is_empty() {
        SeriesStatus::Incomplete
    } else if let SeriesIdentity::Edition {
        target_language, ..
    } = identity
    {
        if registered_in_range.is_empty() {
            SeriesStatus::NoPreviousBooks
        } else {
            SeriesStatus::MissingEquivalent {
                target_language: target_language.clone(),
            }
        }
    } else {
        SeriesStatus::NoPreviousBooks
    };

    let facts = if unregistered_skipped == 0 {
        Vec::new()
    } else {
        vec![SeriesFact::UnregisteredCandidatesSkipped {
            count: unregistered_skipped,
        }]
    };

    SeriesSelection {
        selected,
        status,
        issues,
        facts,
    }
}

fn matches_edition_language(identity: &SeriesIdentity, candidate: Option<&SeriesIdentity>) -> bool {
    match (identity, candidate) {
        (
            SeriesIdentity::Edition {
                target_language, ..
            },
            Some(SeriesIdentity::Edition {
                target_language: candidate_language,
                ..
            }),
        ) => target_language == candidate_language,
        _ => false,
    }
}

fn sort_and_deduplicate(selected: &mut Vec<SeriesCandidate>) {
    selected.sort_by(|left, right| {
        left.position
            .cmp(&right.position)
            .then_with(|| left.book_path.cmp(&right.book_path))
    });
    let mut seen = HashSet::new();
    selected.retain(|candidate| {
        candidate
            .registered_identity()
            .is_none_or(|candidate_identity| seen.insert(candidate_identity.clone()))
    });
}

#[cfg(test)]
#[path = "series_selection_tests.rs"]
mod tests;
