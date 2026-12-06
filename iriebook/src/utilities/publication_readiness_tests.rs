use super::*;
use crate::utilities::{
    assessment::Verdict,
    editorial::{AcceptanceState, ChapterAcceptance, EditorialChapter, EditorialState, Snapshot},
    publication_context::{PublicationContext, PublicationIdentity},
    publication_language::PublicationLanguageProfile,
    source_coverage::SourceChangeCoverage,
    source_coverage::{ChapterSourceCoverage, SourceCoverageReport, SourceCoverageStatus},
    source_evolution::{SourceChange, SourceChangeId, SourceChangeKind, SourceSpan},
    translation::{EditionId, LanguageTag, SourceId},
    translation_chapters::{ChapterId, SectionKind},
    types::{BookMetadata, PublicationOptions},
};
use chrono::{TimeZone, Utc};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Clone)]
struct Fixture {
    state: EditorialState,
    contents: SnapshotContents,
    coverage: SourceCoverageReport,
    context: PublicationContext,
}

fn context(language: &str) -> PublicationContext {
    let selection = PublicationLanguageProfile::resolve(None, Some(language));
    PublicationContext::from_selection(
        "book.md".into(),
        PublicationIdentity::default(),
        BookMetadata::default(),
        PublicationOptions::default(),
        selection,
    )
}

fn fixture(
    acceptance: AcceptanceState,
    status: SourceCoverageStatus,
    manuscript: &str,
    working: &str,
    retired: bool,
    retained: bool,
) -> Fixture {
    let chapter_id = ChapterId::new();
    let source = Snapshot::new("source text".into());
    let working = Snapshot::new(working.into());
    let accepted = Snapshot::new("accepted text".into());
    let manuscript = Snapshot::new(manuscript.into());
    let mut acceptances = Vec::new();
    if acceptance != AcceptanceState::NotAccepted {
        acceptances.push(ChapterAcceptance {
            acceptance_id: Uuid::new_v4(),
            accepted_at: Utc::now(),
            source_manuscript: manuscript.id.clone(),
            source: source.id.clone(),
            translation: if acceptance == AcceptanceState::Current {
                working.id.clone()
            } else {
                accepted.id.clone()
            },
        });
    }
    let chapter = EditorialChapter {
        id: chapter_id,
        kind: SectionKind::Chapter,
        heading: Some("Chapter".into()),
        source: source.id.clone(),
        captured_manuscript: None,
        working: working.id.clone(),
        acceptances,
        source_resolutions: Vec::new(),
        retired,
    };
    let state = EditorialState {
        format_version: 1,
        edition_id: EditionId::new(),
        source_id: SourceId::new(),
        revision: Uuid::new_v4(),
        source: source.id.clone(),
        source_structure: None,
        manuscript: manuscript.id.clone(),
        chapters: vec![chapter],
        metadata: None,
    };
    let covered = Snapshot::new("covered source".into());
    let observed = if status == SourceCoverageStatus::Unknown {
        None
    } else {
        Some(covered.id.clone())
    };
    let coverage = SourceCoverageReport {
        chapters: vec![ChapterSourceCoverage {
            chapter: chapter_id,
            covered_source: covered.id.clone(),
            observed_source: observed,
            status,
            retained,
            retired,
            changes: Vec::new(),
        }],
    };
    let mut contents = HashMap::new();
    contents.insert(source.id.clone(), source.text);
    contents.insert(working.id.clone(), working.text);
    contents.insert(accepted.id.clone(), accepted.text);
    contents.insert(manuscript.id.clone(), manuscript.text);
    contents.insert(covered.id.clone(), covered.text);
    let mut context = context("en");
    context.identity = PublicationIdentity::Edition {
        edition_id: state.edition_id,
        source_id: state.source_id,
        target_language: LanguageTag::parse("en").unwrap(),
    };
    Fixture {
        state,
        contents,
        coverage,
        context,
    }
}

