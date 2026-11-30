//! Pure edition-aware series equivalence rules.
//!
//! Discovery is a resource concern; selection is the algorithm that decides which registered
//! candidates are previous books for one request. It performs no I/O and returns candidates, not
//! renderer-shaped `SeriesBook` values.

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
        SeriesRequest::Unregistered { .. } => SeriesSelection::terminal(SeriesStatus::Unregistered),
        SeriesRequest::Registered {
            collection,
            position,
            identity,
            ..
        } => select_registered(collection, *position, identity, candidate_set),
    }
}

fn matches_identity(request: &SeriesIdentity, candidate: Option<&SeriesIdentity>) -> bool {
    match (request, candidate) {
        (SeriesIdentity::Original { .. }, Some(SeriesIdentity::Original { .. })) => true,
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

fn select_registered(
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
        .filter(|candidate| matches_identity(identity, candidate.registered_identity()))
        .cloned()
        .collect();

    selected.sort_by(|left, right| {
        left.position
            .cmp(&right.position)
            .then_with(|| left.book_path.cmp(&right.book_path))
    });
    let mut seen = HashSet::new();
    selected.retain(|candidate| {
        candidate
            .registered_identity()
            .is_some_and(|candidate_identity| seen.insert(candidate_identity.clone()))
    });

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

#[cfg(test)]
#[path = "series_selection_tests.rs"]
mod tests;
