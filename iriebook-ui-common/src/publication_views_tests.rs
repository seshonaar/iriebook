use super::*;
use iriebook::utilities::{
    assessment::Verdict,
    publication_attempt::ReadinessUnavailableReason,
    publication_language::{
        LanguageMismatch, LanguageSelection, LanguageSupport, PublicationLanguageSummary,
    },
    publication_readiness::{
        AssessmentInfo, ChapterReadiness, PublicationReadiness, ReadinessFactCode,
        ReadinessFingerprint, ReadinessLimitation,
    },
    series::{
        SeriesCandidate, SeriesDiscoveryIssue, SeriesFact, SeriesRegistration, SeriesSelection,
        SeriesStatus,
    },
    source_coverage::SourceCoverageStatus,
    translation::{EditionId, LanguageTag, SourceId},
    translation_chapters::ChapterId,
};

fn language(support: LanguageSupport) -> PublicationLanguageSummary {
    PublicationLanguageSummary {
        language: "ro".into(),
        support,
        selection: LanguageSelection::Edition,
        mismatch: Some(LanguageMismatch {
            edition_target: "ro".into(),
            metadata_language: "en".into(),
        }),
        invalid_metadata_language: Some("not-a-tag".into()),
    }
}

#[test]
fn language_view_preserves_support_provenance_mismatch_and_invalid_metadata() {
    let view = language_view(&language(LanguageSupport::Generic));
    assert_eq!(view.support, LanguageSupportView::Generic);
    assert_eq!(view.selection, LanguageSelectionView::Edition);
    assert_eq!(
        view.mismatch,
        Some(LanguageMismatchView {
            edition_target: "ro".into(),
            metadata_language: "en".into()
        })
    );
    assert_eq!(view.invalid_metadata_language.as_deref(), Some("not-a-tag"));
}

#[test]
fn readiness_view_counts_only_published_chapters_and_keeps_assessment() {
    let readiness = PublicationReadiness {
        edition_id: EditionId::new().to_string(),
        source_id: SourceId::new().to_string(),
        language: language(LanguageSupport::Tested),
        chapters: vec![
            ChapterReadiness {
                chapter: ChapterId::new(),
                published: true,
                excluded: false,
                retained: false,
                acceptance: Some(AcceptanceState::Current),
                source_status: Some(SourceCoverageStatus::Current),
                affected: false,
                unresolved_change_ids: Vec::new(),
                facts: Vec::new(),
            },
            ChapterReadiness {
                chapter: ChapterId::new(),
                published: false,
                excluded: true,
                retained: false,
                acceptance: None,
                source_status: None,
                affected: false,
                unresolved_change_ids: Vec::new(),
                facts: Vec::new(),
            },
        ],
        retained_pending_decision: Vec::new(),
        assessment: Some(AssessmentInfo {
            verdict: Some(Verdict::NeedsAttention),
            stale: false,
        }),
        empty_publication_content: false,
        facts: vec![ReadinessFactCode::AssessmentInfo],
        limitations: vec![ReadinessLimitation::ReadinessExcludesMarkdownStructure],
        fingerprint: ReadinessFingerprint::from_hex("a"),
    };
    let PublicationReadinessStateView::Ready {
        published_chapter_count,
        assessment,
        limitations,
        ..
    } = readiness_view(&readiness)
    else {
        panic!("expected ready view");
    };
    assert_eq!(published_chapter_count, 1);
    assert_eq!(
        assessment.unwrap().verdict,
        Some(VerdictView::NeedsAttention)
    );
    assert_eq!(
        limitations,
        vec![ReadinessLimitationView::ReadinessExcludesMarkdownStructure]
    );
}

#[test]
fn unavailable_reason_view_keeps_the_exact_typed_reason() {
    assert_eq!(
        unavailable_reason_view(&ReadinessUnavailableReason::ContextMismatch),
        ReadinessUnavailableReasonView::ContextMismatch
    );
    assert_eq!(
        unavailable_reason_view(&ReadinessUnavailableReason::MissingCoverage(
            "chapter".into()
        )),
        ReadinessUnavailableReasonView::MissingCoverage {
            chapter: "chapter".into()
        }
    );
}

fn series(status: SeriesStatus) -> SeriesSelection {
    SeriesSelection {
        selected: Vec::new(),
        status,
        issues: Vec::new(),
        facts: Vec::new(),
    }
}

#[test]
fn series_view_keeps_every_status_and_target_language() {
    assert_eq!(
        series_view(&series(SeriesStatus::NotInSeries)).status,
        SeriesStatusView::NotInSeries
    );
    assert_eq!(
        series_view(&series(SeriesStatus::Unregistered)).status,
        SeriesStatusView::Unregistered
    );
    assert_eq!(
        series_view(&series(SeriesStatus::NoPreviousBooks)).status,
        SeriesStatusView::NoPreviousBooks
    );
    assert_eq!(
        series_view(&series(SeriesStatus::MissingEquivalent {
            target_language: LanguageTag::parse("de").unwrap()
        }))
        .status,
        SeriesStatusView::MissingEquivalent {
            target_language: "de".into()
        }
    );
    assert_eq!(
        series_view(&series(SeriesStatus::Incomplete)).status,
        SeriesStatusView::Incomplete
    );
}

#[test]
fn series_view_keeps_selection_issue_and_unregistered_skip_facts() {
    let selection = SeriesSelection {
        selected: vec![SeriesCandidate {
            book_path: std::path::PathBuf::from("/library/book.md"),
            collection: "Series".into(),
            position: 2,
            title: "Earlier".into(),
            author: "Author".into(),
            registration: SeriesRegistration::Unregistered,
        }],
        status: SeriesStatus::Selected,
        issues: vec![
            SeriesDiscoveryIssue::UnreadableMetadata {
                path: std::path::PathBuf::from("/library/a"),
            },
            SeriesDiscoveryIssue::TraversalFailure {
                path: std::path::PathBuf::from("/library/b"),
            },
        ],
        facts: vec![SeriesFact::UnregisteredCandidatesSkipped { count: 2 }],
    };
    let view = series_view(&selection);
    assert_eq!(view.status, SeriesStatusView::Selected);
    assert_eq!(view.selected.len(), 1);
    assert_eq!(view.selected[0].title, "Earlier");
    assert_eq!(view.selected[0].position, 2);
    assert_eq!(
        view.issues,
        vec![
            SeriesIssueKindView::UnreadableMetadata,
            SeriesIssueKindView::TraversalFailure
        ]
    );
    assert_eq!(
        view.facts,
        vec![SeriesFactView::UnregisteredCandidatesSkipped { count: 2 }]
    );
}