fn replace_manuscript(fixture: &mut Fixture, text: &str) {
    let snapshot = Snapshot::new(text.into());
    fixture.contents.insert(snapshot.id.clone(), snapshot.text);
    fixture.state.manuscript = snapshot.id;
}

fn project(fixture: &Fixture) -> PublicationReadiness {
    ReadinessEvidence::new(&fixture.state, &fixture.contents, &fixture.coverage)
        .project(&fixture.context, None)
        .unwrap()
}

#[test]
fn acceptance_state_is_one_helper() {
    let current = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        false,
        false,
    );
    assert_eq!(
        current.state.chapters[0].acceptance_state(),
        AcceptanceState::Current
    );

    let edited = fixture(
        AcceptanceState::Edited,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        false,
        false,
    );
    assert_eq!(
        edited.state.chapters[0].acceptance_state(),
        AcceptanceState::Edited
    );

    let missing = fixture(
        AcceptanceState::NotAccepted,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        false,
        false,
    );
    assert_eq!(
        missing.state.chapters[0].acceptance_state(),
        AcceptanceState::NotAccepted
    );
}

#[test]
fn current_readiness_is_advisory_and_has_no_warning_facts() {
    let fixture = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        false,
        false,
    );
    let readiness = project(&fixture);

    assert!(!readiness.empty_publication_content);
    assert!(readiness.facts.is_empty());
    assert_eq!(readiness.chapters.len(), 1);
    assert_eq!(
        readiness.chapters[0].acceptance,
        Some(AcceptanceState::Current)
    );
}

#[test]
fn retired_chapter_is_excluded_marker_only() {
    let fixture = fixture(
        AcceptanceState::Edited,
        SourceCoverageStatus::Stale,
        "Book",
        "working",
        true,
        true,
    );
    let readiness = project(&fixture);

    assert_eq!(readiness.chapters.len(), 1);
    assert!(!readiness.chapters[0].published);
    assert!(readiness.chapters[0].excluded);
    assert_eq!(readiness.chapters[0].acceptance, None);
    assert_eq!(readiness.chapters[0].source_status, None);
    assert!(readiness.chapters[0].facts.is_empty());
}

#[test]
fn unknown_coverage_has_a_stable_fact() {
    let fixture = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Unknown,
        "Book",
        "working",
        false,
        false,
    );
    let readiness = project(&fixture);

    assert!(
        readiness
            .facts
            .contains(&ReadinessFactCode::UnknownSourceCoverage)
    );
    assert_eq!(
        readiness.chapters[0].source_status,
        Some(SourceCoverageStatus::Unknown)
    );
}

#[test]
fn context_must_match_the_evidence_identity() {
    let fixture = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        false,
        false,
    );
    let mut mismatched = fixture.context.clone();
    mismatched.identity = PublicationIdentity::default();
    let error = ReadinessEvidence::new(&fixture.state, &fixture.contents, &fixture.coverage)
        .project(&mismatched, None)
        .unwrap_err();
    assert_eq!(error, ReadinessError::ContextMismatch);
}

#[test]
fn duplicate_coverage_entry_is_typed() {
    let fixture = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        false,
        false,
    );
    let mut coverage = fixture.coverage.clone();
    coverage.chapters.push(coverage.chapters[0].clone());
    let error = ReadinessEvidence::new(&fixture.state, &fixture.contents, &coverage)
        .project(&fixture.context, None)
        .unwrap_err();
    assert!(matches!(error, ReadinessError::DuplicateCoverage(_)));
}

#[test]
fn missing_acceptance_snapshot_is_typed() {
    let fixture = fixture(
        AcceptanceState::Edited,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        false,
        false,
    );
    let accepted = fixture.state.chapters[0]
        .acceptances
        .first()
        .unwrap()
        .translation
        .clone();
    let mut contents = fixture.contents.clone();
    contents.remove(&accepted);
    let error = ReadinessEvidence::new(&fixture.state, &contents, &fixture.coverage)
        .project(&fixture.context, None)
        .unwrap_err();
    assert!(matches!(error, ReadinessError::MissingSnapshot(_)));
}

