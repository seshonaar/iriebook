//! M5.1: deterministic paragraph-level source changes.

use iriebook::engines::traits::SourceEvolutionEngine;
use iriebook::engines::translation::contracts::SourceChanges;
use iriebook::utilities::source_evolution::{
    SOURCE_CHANGE_ALGORITHM, SourceChangeKind, SourceChangeSet,
};

fn diff(covered: &str, observed: &str) -> SourceChangeSet {
    SourceChanges.diff(covered, observed).unwrap()
}

#[test]
fn no_change_produces_an_empty_set_with_algorithm_and_digest() {
    let set = diff("One.\n\nTwo.\n", "One.\n\nTwo.\n");
    assert!(set.is_empty());
    assert_eq!(set.algorithm, SOURCE_CHANGE_ALGORITHM);
    assert_eq!(set.digest.as_str().len(), 64);
    set.validate().unwrap();
}

#[test]
fn a_replaced_paragraph_is_one_change_with_exact_spans() {
    let covered = "One.\n\nTwo.\n\nThree.\n";
    let observed = "One.\n\nChanged.\n\nThree.\n";
    let set = diff(covered, observed);
    assert_eq!(set.changes.len(), 1);
    let change = &set.changes[0];
    assert_eq!(change.kind, SourceChangeKind::Replace);
    assert_eq!(change.old.text, "Two.");
    assert_eq!(change.new.text, "Changed.");
    assert_eq!(
        &covered[change.old.start..change.old.end],
        change.old.text.as_str()
    );
    assert_eq!(
        &observed[change.new.start..change.new.end],
        change.new.text.as_str()
    );
}

#[test]
fn an_inserted_paragraph_is_an_empty_old_span_at_the_insertion_point() {
    let covered = "One.\n\nTwo.\n";
    let observed = "One.\n\nInserted.\n\nTwo.\n";
    let set = diff(covered, observed);
    assert_eq!(set.changes.len(), 1);
    let change = &set.changes[0];
    assert_eq!(change.kind, SourceChangeKind::Insert);
    assert!(change.old.text.is_empty());
    assert_eq!(change.old.start, change.old.end);
    assert_eq!(change.new.text, "Inserted.");
    assert_eq!(change.old.start, "One.\n\n".len());
}

#[test]
fn a_deleted_paragraph_leaves_an_empty_new_span_at_the_deletion_point() {
    let covered = "One.\n\nTwo.\n";
    let observed = "One.\n";
    let set = diff(covered, observed);
    assert_eq!(set.changes.len(), 1);
    let change = &set.changes[0];
    assert_eq!(change.kind, SourceChangeKind::Delete);
    assert_eq!(change.old.text, "Two.");
    assert!(change.new.text.is_empty());
    assert_eq!(change.new.start, change.new.end);
}

#[test]
fn several_accumulated_changes_are_ordered_and_disjoint() {
    let covered = "One.\n\nTwo.\n\nThree.\n\nFour.\n";
    let observed = "Changed one.\n\nTwo.\n\nFour.\n\nInserted.\n";
    let set = diff(covered, observed);
    assert_eq!(set.changes.len(), 3);
    assert_eq!(set.changes[0].kind, SourceChangeKind::Replace);
    assert_eq!(set.changes[0].old.text, "One.");
    assert_eq!(set.changes[1].kind, SourceChangeKind::Delete);
    assert_eq!(set.changes[1].old.text, "Three.");
    assert_eq!(set.changes[2].kind, SourceChangeKind::Insert);
    assert_eq!(set.changes[2].new.text, "Inserted.");
    for pair in set.changes.windows(2) {
        assert!(pair[0].old.end <= pair[1].old.start);
        assert!(pair[0].new.end <= pair[1].new.start);
    }
}

#[test]
fn repeated_runs_produce_identical_identities_and_digests() {
    let covered = "One.\n\nTwo.\n\nThree.\n";
    let observed = "One changed.\n\nTwo.\n\nThree changed.\n";
    let first = diff(covered, observed);
    let second = diff(covered, observed);
    assert_eq!(first, second);
}

#[test]
fn different_changes_do_not_collide() {
    let left = diff("A.\n\nB.\n", "A.\n\nC.\n");
    let right = diff("A.\n\nB.\n", "A.\n\nD.\n");
    assert_ne!(left.changes[0].id, right.changes[0].id);
}

