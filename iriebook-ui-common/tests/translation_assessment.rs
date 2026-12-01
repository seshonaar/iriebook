//! The assessment surface owns an owned projection, but it does not own the gate or the
//! application rule. These journeys pin both properties against real manager output.

use iriebook::{
    engines::translation::{
        context_budget::{ContextBudget, ContextBudgetEngine},
        contracts::SourceStructures,
    },
    managers::{
        editorial_drafts::EditorialDraftManager,
        editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks,
        source_structure::SourceStructureManager,
        translation_assessment::{
            AssessmentPreview, AssessmentRequest, TranslationAssessmentManager,
        },
        translation_knowledge::TranslationKnowledgeManager,
    },
    resource_access::{
        translation_connections::{ConnectionRecord, ConnectionSettings, TranslationConnections},
        translation_providers::ProviderKind,
        translation_store::TranslationStore,
    },
    utilities::{
        chapter_operations::{ModelProvenance, ReasoningEffort},
        editorial::SnapshotId,
        translation::EditionManifest,
        translation_chapters::ChapterId,
        translation_knowledge::{KnowledgeKind, Terminology},
    },
};
use iriebook_test_support::ScriptedProvider;
use iriebook_ui_common::{
    editorial_commands,
    editorial_sessions::{EditorialOpeningState, EditorialSessions},
    translation_assessment::{AssessmentStartRequest, TranslationAssessmentService},
    translation_overlays::overlays,
    translation_structure_validation::{StructureValidationCorrectionRequest, apply_correction},
};
use std::{fs, path::PathBuf, sync::Arc};
use tempfile::TempDir;

const SOURCE: &str = "Prima propoziție stă pe masă.\n\nA doua propoziție arde lin.\n\nA treia propoziție se termină.\n";
const TRANSLATION: &str = "One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n";

fn one_finding() -> String {
    r#"{"findings":[{"category":"voice","severity":"major","target":"The lantern burned low.","rationale":"The dry tone turned lyrical.","suggestion":"The lantern guttered."}]}"#.into()
}

struct Fixture {
    _root: TempDir,
    library: PathBuf,
    book_folder: PathBuf,
    edition: PathBuf,
    manuscript: PathBuf,
    editor: Arc<EditorialManager>,
    sessions: Arc<EditorialSessions>,
    locks: Arc<ChapterGenerationLocks>,
    chapter: ChapterId,
}

impl Fixture {
    fn new() -> Self {
        Self::new_with(TRANSLATION)
    }

