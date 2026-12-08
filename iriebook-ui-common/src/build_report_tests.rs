use super::{
    BuildFormatView, BuildOutcomeView, BuildReportView, outcome_from_result, produced_formats,
};
use iriebook::managers::ebook_publication::PublicationResult;
use iriebook::utilities::publication_findings::{
    ValidationFinding, ValidationFindingKind, ValidationFindingRole,
};
use iriebook::utilities::types::PublicationOptions;
use std::path::{Path, PathBuf};

fn blocked_result() -> PublicationResult {
    PublicationResult {
        validation_passed: false,
        validation_error: Some("Unbalanced quotes".to_string()),
        validation_findings: vec![ValidationFinding {
            kind: ValidationFindingKind::UnmatchedDoubleQuote,
            role: ValidationFindingRole::Opening,
            line: 7,
            column: 12,
            context: "She said \"wait".to_string(),
            context_mark_offset: 9,
            mark: '"',
        }],
        ..Default::default()
    }
}

#[test]
fn a_blocked_result_keeps_every_finding_for_the_surface() {
    match outcome_from_result(&blocked_result()) {
        BuildOutcomeView::Blocked { findings } => {
            assert_eq!(findings.len(), 1);
            assert_eq!(findings[0].line, 7);
            assert_eq!(findings[0].mark, "\"");
            let excerpt: Vec<char> = findings[0].context.chars().collect();
            assert_eq!(excerpt[findings[0].context_mark_offset], '"');
        }
        other => panic!("expected a blocked outcome, got {other:?}"),
    }
}

#[test]
fn a_passed_result_is_built() {
    let result = PublicationResult {
        validation_passed: true,
        ..Default::default()
    };
    assert_eq!(outcome_from_result(&result), BuildOutcomeView::Built);
}

#[test]
fn produced_formats_describe_files_that_exist_not_options_that_were_requested() {
    let mut result = PublicationResult {
        validation_passed: true,
        epub_output_path: Some(PathBuf::from("/out/book.epub")),
        azw3_output_path: Some(PathBuf::from("/out/book.azw3")),
        ..Default::default()
    };
    assert_eq!(
        produced_formats(&result),
        vec![BuildFormatView::Epub, BuildFormatView::Azw3]
    );

    result.pdf_output_path = Some(PathBuf::from("/out/book.pdf"));
    assert_eq!(
        produced_formats(&result),
        vec![
            BuildFormatView::Epub,
            BuildFormatView::Pdf,
            BuildFormatView::Azw3
        ]
    );
}

#[test]
fn a_failed_report_keeps_the_message_and_never_claims_formats() {
    let report = BuildReportView::failed(
        Path::new("/books/example-book.md"),
        PublicationOptions {
            embed_cover: true,
            epub: true,
            pdf: true,
            azw3: false,
        },
        "pandoc is not installed",
    );

    assert_eq!(report.book_name, "example-book");
    assert!(report.produced.is_empty());
    match report.outcome {
        BuildOutcomeView::Failed { message } => assert_eq!(message, "pandoc is not installed"),
        other => panic!("expected a failed outcome, got {other:?}"),
    }
}
