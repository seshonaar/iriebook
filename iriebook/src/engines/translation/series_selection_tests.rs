use super::*;
use crate::utilities::series::{
    SeriesCandidate, SeriesCandidateSet, SeriesDiscoveryIssue, SeriesFact, SeriesIdentity,
    SeriesRegistration, SeriesRequest, SeriesStatus,
};
use crate::utilities::translation::{EditionId, LanguageTag, SourceId};
use std::path::PathBuf;
use uuid::Uuid;

fn source_id(value: u128) -> SourceId {
    SourceId::from_uuid(Uuid::from_u128(value))
}

fn edition_id(value: u128) -> EditionId {
    EditionId::from_uuid(Uuid::from_u128(value))
}

fn original(path: &str, collection: &str, position: u32, id: u128, title: &str) -> SeriesCandidate {
    SeriesCandidate {
        book_path: PathBuf::from(path),
        collection: collection.to_owned(),
        position,
        title: title.to_owned(),
        author: "Author".to_owned(),
        registration: SeriesRegistration::Registered(SeriesIdentity::Original {
            source_id: source_id(id),
        }),
    }
}

fn edition(
    path: &str,
    collection: &str,
    position: u32,
    id: u128,
    target_language: &str,
) -> SeriesCandidate {
    SeriesCandidate {
        book_path: PathBuf::from(path),
        collection: collection.to_owned(),
        position,
        title: "Edition".to_owned(),
        author: "Author".to_owned(),
        registration: SeriesRegistration::Registered(SeriesIdentity::Edition {
            edition_id: edition_id(id),
            source_id: source_id(id + 1000),
            target_language: LanguageTag::parse(target_language).unwrap(),
        }),
    }
}

fn unregistered(path: &str, collection: &str, position: u32) -> SeriesCandidate {
    SeriesCandidate {
        book_path: PathBuf::from(path),
        collection: collection.to_owned(),
        position,
        title: "Legacy".to_owned(),
        author: "Author".to_owned(),
        registration: SeriesRegistration::Unregistered,
    }
}

fn original_request(collection: &str, position: u32, id: u128) -> SeriesRequest {
    SeriesRequest::Registered {
        book_path: PathBuf::from("current/book.md"),
        collection: collection.to_owned(),
        position,
        identity: SeriesIdentity::Original {
            source_id: source_id(id),
        },
    }
}

fn edition_request(collection: &str, position: u32, id: u128, target: &str) -> SeriesRequest {
    SeriesRequest::Registered {
        book_path: PathBuf::from("current/book.md"),
        collection: collection.to_owned(),
        position,
        identity: SeriesIdentity::Edition {
            edition_id: edition_id(id),
            source_id: source_id(id + 1000),
            target_language: LanguageTag::parse(target).unwrap(),
        },
    }
}

fn selected_titles(selection: &SeriesSelection) -> Vec<&str> {
    selection
        .selected
        .iter()
        .map(|candidate| candidate.title.as_str())
        .collect()
}

#[test]
fn original_selects_earlier_originals_and_legacy_unregistered_books() {
    let selection = select_series_previous_books(
        &original_request("Saga", 3, 1),
        SeriesCandidateSet {
            candidates: vec![
                original("c1/book.md", "Saga", 1, 10, "One"),
                original("c2/book.md", "Saga", 2, 11, "Two"),
                original("c3/book.md", "Saga", 3, 12, "Equal position"),
                original("other/book.md", "Other", 1, 13, "Other collection"),
                edition("edition/book.md", "Saga", 1, 14, "ro"),
                unregistered("legacy/book.md", "Saga", 1),
            ],
            issues: Vec::new(),
        },
    );

    assert_eq!(selection.status, SeriesStatus::Selected);
    assert_eq!(selected_titles(&selection), vec!["One", "Legacy", "Two"]);
    assert!(selection.facts.is_empty());
}