#[test]
fn missing_manuscript_snapshot_is_typed() {
    let fixture = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        false,
        false,
    );
    let mut contents = fixture.contents.clone();
    contents.remove(&fixture.state.manuscript);
    let error = ReadinessEvidence::new(&fixture.state, &contents, &fixture.coverage)
        .project(&fixture.context, None)
        .unwrap_err();
    assert!(matches!(error, ReadinessError::MissingManuscript(_)));
}

#[test]
fn missing_coverage_entry_is_typed() {
    let fixture = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        false,
        false,
    );
    let coverage = SourceCoverageReport { chapters: vec![] };
    let error = ReadinessEvidence::new(&fixture.state, &fixture.contents, &coverage)
        .project(&fixture.context, None)
        .unwrap_err();
    assert!(matches!(error, ReadinessError::MissingCoverage(_)));
}

#[test]
fn extra_coverage_entry_is_typed() {
    let fixture = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        false,
        false,
    );
    let mut coverage = fixture.coverage.clone();
    coverage.chapters.push(ChapterSourceCoverage {
        chapter: ChapterId::new(),
        covered_source: fixture.state.manuscript.clone(),
        observed_source: None,
        status: SourceCoverageStatus::Current,
        retained: false,
        retired: false,
        changes: Vec::new(),
    });
    let error = ReadinessEvidence::new(&fixture.state, &fixture.contents, &coverage)
        .project(&fixture.context, None)
        .unwrap_err();
    assert!(matches!(error, ReadinessError::ExtraCoverage(_)));
}

#[test]
fn retained_pending_decision_is_reviewer_visible_and_changes_the_fingerprint() {
    let unretained = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        false,
        false,
    );
    let mut retained = unretained.clone();
    retained.coverage.chapters[0].retained = true;
    let unretained_readiness = project(&unretained);
    let retained_readiness = project(&retained);

    assert!(
        retained_readiness
            .facts
            .contains(&ReadinessFactCode::RetainedPendingDecision)
    );
    assert!(retained_readiness.chapters[0].retained);
    assert_ne!(
        unretained_readiness.fingerprint,
        retained_readiness.fingerprint
    );
}

#[test]
fn markdown_structure_limitation_is_typed_and_not_fingerprinted() {
    let fixture = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        false,
        false,
    );
    let readiness = project(&fixture);
    assert_eq!(
        readiness.limitations,
        vec![ReadinessLimitation::ReadinessExcludesMarkdownStructure]
    );

    let mut other = fixture;
    other.state.revision = Uuid::new_v4();
    assert_eq!(readiness.fingerprint, project(&other).fingerprint);
}

#[test]
fn assessment_is_information_only_and_does_not_change_fingerprint() {
    let fixture = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        false,
        false,
    );
    let without = project(&fixture);
    let with = ReadinessEvidence::new(&fixture.state, &fixture.contents, &fixture.coverage)
        .project(
            &fixture.context,
            Some(AssessmentInfo {
                verdict: Some(Verdict::NeedsAttention),
                stale: false,
            }),
        )
        .unwrap();

    assert!(with.facts.contains(&ReadinessFactCode::AssessmentInfo));
    assert_eq!(without.fingerprint, with.fingerprint);
}

fn unresolved_change(id: &str) -> SourceChangeCoverage {
    SourceChangeCoverage {
        change: SourceChange {
            id: SourceChangeId::try_from(id.to_owned()).unwrap(),
            kind: SourceChangeKind::Replace,
            old: SourceSpan {
                start: 0,
                end: 1,
                text: "a".into(),
            },
            new: SourceSpan {
                start: 0,
                end: 1,
                text: "b".into(),
            },
        },
        resolution: None,
    }
}