#[test]
fn unicode_offsets_are_byte_ranges_into_each_source() {
    let covered = "Început.\n\nȚară veche.\n";
    let observed = "Început.\n\nȚară nouă.\n";
    let set = diff(covered, observed);
    let change = &set.changes[0];
    assert_eq!(change.kind, SourceChangeKind::Replace);
    assert_eq!(&covered[change.old.start..change.old.end], "Țară veche.");
    assert_eq!(&observed[change.new.start..change.new.end], "Țară nouă.");
}

#[test]
fn crlf_paragraph_boundaries_are_preserved() {
    let covered = "One.\r\n\r\nTwo.\r\n";
    let observed = "One.\r\n\r\nChanged.\r\n";
    let set = diff(covered, observed);
    assert_eq!(set.changes.len(), 1);
    assert_eq!(set.changes[0].old.text, "Two.");
    assert_eq!(set.changes[0].new.text, "Changed.");
}

#[test]
fn empty_sources_are_valid_ends_of_the_range() {
    let inserted = diff("", "One.\n");
    assert_eq!(inserted.changes.len(), 1);
    assert_eq!(inserted.changes[0].kind, SourceChangeKind::Insert);
    assert_eq!(inserted.changes[0].old.start, 0);
    assert_eq!(inserted.changes[0].old.end, 0);

    let deleted = diff("One.\n", "");
    assert_eq!(deleted.changes.len(), 1);
    assert_eq!(deleted.changes[0].kind, SourceChangeKind::Delete);
    assert_eq!(deleted.changes[0].new.start, 0);
    assert_eq!(deleted.changes[0].new.end, 0);

    assert!(diff("", "").is_empty());
}

#[test]
fn identical_change_context_gets_distinct_occurrence_identities() {
    let covered = "A.\n\nX.\n\nA.\n";
    let observed = "B.\n\nX.\n\nB.\n";
    let set = diff(covered, observed);
    assert_eq!(set.changes.len(), 2);
    assert_ne!(set.changes[0].id, set.changes[1].id);
}

#[test]
fn change_identities_are_lowercase_sha256_strings() {
    let set = diff("One.\n", "Two.\n");
    let id = set.changes[0].id.as_str();
    assert_eq!(id.len(), 64);
    assert!(
        id.bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    );
}

#[test]
fn blank_line_formatting_alone_is_not_a_prose_change() {
    let set = diff("One.\n\nTwo.\n", "One.\n\n\nTwo.\n");
    assert!(set.is_empty());
}

#[test]
fn splitting_one_paragraph_into_two_is_a_replace_with_the_separator_preserved() {
    let covered = "One long paragraph.\n";
    let observed = "One long.\n\nParagraph.\n";
    let set = diff(covered, observed);
    assert_eq!(set.changes.len(), 1);
    let change = &set.changes[0];
    assert_eq!(change.kind, SourceChangeKind::Replace);
    assert_eq!(change.old.text, "One long paragraph.");
    assert_eq!(change.new.text, "One long.\n\nParagraph.");
    assert_eq!(
        &observed[change.new.start..change.new.end],
        change.new.text.as_str()
    );
}

#[test]
fn a_change_set_round_trips_through_json() {
    let set = diff("One.\n\nTwo.\n", "One.\n\nChanged.\n\nThree.\n");
    let encoded = serde_json::to_string(&set).unwrap();
    let decoded: SourceChangeSet = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, set);
    decoded.validate().unwrap();
}

#[test]
fn a_change_set_rejects_unordered_or_overlapping_changes() {
    let covered = "A.\n\nKeep.\n\nB.\n\nC.\n";
    let observed = "X.\n\nKeep.\n\nY.\n\nC.\n";
    let mut set = diff(covered, observed);
    assert_eq!(set.changes.len(), 2);
    set.changes.swap(0, 1);
    assert!(set.validate().is_err());

    let mut set = diff(covered, observed);
    let overlap_start = set.changes[0].old.start;
    let overlap_end = set.changes[0].old.end;
    set.changes[1].old.start = overlap_start;
    set.changes[1].old.end = overlap_end;
    set.changes[1].old.text = covered[overlap_start..overlap_end].to_owned();
    assert!(set.validate().is_err());
}

#[test]
fn an_invalid_digest_is_rejected_at_deserialization() {
    let value = serde_json::json!({
        "algorithm": SOURCE_CHANGE_ALGORITHM,
        "digest": "not-a-sha256-digest",
        "changes": [],
    });
    assert!(serde_json::from_value::<SourceChangeSet>(value).is_err());
}

#[test]
fn equal_sources_match_the_explicit_empty_set() {
    let set = diff("One.\n\nTwo.\n", "One.\n\nTwo.\n");
    assert_eq!(set, SourceChangeSet::empty());
}
