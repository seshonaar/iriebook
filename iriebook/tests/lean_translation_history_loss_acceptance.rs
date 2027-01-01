//! Independent acceptance that local-only review history can disappear without blocking
//! opening, saving, accepting, or publishing, and that assessments stay advisory.

use iriebook::{
    engines::{
        analysis::word_analyzer::WordAnalyzer,
        text_processing::{
            markdown_transform::MarkdownTransformer, quote_fixer::QuoteFixer,
            whitespace_trimmer::WhitespaceTrimmer, word_replacement::WordReplacer,
        },
        translation::context_budget::{ContextBudget, ContextBudgetEngine},
        validation::validator::Validator,
    },
    managers::{
        ebook_publication::{EbookPublicationManager, PublishArgs},
        editorial_drafts::EditorialDraftManager,
        editorial_manager::EditorialManager,
        generation_locks::ChapterGenerationLocks,
        publication_readiness::PublicationReadinessManager,
        translation_assessment::{
            AssessmentOutcome, AssessmentPreview, AssessmentRequest, ReportReading,
            TranslationAssessmentManager,
        },
    },
    resource_access::{
        archive::ZipArchiver, calibre::CalibreConverter, git::GitClient, pandoc::PandocConverter,
        publication_context, series_catalog::WorkspaceSeriesCandidateProvider,
        translation_store::TranslationStore,
    },
    utilities::{
        chapter_operations::{ModelProvenance, ReasoningEffort},
        publication_readiness::{AssessmentInfo, ReadinessFactCode},
        translation::EditionManifest,
        translation_chapters::ChapterId,
        types::PublicationOptions,
    },
};
use iriebook_test_support::ScriptedProvider;
use std::{fs, path::PathBuf, sync::Arc};
use tempfile::TempDir;

const SOURCE: &str = "Prima propoziție stă pe masă.\n\nA doua propoziție arde lin.\n\nA treia propoziție se termină.\n";
const TRANSLATION: &str = "One quiet sentence.\n\nThe lantern burned low.\n\nThree.\n";

struct Fixture {
    root: TempDir,
    source_folder: PathBuf,
    edition: PathBuf,
    editorial: Arc<EditorialManager>,
    locks: Arc<ChapterGenerationLocks>,
    chapter: ChapterId,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let source_folder = root.path().join("original");
        fs::create_dir_all(&source_folder).unwrap();
        let source = source_folder.join("source.md");
        fs::write(&source, SOURCE).unwrap();
        let project = TranslationStore::initialize_source(&source).unwrap();
        let edition = root.path().join("english");
        fs::create_dir_all(&edition).unwrap();
        fs::write(edition.join("manuscript.md"), "").unwrap();
        TranslationStore::create_edition(
            &edition,
            &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
        )
        .unwrap();
        fs::write(
            edition.join("metadata.yaml"),
            "---\ntitle: Lean Translation\nauthor: Synthetic Author\nlanguage: en\n---\n",
        )
        .unwrap();
        let editorial = Arc::new(EditorialManager::default());
        let initialized = editorial.initialize(&source, &edition).unwrap();
        let chapter = initialized.state.chapters[0].id;
        let drafts = EditorialDraftManager::new(editorial.clone());
        let checkpoint = drafts.start(&edition).unwrap();
        let checkpoint = drafts
            .edit(&edition, &checkpoint, chapter, TRANSLATION)
            .unwrap();
        drafts.flush(&edition, &checkpoint).unwrap();
        let state = editorial.open(&edition).unwrap().state;
        editorial.accept_chapter(&edition, &state, chapter).unwrap();
        Self {
            root,
            source_folder,
            edition,
            editorial,
            locks: Arc::new(ChapterGenerationLocks::new()),
            chapter,
        }
    }

    fn manager(&self) -> TranslationAssessmentManager {
        TranslationAssessmentManager::new(
            self.editorial.clone(),
            Arc::new(ContextBudgetEngine),
            self.locks.clone(),
        )
    }

    fn request(&self) -> AssessmentRequest {
        AssessmentRequest {
            chapter: self.chapter,
            model: ModelProvenance::new("fake", "deterministic/echo").unwrap(),
            budget: ContextBudget {
                context_window: 8192,
                reserved_output: 400,
                reserved_reasoning: 20,
                safety_headroom: 200,
                protocol_overhead: 50,
            },
            effort: ReasoningEffort::None,
            review_language: "en".into(),
            source: self.source_folder.clone(),
        }
    }
}

fn publication_manager(workspace: PathBuf) -> EbookPublicationManager {
    EbookPublicationManager::new(
        Arc::new(Validator),
        Arc::new(QuoteFixer),
        Arc::new(WhitespaceTrimmer),
        Arc::new(WordAnalyzer),
        Arc::new(MarkdownTransformer),
        Arc::new(WordReplacer::new()),
        iriebook::engines::default_image_reference_validator(),
        Arc::new(PandocConverter),
        Arc::new(CalibreConverter),
        Arc::new(ZipArchiver),
        Arc::new(GitClient),
        Arc::new(WorkspaceSeriesCandidateProvider::new(workspace)),
    )
}