#[test]
fn unresolved_change_identity_changes_the_fingerprint() {
    let base = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Stale,
        "Book",
        "working",
        false,
        false,
    );
    let mut first = base.clone();
    first.coverage.chapters[0].changes = vec![unresolved_change(&"a".repeat(64))];
    let mut second = base.clone();
    second.coverage.chapters[0].changes = vec![unresolved_change(&"b".repeat(64))];

    let first_readiness = project(&first);
    assert!(
        first_readiness
            .facts
            .contains(&ReadinessFactCode::UnresolvedSourceChange)
    );
    assert!(first_readiness.chapters[0].affected);
    assert_ne!(first_readiness.fingerprint, project(&second).fingerprint);
}

#[test]
fn manuscript_line_endings_are_normalized_but_whitespace_is_content() {
    let base = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Current,
        "one\ntwo\n",
        "working",
        false,
        false,
    );
    let mut crlf = base.clone();
    replace_manuscript(&mut crlf, "one\r\ntwo\r\n");
    let mut spaced = base.clone();
    replace_manuscript(&mut spaced, "one\ntwo\n ");

    assert_eq!(project(&base).fingerprint, project(&crlf).fingerprint);
    assert_ne!(project(&base).fingerprint, project(&spaced).fingerprint);
}

#[test]
fn source_metadata_heading_and_kind_do_not_change_fingerprint() {
    let mut fixture = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        false,
        false,
    );
    let before = project(&fixture).fingerprint;
    fixture.state.chapters[0].kind = SectionKind::Opening;
    fixture.state.chapters[0].heading = Some("Different heading".into());
    let after = project(&fixture).fingerprint;

    assert_eq!(before, after);
}

#[test]
fn retired_content_edits_do_not_change_fingerprint() {
    let mut fixture = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        true,
        true,
    );
    let before = project(&fixture).fingerprint;
    let new_working = Snapshot::new("different retired working".into());
    fixture
        .contents
        .insert(new_working.id.clone(), new_working.text);
    fixture.state.chapters[0].working = new_working.id;
    let after = project(&fixture).fingerprint;

    assert_eq!(before, after);
}

#[test]
fn full_tag_and_generic_support_change_fingerprint() {
    let fixture = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        false,
        false,
    );
    let en = project(&fixture).fingerprint;
    let identity = fixture.context.identity.clone();
    let mut en_us_fixture = fixture;
    en_us_fixture.context = context("en-US");
    en_us_fixture.context.identity = identity;
    let en_us = project(&en_us_fixture).fingerprint;
    assert_ne!(en, en_us);
}

fn golden_fixture() -> Fixture {
    let chapter_id = ChapterId::try_from("11111111-1111-4111-8111-111111111111").unwrap();
    let edition_id =
        EditionId::from_uuid(Uuid::parse_str("22222222-2222-4222-8222-222222222222").unwrap());
    let source_id =
        SourceId::from_uuid(Uuid::parse_str("33333333-3333-4333-8333-333333333333").unwrap());
    let source = Snapshot::new("source text".into());
    let working = Snapshot::new("working text  ".into());
    let accepted = Snapshot::new("accepted text".into());
    let manuscript = Snapshot::new("working text  \n".into());
    let covered = Snapshot::new("covered source".into());
    let chapter = EditorialChapter {
        id: chapter_id,
        kind: SectionKind::Chapter,
        heading: Some("Chapter".into()),
        source: source.id.clone(),
        captured_manuscript: None,
        working: working.id.clone(),
        acceptances: vec![ChapterAcceptance {
            acceptance_id: Uuid::parse_str("44444444-4444-4444-8444-444444444444").unwrap(),
            accepted_at: Utc.timestamp_opt(0, 0).unwrap(),
            source_manuscript: manuscript.id.clone(),
            source: source.id.clone(),
            translation: working.id.clone(),
        }],
        source_resolutions: Vec::new(),
        retired: false,
    };
    let state = EditorialState {
        format_version: 1,
        edition_id,
        source_id,
        revision: Uuid::parse_str("55555555-5555-4555-8555-555555555555").unwrap(),
        source: source.id.clone(),
        source_structure: None,
        manuscript: manuscript.id.clone(),
        chapters: vec![chapter],
        metadata: None,
    };
    let coverage = SourceCoverageReport {
        chapters: vec![ChapterSourceCoverage {
            chapter: chapter_id,
            covered_source: covered.id.clone(),
            observed_source: Some(covered.id.clone()),
            status: SourceCoverageStatus::Current,
            retained: false,
            retired: false,
            changes: Vec::new(),
        }],
    };
    let mut contents = HashMap::new();
    contents.insert(source.id.clone(), source.text);
    contents.insert(working.id.clone(), working.text);
    contents.insert(accepted.id.clone(), accepted.text);
    contents.insert(manuscript.id.clone(), manuscript.text);
    contents.insert(covered.id.clone(), covered.text);
    let mut context = context("en-US");
    context.identity = PublicationIdentity::Edition {
        edition_id: state.edition_id,
        source_id: state.source_id,
        target_language: LanguageTag::parse("en").unwrap(),
    };
    Fixture {
        state,
        contents,
        coverage,
        context,
    }
}

