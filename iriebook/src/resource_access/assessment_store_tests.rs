use super::*;
use crate::{
    utilities::assessment::{AssessmentProvenance, BatchOutcome},
    utilities::{
        chapter_operations::{ModelProvenance, ReasoningEffort},
        editorial::SnapshotId,
        translation::EditionId,
        translation_chapters::ChapterId,
    },
};
use chrono::Utc;
use tempfile::TempDir;

fn provenance(operation: OperationId) -> AssessmentProvenance {
    AssessmentProvenance {
        operation,
        edition_id: EditionId::new(),
        chapter: ChapterId::new(),
        model: ModelProvenance::new("openrouter", "example/model").unwrap(),
        budget: crate::utilities::chapter_operations::OperationBudget {
            context_window: 8192,
            reserved_output: 400,
            reserved_reasoning: 0,
            safety_headroom: 200,
            protocol_overhead: 50,
            reasoning_effort: ReasoningEffort::None,
        },
        source_manuscript: SnapshotId::for_text("manuscript"),
        chapter_source: SnapshotId::for_text("source"),
        translation: SnapshotId::for_text("translation"),
        instructions: None,
        legacy_knowledge: None,
        source_language: "ro".into(),
        target_language: "en".into(),
        review_language: "en".into(),
        prompt: String::new(),
        created_at: Utc::now(),
    }
}

fn report(operation: OperationId) -> AssessmentReport {
    AssessmentReport::consolidate(provenance(operation), 1, &[BatchOutcome::Valid(Vec::new())])
}

fn store() -> (TempDir, AssessmentStore) {
    let root = TempDir::new().unwrap();
    let store = AssessmentStore::new(root.path());
    (root, store)
}

#[test]
fn publishes_reads_and_lists_immutably() {
    let (_root, store) = store();
    let operation = OperationId::new();
    let first = report(operation);
    store.publish(&first).unwrap();

    assert_eq!(store.read(operation).unwrap(), Some(first));
    assert_eq!(store.list().unwrap().len(), 1);

    let error = store.publish(&report(operation)).unwrap_err();
    assert!(error.to_string().contains("immutable"), "{error}");
    assert_eq!(store.list().unwrap().len(), 1);
}

#[test]
fn a_missing_report_is_absent_not_an_error() {
    let (_root, store) = store();
    assert_eq!(store.read(OperationId::new()).unwrap(), None);
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn a_report_with_an_unsupported_version_is_refused() {
    let (root, store) = store();
    let operation = OperationId::new();
    let folder = root.path().join(".iriebook/local/translation/assessments");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join(format!("{operation}.json")),
        r#"{"format_version":999}"#,
    )
    .unwrap();
    let error = store.read(operation).unwrap_err();
    assert!(
        error.to_string().contains("Unsupported format version"),
        "{error}"
    );
}

#[test]
fn an_invalid_language_is_refused_at_publication() {
    let (_root, store) = store();
    let mut report = report(OperationId::new());
    report.provenance.source_language = "not a language".into();
    let error = store.publish(&report).unwrap_err();
    assert!(error.to_string().contains("language"), "{error}");
}

#[test]
fn an_unreadable_entry_makes_the_directory_an_error_rather_than_empty() {
    let (root, store) = store();
    let folder = root.path().join(".iriebook/local/translation/assessments");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("broken.json"), "{not json").unwrap();
    assert!(store.list().is_err());
}

#[test]
fn list_uses_the_read_path_and_refuses_a_misfiled_report() {
    let (root, store) = store();
    let filed = OperationId::new();
    store.publish(&report(filed)).unwrap();
    let folder = root.path().join(".iriebook/local/translation/assessments");
    let renamed = OperationId::new();
    std::fs::copy(
        folder.join(format!("{filed}.json")),
        folder.join(format!("{renamed}.json")),
    )
    .unwrap();
    let error = store.list().unwrap_err();
    assert!(error.to_string().contains("different operation"), "{error}");
}