fn publish_epub(root: &std::path::Path, edition: &std::path::Path) -> PathBuf {
    let options = PublicationOptions {
        embed_cover: false,
        epub: true,
        pdf: false,
        azw3: false,
        ..Default::default()
    };
    let context = publication_context::for_book(&edition.join("manuscript.md"), options).unwrap();
    let result = publication_manager(root.to_path_buf())
        .publish(PublishArgs {
            context,
            output_path: None,
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })
        .unwrap();
    assert!(result.validation_passed, "{:?}", result.validation_error);
    result.epub_output_path.expect("EPUB output path")
}

#[tokio::test]
async fn local_assessment_history_is_advisory_and_its_loss_never_blocks_open_save_or_publication() {
    let f = Fixture::new();
    let manager = f.manager();
    let AssessmentPreview::Planned { operation, .. } =
        manager.preview(&f.edition, f.request()).unwrap()
    else {
        panic!("assessment preview must plan an operation");
    };
    let provider = ScriptedProvider::new().succeed(
        r#"{"findings":[{"category":"voice","severity":"major","target":"The lantern burned low.","rationale":"Tone shifted.","suggestion":"The lantern guttered."}]}"#,
    );
    let outcome = manager
        .run(&f.edition, operation.id, &provider)
        .await
        .unwrap();
    let AssessmentOutcome::Completed { operation, report } = outcome else {
        panic!("assessment run must complete");
    };
    let Some(ReportReading::Applicable(verified)) = manager.latest(&f.edition, f.chapter).unwrap()
    else {
        panic!("the published assessment report must be verified and applicable");
    };
    assert_eq!(verified.findings().len(), 1);

    let local = f.edition.join(".iriebook/local/translation");
    assert!(
        local.join("operations").is_dir(),
        "operations must be local"
    );
    assert_eq!(
        fs::read_dir(local.join("assessments"))
            .unwrap()
            .filter_map(Result::ok)
            .count(),
        1,
        "assessment report must be local"
    );
    assert!(!f.edition.join(".iriebook/translation/operations").exists());
    assert!(!f.edition.join(".iriebook/translation/assessments").exists());
    assert!(manager.report(&f.edition, operation.id).unwrap().is_some());
    assert!(manager.latest(&f.edition, f.chapter).unwrap().is_some());

    let context = publication_context::for_book(
        &f.edition.join("manuscript.md"),
        PublicationOptions::default(),
    )
    .unwrap();
    let readiness = PublicationReadinessManager::default();
    let baseline = readiness.project(&f.edition, &context, None).unwrap();
    let informed = readiness
        .project(
            &f.edition,
            &context,
            Some(AssessmentInfo {
                verdict: report.verdict.clone(),
                stale: false,
            }),
        )
        .unwrap();
    assert_eq!(
        baseline.fingerprint, informed.fingerprint,
        "advisory assessment facts must not change the readiness fingerprint"
    );
    assert!(!baseline.facts.contains(&ReadinessFactCode::AssessmentInfo));
    assert!(informed.facts.contains(&ReadinessFactCode::AssessmentInfo));
    assert!(informed.assessment.is_some());

    // Losing the whole local translation cache removes review history only.
    fs::remove_dir_all(f.edition.join(".iriebook/local")).unwrap();
    let reopened = EditorialManager::default().open(&f.edition).unwrap();
    assert_eq!(reopened.chapters[0].working, TRANSLATION);

    let after_loss = f.manager();
    assert!(after_loss.latest(&f.edition, f.chapter).unwrap().is_none());
    assert!(
        after_loss
            .report(&f.edition, operation.id)
            .unwrap()
            .is_none()
    );
    assert!(after_loss.operations(&f.edition).unwrap().is_empty());

    let updated_text = "One quiet sentence.\n\nThe lantern guttered low.\n\nThree.\n";
    let saved = EditorialManager::default()
        .save_chapter(&f.edition, &reopened.state, f.chapter, updated_text)
        .unwrap();
    let accepted = EditorialManager::default()
        .accept_chapter(&f.edition, &saved.state, f.chapter)
        .unwrap();
    assert_eq!(accepted.chapters[0].working, updated_text);
    assert_eq!(
        fs::read_to_string(f.edition.join("manuscript.md")).unwrap(),
        updated_text
    );
    let context_after = publication_context::for_book(
        &f.edition.join("manuscript.md"),
        PublicationOptions::default(),
    )
    .unwrap();
    let readiness_after = readiness.project(&f.edition, &context_after, None).unwrap();
    assert!(
        !readiness_after
            .facts
            .contains(&ReadinessFactCode::AssessmentInfo)
    );

    let epub = publish_epub(f.root.path(), &f.edition);
    assert!(
        epub.is_file(),
        "publication after local-history loss must produce an EPUB"
    );
    assert!(fs::metadata(&epub).unwrap().len() > 0);
    assert!(
        !f.edition
            .join(".iriebook/local/translation/assessments")
            .exists()
    );
}