fn two_chapter_fixture() -> Fixture {
    let mut fixture = golden_fixture();
    let chapter_id = ChapterId::try_from("66666666-6666-4666-8666-666666666666").unwrap();
    let source = Snapshot::new("source two".into());
    let working = Snapshot::new("working two".into());
    let manuscript = Snapshot::new("first\nsecond\n".into());
    let covered = Snapshot::new("covered two".into());
    fixture.state.chapters.push(EditorialChapter {
        id: chapter_id,
        kind: SectionKind::Chapter,
        heading: Some("Two".into()),
        source: source.id.clone(),
        captured_manuscript: None,
        working: working.id.clone(),
        acceptances: vec![ChapterAcceptance {
            acceptance_id: Uuid::new_v4(),
            accepted_at: Utc.timestamp_opt(1, 0).unwrap(),
            source_manuscript: manuscript.id.clone(),
            source: source.id.clone(),
            translation: working.id.clone(),
        }],
        source_resolutions: Vec::new(),
        retired: false,
    });
    fixture.coverage.chapters.push(ChapterSourceCoverage {
        chapter: chapter_id,
        covered_source: covered.id.clone(),
        observed_source: Some(covered.id.clone()),
        status: SourceCoverageStatus::Current,
        retained: false,
        retired: false,
        changes: Vec::new(),
    });
    fixture.contents.insert(source.id.clone(), source.text);
    fixture.contents.insert(working.id.clone(), working.text);
    fixture.contents.insert(covered.id.clone(), covered.text);
    replace_manuscript(&mut fixture, "first\nsecond\n");
    fixture
}

#[test]
fn input_chapter_order_does_not_change_fingerprint_but_manuscript_order_does() {
    let fixture = two_chapter_fixture();
    let baseline = project(&fixture).fingerprint;

    let mut reversed_facts = fixture.clone();
    reversed_facts.state.chapters.reverse();
    reversed_facts.coverage.chapters.reverse();
    assert_eq!(baseline, project(&reversed_facts).fingerprint);

    let mut reordered_manuscript = fixture;
    replace_manuscript(&mut reordered_manuscript, "second\nfirst\n");
    assert_ne!(baseline, project(&reordered_manuscript).fingerprint);
}

#[test]
fn golden_fingerprint_is_exact_and_trailing_whitespace_is_exercised() {
    let readiness = project(&golden_fixture());
    assert_eq!(
        readiness.fingerprint.as_str(),
        "9df96af3242313cc8fb03ad287e30ef65ce2ffa6c2953ebf21fa0be5cbb2961d"
    );
}

#[test]
fn readiness_fingerprint_is_stable_across_editorial_revision_and_time() {
    let mut fixture = fixture(
        AcceptanceState::Current,
        SourceCoverageStatus::Current,
        "Book",
        "working",
        false,
        false,
    );
    let before = project(&fixture).fingerprint;
    fixture.state.revision = Uuid::new_v4();
    let after = project(&fixture).fingerprint;
    assert_eq!(before, after);
}