#[test]
fn edition_selects_only_same_target_language_editions() {
    let selection = select_series_previous_books(
        &edition_request("Saga", 3, 20, "ro"),
        SeriesCandidateSet {
            candidates: vec![
                edition("ro-one/book.md", "Saga", 1, 21, "ro"),
                edition("en-one/book.md", "Saga", 1, 22, "en"),
                original("original/book.md", "Saga", 1, 23, "Original"),
                edition("ro-two/book.md", "Saga", 2, 24, "ro"),
            ],
            issues: Vec::new(),
        },
    );

    assert_eq!(selection.status, SeriesStatus::Selected);
    assert_eq!(selected_titles(&selection), vec!["Edition", "Edition"]);
    assert!(selection.selected.iter().all(|candidate| matches!(
        candidate.registered_identity(),
        Some(SeriesIdentity::Edition {
            target_language,
            ..
        }) if target_language == &LanguageTag::parse("ro").unwrap()
    )));
}

#[test]
fn edition_missing_equivalent_does_not_fall_back() {
    let selection = select_series_previous_books(
        &edition_request("Saga", 3, 20, "ro"),
        SeriesCandidateSet {
            candidates: vec![
                original("original/book.md", "Saga", 1, 23, "Original"),
                edition("en-one/book.md", "Saga", 1, 22, "en"),
            ],
            issues: Vec::new(),
        },
    );

    assert_eq!(
        selection.status,
        SeriesStatus::MissingEquivalent {
            target_language: LanguageTag::parse("ro").unwrap()
        }
    );
    assert!(selection.selected.is_empty());
}

#[test]
fn edition_with_no_earlier_registered_candidates_has_no_previous_books() {
    let selection = select_series_previous_books(
        &edition_request("Saga", 1, 20, "ro"),
        SeriesCandidateSet {
            candidates: vec![edition("equal/book.md", "Saga", 1, 21, "ro")],
            issues: Vec::new(),
        },
    );

    assert_eq!(selection.status, SeriesStatus::NoPreviousBooks);
    assert!(selection.selected.is_empty());
}

#[test]
fn original_with_only_earlier_editions_has_no_previous_books() {
    let selection = select_series_previous_books(
        &original_request("Saga", 3, 1),
        SeriesCandidateSet {
            candidates: vec![edition("translation/book.md", "Saga", 1, 21, "ro")],
            issues: Vec::new(),
        },
    );

    assert_eq!(selection.status, SeriesStatus::NoPreviousBooks);
    assert!(selection.selected.is_empty());
}

#[test]
fn current_identity_is_excluded_even_at_an_earlier_position() {
    let selection = select_series_previous_books(
        &original_request("Saga", 3, 1),
        SeriesCandidateSet {
            candidates: vec![
                original("same/book.md", "Saga", 1, 1, "Same identity"),
                original("other/book.md", "Saga", 2, 2, "Other identity"),
            ],
            issues: Vec::new(),
        },
    );

    assert_eq!(selection.status, SeriesStatus::Selected);
    assert_eq!(selected_titles(&selection), vec!["Other identity"]);
}

#[test]
fn current_edition_identity_is_excluded_even_at_an_earlier_position() {
    let selection = select_series_previous_books(
        &edition_request("Saga", 3, 20, "ro"),
        SeriesCandidateSet {
            candidates: vec![
                edition("current-copy/book.md", "Saga", 1, 20, "ro"),
                edition("other/book.md", "Saga", 2, 21, "ro"),
            ],
            issues: Vec::new(),
        },
    );

    assert_eq!(selection.status, SeriesStatus::Selected);
    assert_eq!(selection.selected.len(), 1);
    assert!(matches!(
        selection.selected[0].registered_identity(),
        Some(SeriesIdentity::Edition { edition_id: id, .. }) if *id == edition_id(21)
    ));
}

#[test]
fn exact_duplicates_are_removed_deterministically() {
    let candidate = original("same/book.md", "Saga", 1, 10, "Duplicate");
    let selection = select_series_previous_books(
        &original_request("Saga", 3, 1),
        SeriesCandidateSet {
            candidates: vec![candidate.clone(), candidate],
            issues: Vec::new(),
        },
    );

    assert_eq!(selection.status, SeriesStatus::Selected);
    assert_eq!(selected_titles(&selection), vec!["Duplicate"]);
}