    fn new_with(translation: &str) -> Self {
        let root = TempDir::new().unwrap();
        let library = root.path().to_path_buf();
        let book_folder = library.join("book");
        fs::create_dir(&book_folder).unwrap();
        let source = book_folder.join("source.md");
        fs::write(&source, SOURCE).unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = library.join("english");
        fs::create_dir(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        let manuscript = edition.join("manuscript.md");
        let editor = Arc::new(EditorialManager::default());
        editor.initialize(&source, &edition).unwrap();
        let chapter = editor.open(&edition).unwrap().state.chapters[0].id;
        let drafts = Arc::new(EditorialDraftManager::new(editor.clone()));
        let checkpoint = drafts.start(&edition).unwrap();
        let checkpoint = drafts
            .edit(&edition, &checkpoint, chapter, translation)
            .unwrap();
        drafts.flush(&edition, &checkpoint).unwrap();
        let structures = Arc::new(SourceStructureManager::new(
            drafts.clone(),
            Arc::new(SourceStructures),
        ));
        let locks = Arc::new(ChapterGenerationLocks::new());
        let sessions = Arc::new(EditorialSessions::with_managers(
            library.clone(),
            editor.clone(),
            drafts.clone(),
            structures,
            locks.clone(),
        ));
        Self {
            _root: root,
            library,
            book_folder,
            edition,
            manuscript,
            editor,
            sessions,
            locks,
            chapter,
        }
    }

    fn manager(&self) -> Arc<TranslationAssessmentManager> {
        Arc::new(TranslationAssessmentManager::new(
            self.editor.clone(),
            Arc::new(ContextBudgetEngine),
            self.locks.clone(),
        ))
    }

    fn service(&self) -> TranslationAssessmentService {
        TranslationAssessmentService::new(
            self.manager(),
            self.sessions.clone(),
            Arc::new(TranslationConnections::new(
                self.library.join("connections"),
            )),
        )
    }

    fn service_with_assessor(&self) -> TranslationAssessmentService {
        let connections = TranslationConnections::new(self.library.join("connections"));
        let mut settings = ConnectionSettings::default();
        let mut record = ConnectionRecord::new("Offline", ProviderKind::Deterministic);
        record.model = "deterministic/echo".into();
        settings.roles.assessor = Some(record.id);
        settings.connections.push(record);
        connections
            .save(&ConnectionSettings::default(), &settings)
            .unwrap();
        TranslationAssessmentService::new(
            self.manager(),
            self.sessions.clone(),
            Arc::new(connections),
        )
    }

    fn request(&self) -> AssessmentRequest {
        AssessmentRequest {
            chapter: self.chapter,
            model: ModelProvenance::new("fake", "deterministic/echo").unwrap(),
            budget: ContextBudget {
                context_window: 8192,
                reserved_output: 400,
                safety_headroom: 200,
                protocol_overhead: 50,
            },
            effort: ReasoningEffort::None,
            review_language: "en".into(),
            source: self.book_folder.clone(),
        }
    }

    async fn publish_finding(&self) {
        let manager = self.manager();
        let operation = match manager.preview(&self.edition, self.request()).unwrap() {
            AssessmentPreview::Planned { operation, .. } => operation,
            other => panic!("unexpected preview: {other:?}"),
        };
        manager
            .run(
                &self.edition,
                operation.id,
                &ScriptedProvider::new().succeed(one_finding()),
            )
            .await
            .unwrap();
    }

    fn book(&self) -> &str {
        self.manuscript.to_str().unwrap()
    }

    fn library(&self) -> &str {
        self.library.to_str().unwrap()
    }

    fn revision(&self) -> String {
        match self.sessions.inspect_open(&self.edition).unwrap() {
            EditorialOpeningState::Opened(view) => view.checkpoint.revision.to_string(),
            _ => panic!("editor did not open"),
        }
    }

    fn session_text(&self) -> String {
        match self.sessions.inspect_open(&self.edition).unwrap() {
            EditorialOpeningState::Opened(view) => {
                view.chapters
                    .into_iter()
                    .find(|chapter| chapter.id == self.chapter)
                    .unwrap()
                    .text
            }
            _ => panic!("editor did not open"),
        }
    }

    fn add_terminology(&self, source: &str, preferred: &str) {
        let revision = TranslationKnowledgeManager
            .read(&self.edition)
            .unwrap()
            .map(|file| file.revision);
        TranslationKnowledgeManager
            .add(
                &self.edition,
                revision,
                KnowledgeKind::Terminology(Terminology {
                    source: source.into(),
                    preferred: preferred.into(),
                }),
                "Reviewed terminology",
            )
            .unwrap();
    }
}

#[tokio::test]
async fn the_view_projects_the_gate_and_navigation_offsets() {
    let f = Fixture::new();
    f.publish_finding().await;
    let view = f
        .service()
        .view(f.book(), f.library(), &f.chapter.to_string(), TRANSLATION)
        .unwrap();
    let report = view.report.expect("a verified report is readable");
    assert_eq!(report.coverage, "complete");
    assert_eq!(report.verdict.as_deref(), Some("needs_attention"));
    assert!(!report.stale);
    assert!(view.uninterpretable.is_none());

    let finding = report.findings.first().expect("one finding");
    let start = TRANSLATION.find("The lantern burned low.").unwrap();
    assert_eq!(finding.applicability, "ready");
    assert_eq!(finding.range_start, Some(start as u32));
    assert_eq!(
        finding.range_end,
        Some((start + "The lantern burned low.".len()) as u32)
    );
    assert_eq!(finding.navigation_start, Some(start as u32));
    assert_eq!(
        finding.navigation_end,
        Some((start + "The lantern burned low.".len()) as u32)
    );
    assert_eq!(finding.context_matches, Some(true));
    assert_eq!(
        finding.snapshot_id,
        SnapshotId::for_text(TRANSLATION).as_str()
    );
    assert_eq!(finding.target.as_deref(), Some("The lantern burned low."));
}

#[tokio::test]
async fn ambiguous_findings_are_values_without_a_range_or_apply_token() {
    let f = Fixture::new();
    f.publish_finding().await;
    let current = "X The lantern burned low. Y The lantern burned low. Z\n".to_string();
    let view = f
        .service()
        .view(f.book(), f.library(), &f.chapter.to_string(), &current)
        .unwrap();
    let report_operation = view.report.as_ref().expect("report").operation.clone();
    let finding = view
        .report
        .expect("report")
        .findings
        .into_iter()
        .next()
        .expect("finding");
    assert_eq!(finding.applicability, "ambiguous");
    assert_eq!(finding.range_start, None);
    assert_eq!(finding.navigation_start, None);
    assert_eq!(finding.context_matches, None);

    let preview = f
        .service()
        .preview_finding(
            f.book(),
            &f.chapter.to_string(),
            &report_operation,
            &finding.id,
            &current,
        )
        .unwrap();
    assert_eq!(preview.state, "ambiguous");
    assert!(preview.token.is_none());
}

#[tokio::test]
async fn a_newer_report_invalidates_the_displayed_preview_and_apply() {
    let f = Fixture::new();
    f.publish_finding().await;
    let service = f.service();
    let view = service
        .view(f.book(), f.library(), &f.chapter.to_string(), TRANSLATION)
        .unwrap();
    let report_operation = view.report.as_ref().expect("report").operation.clone();
    let finding = view
        .report
        .expect("report")
        .findings
        .into_iter()
        .next()
        .expect("finding");
    let revision = f.revision();
    let token = service
        .preview_finding(
            f.book(),
            &f.chapter.to_string(),
            &report_operation,
            &finding.id,
            TRANSLATION,
        )
        .unwrap()
        .token
        .expect("ready preview has a token");

    f.publish_finding().await;

    let preview = service
        .preview_finding(
            f.book(),
            &f.chapter.to_string(),
            &report_operation,
            &finding.id,
            TRANSLATION,
        )
        .unwrap();
    assert_eq!(preview.state, "report_changed");
    assert!(preview.token.is_none());

    let applied = service
        .apply_finding(f.book(), &finding.id, &token, &revision, TRANSLATION)
        .unwrap();
    assert_eq!(applied.state, "report_changed");
    assert!(applied.workspace.is_none());
    assert_eq!(f.session_text(), TRANSLATION);
}

#[tokio::test]
async fn a_refused_save_is_a_typed_terminal_outcome_without_a_workspace() {
    let f = Fixture::new();
    f.publish_finding().await;
    let service = f.service();
    let view = service
        .view(f.book(), f.library(), &f.chapter.to_string(), TRANSLATION)
        .unwrap();
    let report_operation = view.report.as_ref().expect("report").operation.clone();
    let finding = view
        .report
        .expect("report")
        .findings
        .into_iter()
        .next()
        .expect("finding");
    let token = service
        .preview_finding(
            f.book(),
            &f.chapter.to_string(),
            &report_operation,
            &finding.id,
            TRANSLATION,
        )
        .unwrap()
        .token
        .expect("ready preview has a token");
    let refused = service
        .apply_finding(
            f.book(),
            &finding.id,
            &token,
            "00000000-0000-0000-0000-000000000001",
            TRANSLATION,
        )
        .unwrap();
    assert_eq!(refused.state, "refused");
    assert!(refused.workspace.is_none());
    assert_eq!(f.session_text(), TRANSLATION);
}

#[tokio::test]
async fn structure_correction_applies_through_the_shared_editor_session() {
    let f = Fixture::new_with("So clear off!\"\n");
    let book = f.manuscript.to_string_lossy().to_string();
    let workspace = editorial_commands::open(&f.sessions, &book).unwrap();
    let chapter = workspace.chapters[0].id;
    let text = workspace.chapters[0].saved_text.clone();
    let result = apply_correction(
        &f.sessions,
        &book,
        StructureValidationCorrectionRequest {
            edition_id: workspace.edition_id.to_string(),
            expected_revision: workspace.revision.to_string(),
            chapter: chapter.to_string(),
            expected_text: text,
            start: 0,
            end: 0,
            text: "“".into(),
        },
    )
    .unwrap();

    assert_eq!(result.state, "applied");
    let saved = result.workspace.expect("saved workspace");
    assert!(saved.chapters[0].saved_text.starts_with("“So clear off!\""));
}

#[tokio::test]
async fn structure_correction_refuses_against_changed_text() {
    let f = Fixture::new_with("So clear off!\"\n");
    let book = f.manuscript.to_string_lossy().to_string();
    let workspace = editorial_commands::open(&f.sessions, &book).unwrap();
    let result = apply_correction(
        &f.sessions,
        &book,
        StructureValidationCorrectionRequest {
            edition_id: workspace.edition_id.to_string(),
            expected_revision: workspace.revision.to_string(),
            chapter: workspace.chapters[0].id.to_string(),
            expected_text: "Different text.\n".into(),
            start: 0,
            end: 0,
            text: "“".into(),
        },
    )
    .unwrap();

    assert_eq!(result.state, "stale");
    assert!(result.workspace.is_none());
}

#[tokio::test]
async fn overlays_include_an_unpaired_double_quote_as_a_structured_issue() {
    let f = Fixture::new();
    let text = "One quiet sentence.\n\nSo clear off!\"\n";
    let overlay = overlays(
        &f.service(),
        f.book(),
        f.library(),
        &f.chapter.to_string(),
        SOURCE,
        text,
    )
    .unwrap();

    let quote = overlay
        .spans
        .iter()
        .find(|span| span.kind == "quote")
        .expect("quote overlay");
    assert_eq!(quote.side, "translation");
    assert_eq!(quote.target.as_deref(), Some("double_closing"));
    assert!(
        quote
            .detail
            .as_deref()
            .unwrap_or_default()
            .contains("So clear off!")
    );
    assert_eq!(quote.snapshot_id, SnapshotId::for_text(text).as_str());
}

#[tokio::test]
async fn overlays_use_one_projection_and_findings_outrank_terminology() {
    let f = Fixture::new();
    f.publish_finding().await;
    f.add_terminology("Prima propoziție", "quiet");
    // Repeated in the source and therefore ambiguous: no source overlay may be invented.
    f.add_terminology("propoziție", "sentence");
    // This terminology span exactly overlaps the finding on the translation side.
    f.add_terminology("A doua propoziție arde lin.", "The lantern burned low.");

    let service = f.service();
    let finding = service
        .view(f.book(), f.library(), &f.chapter.to_string(), TRANSLATION)
        .unwrap()
        .report
        .expect("report")
        .findings
        .into_iter()
        .next()
        .expect("finding");
    let overlay = overlays(
        &service,
        f.book(),
        f.library(),
        &f.chapter.to_string(),
        SOURCE,
        TRANSLATION,
    )
    .unwrap();

    assert_eq!(
        overlay.source_snapshot_id,
        SnapshotId::for_text(SOURCE).as_str()
    );
    assert_eq!(
        overlay.translation_snapshot_id,
        SnapshotId::for_text(TRANSLATION).as_str()
    );
    let finding_span = overlay
        .spans
        .iter()
        .find(|span| span.kind == "finding")
        .expect("finding overlay");
    assert_eq!(finding_span.start, finding.navigation_start.unwrap());
    assert_eq!(finding_span.end, finding.navigation_end.unwrap());
    assert_eq!(
        finding_span.finding_id.as_deref(),
        Some(finding.id.as_str())
    );
    assert_eq!(finding_span.category.as_deref(), Some("voice"));
    assert_eq!(finding_span.severity.as_deref(), Some("major"));
    assert_eq!(
        finding_span.target.as_deref(),
        Some("The lantern burned low.")
    );
    assert_eq!(finding_span.applicability.as_deref(), Some("ready"));

    assert!(overlay.spans.iter().any(|span| {
        span.kind == "terminology"
            && span.side == "translation"
            && span.preferred.as_deref() == Some("sentence")
    }));
    assert!(overlay.spans.iter().any(|span| {
        span.kind == "terminology"
            && span.side == "source"
            && span.source_term.as_deref() == Some("Prima propoziție")
    }));
    let repeated_source_spans = overlay
        .spans
        .iter()
        .filter(|span| {
            span.kind == "terminology"
                && span.side == "source"
                && span.source_term.as_deref() == Some("propoziție")
        })
        .count();
    assert_eq!(repeated_source_spans, 3, "every occurrence is highlighted");

    let finding_start = finding.navigation_start.unwrap();
    let finding_end = finding.navigation_end.unwrap();
    assert!(!overlay.spans.iter().any(|span| {
        span.kind == "terminology"
            && span.side == "translation"
            && span.start < finding_end
            && finding_start < span.end
    }));

    // Removing the finding target from the current text removes its overlay; the projection is
    // not allowed to keep a stale range merely because the report still names it.
    let changed = TRANSLATION.replace("The lantern burned low.", "The lantern is gone.");
    let changed = overlays(
        &service,
        f.book(),
        f.library(),
        &f.chapter.to_string(),
        SOURCE,
        &changed,
    )
    .unwrap();
    assert!(!changed.spans.iter().any(|span| span.kind == "finding"));
}

#[tokio::test]
async fn start_resolves_the_assessor_role_and_publishes_a_completed_attempt() {
    let f = Fixture::new();
    let service = Arc::new(f.service_with_assessor());
    let (finished, mut received) = tokio::sync::oneshot::channel();
    let started = service
        .start(
            f.book(),
            AssessmentStartRequest {
                chapter: f.chapter.to_string(),
                connection: None,
                library_path: f.library().into(),
            },
            Arc::new(|_| {}),
            Box::new(move |result| {
                let _ = finished.send(result);
            }),
        )
        .unwrap();
    assert_eq!(started.state, "planned");
    let outcome = tokio::time::timeout(std::time::Duration::from_secs(5), &mut received)
        .await
        .expect("assessment run settles")
        .expect("finish callback")
        .expect("assessment run result");
    assert_eq!(outcome.state, "completed");
    let view = f
        .service()
        .view(f.book(), f.library(), &f.chapter.to_string(), TRANSLATION)
        .unwrap();
    assert_eq!(view.report.expect("published report").coverage, "partial");
}

#[tokio::test]
async fn navigation_offsets_are_utf16_units_not_bytes_on_both_paths() {
    let text = "Zori 🌅.\n\nThe lantern burned low.\n\nThree.\n";
    let f = Fixture::new_with(text);
    f.publish_finding().await;
    let target = "The lantern burned low.";
    let byte_start = text.find(target).unwrap();
    let byte_end = byte_start + target.len();
    let utf16_start = text[..byte_start].encode_utf16().count();
    let utf16_end = text[..byte_end].encode_utf16().count();
    assert_ne!(
        byte_start, utf16_start,
        "the fixture must have a non-ASCII prefix"
    );

    let service = f.service();
    let view = service
        .view(f.book(), f.library(), &f.chapter.to_string(), text)
        .unwrap();
    let report_operation = view.report.as_ref().expect("report").operation.clone();
    let finding = view
        .report
        .expect("report")
        .findings
        .into_iter()
        .next()
        .expect("finding");
    assert_eq!(finding.range_start, Some(byte_start as u32));
    assert_eq!(finding.range_end, Some(byte_end as u32));
    assert_eq!(finding.navigation_start, Some(utf16_start as u32));
    assert_eq!(finding.navigation_end, Some(utf16_end as u32));

    let preview = service
        .preview_finding(
            f.book(),
            &f.chapter.to_string(),
            &report_operation,
            &finding.id,
            text,
        )
        .unwrap();
    assert_eq!(preview.range_start, Some(byte_start as u32));
    assert_eq!(preview.range_end, Some(byte_end as u32));
    assert_eq!(preview.navigation_start, Some(utf16_start as u32));
    assert_eq!(preview.navigation_end, Some(utf16_end as u32));
}

#[tokio::test]
async fn a_stale_preview_is_a_no_op_and_an_after_anchor_edit_applies() {
    let f = Fixture::new();
    f.publish_finding().await;
    let view = f
        .service()
        .view(f.book(), f.library(), &f.chapter.to_string(), TRANSLATION)
        .unwrap();
    let report_operation = view.report.as_ref().expect("report").operation.clone();
    let finding = view
        .report
        .expect("report")
        .findings
        .into_iter()
        .next()
        .expect("finding");
    let revision = f.revision();
    let service = f.service();

    let stale_token = service
        .preview_finding(
            f.book(),
            &f.chapter.to_string(),
            &report_operation,
            &finding.id,
            TRANSLATION,
        )
        .unwrap()
        .token
        .expect("ready preview has a token");
    let before_anchor = format!("Preface. {TRANSLATION}");
    let stale = service
        .apply_finding(
            f.book(),
            &finding.id,
            &stale_token,
            &revision,
            &before_anchor,
        )
        .unwrap();
    assert_eq!(stale.state, "stale", "{:?}", stale.message);
    assert!(stale.workspace.is_none());
    assert_eq!(f.session_text(), TRANSLATION);

    let token = service
        .preview_finding(
            f.book(),
            &f.chapter.to_string(),
            &report_operation,
            &finding.id,
            TRANSLATION,
        )
        .unwrap()
        .token
        .expect("ready preview has a token");
    let after_anchor = format!("{} Extra.\n", TRANSLATION.trim_end());
    let applied = service
        .apply_finding(f.book(), &finding.id, &token, &revision, &after_anchor)
        .unwrap();
    assert_eq!(applied.state, "applied");
    let workspace = applied
        .workspace
        .expect("applied save returns the editor view");
    let text = workspace
        .chapters
        .into_iter()
        .find(|chapter| chapter.id == f.chapter)
        .unwrap()
        .text;
    assert_eq!(
        text,
        "One quiet sentence.\n\nThe lantern guttered.\n\nThree. Extra.\n"
    );
}