#[test]
fn an_issue_over_an_empty_selection_is_incomplete() {
    let selection = select_series_previous_books(
        &edition_request("Saga", 3, 20, "ro"),
        SeriesCandidateSet {
            candidates: vec![original("original/book.md", "Saga", 1, 23, "Original")],
            issues: vec![SeriesDiscoveryIssue::TraversalFailure {
                path: PathBuf::from("unreadable"),
            }],
        },
    );

    assert_eq!(selection.status, SeriesStatus::Incomplete);
    assert_eq!(selection.issues.len(), 1);
    assert!(selection.selected.is_empty());
}

#[test]
fn selected_books_carry_issues_instead_of_reporting_incomplete() {
    let selection = select_series_previous_books(
        &original_request("Saga", 3, 1),
        SeriesCandidateSet {
            candidates: vec![original("previous/book.md", "Saga", 1, 10, "Previous")],
            issues: vec![SeriesDiscoveryIssue::TraversalFailure {
                path: PathBuf::from("unreadable"),
            }],
        },
    );

    assert_eq!(selection.status, SeriesStatus::Selected);
    assert_eq!(selected_titles(&selection), vec!["Previous"]);
    assert_eq!(selection.issues.len(), 1);
}

#[test]
fn missing_equivalent_is_never_reported_over_an_issue() {
    let selection = select_series_previous_books(
        &edition_request("Saga", 3, 20, "ro"),
        SeriesCandidateSet {
            candidates: vec![edition("en/book.md", "Saga", 1, 22, "en")],
            issues: vec![SeriesDiscoveryIssue::UnparseableMetadata {
                path: PathBuf::from("broken/metadata.yaml"),
            }],
        },
    );

    assert_eq!(selection.status, SeriesStatus::Incomplete);
}

#[test]
fn edition_skips_unregistered_candidates_and_reports_them() {
    let selection = select_series_previous_books(
        &edition_request("Saga", 3, 20, "ro"),
        SeriesCandidateSet {
            candidates: vec![
                unregistered("legacy-one/book.md", "Saga", 1),
                unregistered("legacy-two/book.md", "Saga", 2),
                unregistered("other/book.md", "Other", 1),
            ],
            issues: Vec::new(),
        },
    );

    assert_eq!(selection.status, SeriesStatus::NoPreviousBooks);
    assert!(selection.selected.is_empty());
    assert_eq!(
        selection.facts,
        vec![SeriesFact::UnregisteredCandidatesSkipped { count: 2 }]
    );
}

#[test]
fn collection_and_position_are_exact() {
    let selection = select_series_previous_books(
        &original_request("Saga", 2, 1),
        SeriesCandidateSet {
            candidates: vec![
                original("case/book.md", "saga", 1, 10, "Wrong case"),
                original("equal/book.md", "Saga", 2, 11, "Equal position"),
            ],
            issues: Vec::new(),
        },
    );

    assert_eq!(selection.status, SeriesStatus::NoPreviousBooks);
    assert!(selection.selected.is_empty());
}

#[test]
fn unregistered_original_selects_registered_and_unregistered_originals() {
    let selection = select_series_previous_books(
        &SeriesRequest::Unregistered {
            book_path: PathBuf::from("current/book.md"),
            collection: "Saga".to_owned(),
            position: 4,
        },
        SeriesCandidateSet {
            candidates: vec![
                original("registered/book.md", "Saga", 1, 10, "Registered One"),
                unregistered("legacy/book.md", "Saga", 2),
                edition("translated/book.md", "Saga", 1, 11, "ro"),
                original("later/book.md", "Saga", 4, 12, "Later"),
                unregistered("other/book.md", "Other", 1),
            ],
            issues: Vec::new(),
        },
    );

    assert_eq!(selection.status, SeriesStatus::Selected);
    assert_eq!(
        selected_titles(&selection),
        vec!["Registered One", "Legacy"]
    );
    assert!(selection.facts.is_empty());
}

#[test]
fn terminal_requests_do_not_select() {
    let selection = select_series_previous_books(
        &SeriesRequest::NotInSeries,
        SeriesCandidateSet {
            candidates: vec![original("previous/book.md", "Saga", 1, 10, "Previous")],
            issues: Vec::new(),
        },
    );
    assert_eq!(selection.status, SeriesStatus::NotInSeries);
    assert!(selection.selected.is_empty());
}
