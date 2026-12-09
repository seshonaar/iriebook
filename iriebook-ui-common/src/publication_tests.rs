use super::*;
use crate::{
    publication_preview::PublicationPreviewService,
    publication_views::{
        PublicationContextView, PublicationFailureCodeView, PublicationReadinessStateView,
        ReadinessFactView, ReadinessLimitationView, ReadinessUnavailableReasonView,
    },
};
use iriebook::{
    engines::{
        analysis::word_analyzer::WordAnalyzer,
        text_processing::{
            markdown_transform::MarkdownTransformer, quote_fixer::QuoteFixer,
            whitespace_trimmer::WhitespaceTrimmer, word_replacement::WordReplacer,
        },
        validation::validator::Validator,
    },
    managers::{
        ebook_publication::EbookPublicationManager, editorial_manager::EditorialManager,
        publication_attempt::PublicationAttemptManager,
        publication_readiness::PublicationReadinessManager, source_coverage::SourceCoverageManager,
    },
    resource_access::{
        publication_attempt_store::{LocalPublicationAttemptStore, PublicationAttemptStore},
        series_catalog::WorkspaceSeriesCandidateProvider,
        translation_store::TranslationStore,
    },
    utilities::{
        publication_attempt::{AttemptState, EbookPublicationAttemptId},
        translation::EditionManifest,
        types::PublicationOptions,
    },
};
use iriebook_test_support::{
    MockArchiveAccess, MockCalibreAccess, MockGitAccess, MockPandocAccess,
};
use std::{fs, path::PathBuf, sync::Arc};
use tempfile::TempDir;
use uuid::Uuid;

struct Fixture {
    _temp: TempDir,
    library: PathBuf,
    edition_dir: PathBuf,
    edition: EditionManifest,
    source_manuscript: PathBuf,
    editorial: Arc<EditorialManager>,
    pandoc: Arc<MockPandocAccess>,
    book_path: String,
    store: Arc<LocalPublicationAttemptStore>,
    service: PublicationService,
    preview: PublicationPreviewService,
}

fn options() -> PublicationOptions {
    PublicationOptions {
        embed_cover: false,
        epub: true,
        pdf: false,
        azw3: false,
        ..Default::default()
    }
}

fn fixture(initialize: bool, accept: bool) -> Fixture {
    let temp = TempDir::new().unwrap();
    let library = temp.path().join("library");
    let source_dir = library.join("source");
    let edition_dir = library.join("edition");
    fs::create_dir_all(&source_dir).unwrap();
    fs::create_dir_all(&edition_dir).unwrap();
    let source_manuscript = source_dir.join("book.md");
    fs::write(&source_manuscript, "## One\n\nSource body.\n").unwrap();
    let source = TranslationStore::initialize_source(&source_manuscript).unwrap();
    let edition_manuscript = edition_dir.join("manuscript.md");
    fs::write(&edition_manuscript, "").unwrap();
    fs::write(
        edition_dir.join("metadata.yaml"),
        "---\ntitle: Edition\nauthor: Author\nlanguage: en\n---\n",
    )
    .unwrap();
    let edition = EditionManifest::new(source.source_id, "English", "ro", "en").unwrap();
    TranslationStore::create_edition(&edition_dir, &edition).unwrap();
    let editorial = Arc::new(EditorialManager::default());
    if initialize {
        let workspace = editorial
            .initialize(&source_manuscript, &edition_dir)
            .unwrap();
        if accept {
            let chapter = workspace.state.chapters[0].id;
            let saved = editorial
                .save_chapter(
                    &edition_dir,
                    &workspace.state,
                    chapter,
                    "Translation body.\n",
                )
                .unwrap();
            editorial
                .accept_chapter(&edition_dir, &saved.state, chapter)
                .unwrap();
        }
    }
    let pandoc = Arc::new(MockPandocAccess::new());
    let publication = Arc::new(EbookPublicationManager::new(
        Arc::new(Validator),
        Arc::new(QuoteFixer),
        Arc::new(WhitespaceTrimmer),
        Arc::new(WordAnalyzer),
        Arc::new(MarkdownTransformer),
        Arc::new(WordReplacer::new()),
        iriebook::engines::default_image_reference_validator(),
        pandoc.clone(),
        Arc::new(MockCalibreAccess::new()),
        Arc::new(MockArchiveAccess::new()),
        Arc::new(MockGitAccess::new()),
        Arc::new(WorkspaceSeriesCandidateProvider::new(library.clone())),
    ));
    let store = Arc::new(LocalPublicationAttemptStore::new(temp.path().join("attempts")).unwrap());
    let attempts = Arc::new(PublicationAttemptManager::new(store.clone()));
    let readiness = Arc::new(PublicationReadinessManager::new(
        editorial.clone(),
        Arc::new(SourceCoverageManager::default()),
    ));
    let service = PublicationService::new(readiness, Some(attempts), None, publication.clone());
    let preview = PublicationPreviewService::new(publication);
    Fixture {
        _temp: temp,
        library,
        edition_dir,
        edition,
        source_manuscript,
        editorial,
        pandoc,
        book_path: edition_manuscript.to_string_lossy().to_string(),
        store,
        service,
        preview,
    }
}

fn library_path(fixture: &Fixture) -> String {
    fixture.library.to_string_lossy().to_string()
}

fn write_manuscript(fixture: &Fixture, text: &str) {
    fs::write(fixture.edition_dir.join("manuscript.md"), text).unwrap();
}

fn parse_attempt(id: &str) -> EbookPublicationAttemptId {
    EbookPublicationAttemptId::from_uuid(Uuid::parse_str(id).unwrap())
}

fn active_attempt(
    fixture: &Fixture,
) -> Option<iriebook::utilities::publication_attempt::EbookPublicationAttempt> {
    fixture
        .service
        .view(&fixture.book_path, &library_path(fixture), options())
        .active_attempt
        .map(|attempt| {
            let key = fixture
                .store
                .instance_key(
                    std::path::Path::new(&fixture.book_path),
                    fixture.edition.edition_id,
                )
                .unwrap();
            fixture
                .store
                .load_attempt(&key, parse_attempt(&attempt.id))
                .unwrap()
        })
}

#[test]
fn view_without_editorial_state_is_readiness_unavailable_not_unready() {
    let fixture = fixture(false, false);
    let view = fixture
        .service
        .view(&fixture.book_path, &library_path(&fixture), options());
    assert!(matches!(
        view.context,
        crate::publication_views::PublicationContextView::Ready { .. }
    ));
    match view.readiness.unwrap() {
        PublicationReadinessStateView::Unavailable { reason } => {
            assert!(matches!(
                reason,
                ReadinessUnavailableReasonView::Evidence { .. }
            ));
        }
        other => panic!("expected unavailable readiness, got {other:?}"),
    }
    assert!(view.active_attempt.is_none());
}

#[test]
fn warning_view_keeps_typed_facts_limitation_and_published_count() {
    let fixture = fixture(true, true);
    let view = fixture
        .service
        .view(&fixture.book_path, &library_path(&fixture), options());
    let PublicationReadinessStateView::Ready {
        facts,
        limitations,
        published_chapter_count,
        confirmation_required,
        ..
    } = view.readiness.unwrap()
    else {
        panic!("expected ready readiness");
    };
    assert!(facts.contains(&ReadinessFactView::UnknownSourceCoverage));
    assert!(limitations.contains(&ReadinessLimitationView::ReadinessExcludesMarkdownStructure));
    assert_eq!(published_chapter_count, 1);
    assert!(confirmation_required);
}

#[test]
fn start_unavailable_requires_ack_and_mints_nothing_before_it() {
    let fixture = fixture(false, false);
    write_manuscript(&fixture, "## One\n\nTranslation body.\n");
    let refused = fixture.service.start(
        &fixture.book_path,
        &library_path(&fixture),
        options(),
        PublicationAcknowledgementView {
            fingerprint: None,
            acknowledge_readiness_unavailable: false,
        },
    );
    assert!(matches!(
        refused.failure.unwrap().code,
        PublicationFailureCodeView::ReadinessUnavailableAcknowledgementRequired
    ));
    assert!(active_attempt(&fixture).is_none());

    let accepted = fixture.service.start(
        &fixture.book_path,
        &library_path(&fixture),
        options(),
        PublicationAcknowledgementView {
            fingerprint: None,
            acknowledge_readiness_unavailable: true,
        },
    );
    assert!(accepted.failure.is_none());
    let run = accepted.run.expect("unavailable start should run");
    assert!(run.complete);
    assert!(run.terminal);
    assert!(run.outputs.epub.is_some());
    assert!(matches!(
        run.readiness_unavailable,
        Some(ReadinessUnavailableReasonView::Evidence { .. })
    ));
    let attempt = active_attempt(&fixture);
    assert!(attempt.is_none(), "a successful run is not active");
    let key = fixture
        .store
        .instance_key(
            std::path::Path::new(&fixture.book_path),
            fixture.edition.edition_id,
        )
        .unwrap();
    let stored = fixture
        .store
        .load_attempt(&key, parse_attempt(run.attempt_id.as_deref().unwrap()))
        .unwrap();
    assert_eq!(stored.state, AttemptState::Succeeded);
    assert!(stored.readiness_unavailable.is_some());
}

#[test]
fn warning_start_prepares_then_confirm_runs() {
    let fixture = fixture(true, true);
    let started = fixture.service.start(
        &fixture.book_path,
        &library_path(&fixture),
        options(),
        PublicationAcknowledgementView {
            fingerprint: None,
            acknowledge_readiness_unavailable: false,
        },
    );
    assert!(
        started.failure.is_none(),
        "unexpected start failure: {:?}",
        started.failure
    );
    assert!(started.run.is_none());
    let prepared = started.prepared.expect("warning start should prepare");
    assert!(prepared.readiness_fingerprint.is_some());
    assert!(matches!(
        active_attempt(&fixture).unwrap().state,
        AttemptState::Planned
    ));

    let confirmed = fixture.service.confirm(
        &fixture.book_path,
        &library_path(&fixture),
        &prepared.id,
        PublicationAcknowledgementView {
            fingerprint: prepared.readiness_fingerprint.clone(),
            acknowledge_readiness_unavailable: false,
        },
        options(),
    );
    assert!(confirmed.failure.is_none());
    let run = confirmed.run.expect("confirm should run");
    assert!(run.complete);
    let key = fixture
        .store
        .instance_key(
            std::path::Path::new(&fixture.book_path),
            fixture.edition.edition_id,
        )
        .unwrap();
    let stored = fixture
        .store
        .load_attempt(&key, parse_attempt(&prepared.id))
        .unwrap();
    assert_eq!(stored.state, AttemptState::Succeeded);
    assert_eq!(
        stored.confirmation.as_ref().unwrap().attempt.to_string(),
        prepared.id
    );
    assert_eq!(
        stored.confirmation.as_ref().unwrap().fingerprint.as_str(),
        prepared.readiness_fingerprint.unwrap()
    );
}

#[test]
fn publication_run_reuses_the_readiness_context_language() {
    let fixture = fixture(true, true);
    let view = fixture
        .service
        .view(&fixture.book_path, &library_path(&fixture), options());
    let PublicationReadinessStateView::Ready { fingerprint, .. } = view.readiness.unwrap() else {
        panic!("expected ready readiness");
    };
    let PublicationContextView::Ready { language, .. } = view.context else {
        panic!("expected ready context");
    };
    let action = fixture.service.start(
        &fixture.book_path,
        &library_path(&fixture),
        options(),
        PublicationAcknowledgementView {
            fingerprint: Some(fingerprint),
            acknowledge_readiness_unavailable: false,
        },
    );
    assert!(action.failure.is_none());
    let run = action.run.expect("acknowledged warning start should run");
    assert_eq!(run.language.as_ref().unwrap().language, language.language);
    let calls = fixture.pandoc.get_calls();
    let metadata = calls
        .last()
        .unwrap()
        .custom_metadata_content
        .as_ref()
        .unwrap();
    assert!(metadata.contains("language: en"), "{metadata}");
}

#[test]
fn wrong_acknowledgement_is_confirmation_stale_and_closes_prepared() {
    let fixture = fixture(true, true);
    let prepared = fixture
        .service
        .start(
            &fixture.book_path,
            &library_path(&fixture),
            options(),
            PublicationAcknowledgementView {
                fingerprint: None,
                acknowledge_readiness_unavailable: false,
            },
        )
        .prepared
        .unwrap();
    let result = fixture.service.confirm(
        &fixture.book_path,
        &library_path(&fixture),
        &prepared.id,
        PublicationAcknowledgementView {
            fingerprint: Some("deadbeef".into()),
            acknowledge_readiness_unavailable: false,
        },
        options(),
    );
    assert!(matches!(
        result.failure.unwrap().code,
        PublicationFailureCodeView::ConfirmationStale
    ));
    assert!(active_attempt(&fixture).is_none());
    let key = fixture
        .store
        .instance_key(
            std::path::Path::new(&fixture.book_path),
            fixture.edition.edition_id,
        )
        .unwrap();
    assert_eq!(
        fixture
            .store
            .load_attempt(&key, parse_attempt(&prepared.id))
            .unwrap()
            .state,
        AttemptState::Abandoned
    );
}

#[test]
fn readiness_change_between_prepare_and_confirm_maps_to_readiness_changed() {
    let fixture = fixture(true, true);
    let prepared = fixture
        .service
        .start(
            &fixture.book_path,
            &library_path(&fixture),
            options(),
            PublicationAcknowledgementView {
                fingerprint: None,
                acknowledge_readiness_unavailable: false,
            },
        )
        .prepared
        .unwrap();
    let workspace = fixture.editorial.open(&fixture.edition_dir).unwrap();
    let chapter = workspace.state.chapters[0].id;
    fixture
        .editorial
        .save_chapter(
            &fixture.edition_dir,
            &workspace.state,
            chapter,
            "Changed translation.\n",
        )
        .unwrap();
    let result = fixture.service.confirm(
        &fixture.book_path,
        &library_path(&fixture),
        &prepared.id,
        PublicationAcknowledgementView {
            fingerprint: prepared.readiness_fingerprint.clone(),
            acknowledge_readiness_unavailable: false,
        },
        options(),
    );
    assert!(matches!(
        result.failure.unwrap().code,
        PublicationFailureCodeView::ReadinessChanged
    ));
    assert!(active_attempt(&fixture).is_none());
}

#[test]
fn second_start_is_pending_and_abandon_releases_the_prepared_lease() {
    let fixture = fixture(true, true);
    let first = fixture
        .service
        .start(
            &fixture.book_path,
            &library_path(&fixture),
            options(),
            PublicationAcknowledgementView {
                fingerprint: None,
                acknowledge_readiness_unavailable: false,
            },
        )
        .prepared
        .unwrap();
    let second = fixture.service.start(
        &fixture.book_path,
        &library_path(&fixture),
        options(),
        PublicationAcknowledgementView {
            fingerprint: None,
            acknowledge_readiness_unavailable: false,
        },
    );
    assert!(matches!(
        second.failure.unwrap().code,
        PublicationFailureCodeView::PreparedAttemptPending { .. }
    ));
    let abandoned = fixture.service.abandon(
        &fixture.book_path,
        &library_path(&fixture),
        &first.id,
        options(),
    );
    assert!(abandoned.failure.is_none());
    assert!(active_attempt(&fixture).is_none());
    let again = fixture.service.start(
        &fixture.book_path,
        &library_path(&fixture),
        options(),
        PublicationAcknowledgementView {
            fingerprint: None,
            acknowledge_readiness_unavailable: false,
        },
    );
    assert!(again.prepared.is_some());
}

#[test]
fn one_prepared_lease_refuses_another_edition_until_it_is_abandoned() {
    let fixture = fixture(true, true);
    let first = fixture
        .service
        .start(
            &fixture.book_path,
            &library_path(&fixture),
            options(),
            PublicationAcknowledgementView {
                fingerprint: None,
                acknowledge_readiness_unavailable: false,
            },
        )
        .prepared
        .unwrap();
    let second_dir = fixture.library.join("edition-two");
    fs::create_dir_all(&second_dir).unwrap();
    let second_manuscript = second_dir.join("manuscript.md");
    fs::write(&second_manuscript, "").unwrap();
    fs::write(
        second_dir.join("metadata.yaml"),
        "---\ntitle: Second\nauthor: Author\nlanguage: en\n---\n",
    )
    .unwrap();
    let second_manifest =
        EditionManifest::new(fixture.edition.source_id, "Second", "ro", "en").unwrap();
    TranslationStore::create_edition(&second_dir, &second_manifest).unwrap();
    fixture
        .editorial
        .initialize(&fixture.source_manuscript, &second_dir)
        .unwrap();
    let second_book = second_manuscript.to_string_lossy().to_string();

    let pending = fixture.service.start(
        &second_book,
        &library_path(&fixture),
        options(),
        PublicationAcknowledgementView {
            fingerprint: None,
            acknowledge_readiness_unavailable: false,
        },
    );
    assert!(matches!(
        pending.failure.unwrap().code,
        PublicationFailureCodeView::PreparedAttemptPending {
            attempt_id,
            ..
        } if attempt_id == first.id
    ));

    let abandoned = fixture.service.abandon(
        &fixture.book_path,
        &library_path(&fixture),
        &first.id,
        options(),
    );
    assert!(abandoned.failure.is_none());
    let second = fixture.service.start(
        &second_book,
        &library_path(&fixture),
        options(),
        PublicationAcknowledgementView {
            fingerprint: None,
            acknowledge_readiness_unavailable: false,
        },
    );
    assert!(second.prepared.is_some());
}

#[test]
fn preview_writes_no_attempt_state_and_runs_without_editorial_state() {
    let fixture = fixture(false, false);
    write_manuscript(&fixture, "## One\n\nTranslation body.\n");
    let preview = fixture
        .preview
        .preview(&fixture.book_path, &library_path(&fixture), options());
    assert!(preview.failure.is_none());
    let run = preview.run.expect("preview should run");
    assert!(run.attempt_id.is_none());
    assert!(run.complete);
    assert!(run.outputs.epub.is_some());
    assert!(active_attempt(&fixture).is_none());
    let key = fixture
        .store
        .instance_key(
            std::path::Path::new(&fixture.book_path),
            fixture.edition.edition_id,
        )
        .unwrap();
    assert!(fixture.store.load_active(&key).unwrap().is_none());
}

#[test]
fn preview_structural_failure_is_typed_and_creates_no_attempt() {
    let fixture = fixture(false, false);
    let manuscript = fixture.edition_dir.join("manuscript.md");
    fs::write(&manuscript, "## One\n\n\"unclosed quote.\n").unwrap();
    let preview = fixture
        .preview
        .preview(&fixture.book_path, &library_path(&fixture), options());
    assert!(preview.failure.is_none());
    let run = preview
        .run
        .expect("validation failure is still a typed preview run");
    assert!(run.structural_failure);
    assert!(run.validation_error.is_some());
    assert!(run.attempt_id.is_none());
    assert!(
        fixture
            .service
            .view(&fixture.book_path, &library_path(&fixture), options())
            .active_attempt
            .is_none()
    );
}

#[test]
fn confirming_through_a_different_book_path_does_not_drop_the_prepared_lease() {
    let fixture = fixture(true, true);
    let prepared = fixture
        .service
        .start(
            &fixture.book_path,
            &library_path(&fixture),
            options(),
            PublicationAcknowledgementView {
                fingerprint: None,
                acknowledge_readiness_unavailable: false,
            },
        )
        .prepared
        .unwrap();
    let other = fixture.library.join("other.md");
    fs::write(&other, "## Other\n\nText.\n").unwrap();
    let wrong_book = other.to_string_lossy().to_string();
    let refused = fixture.service.confirm(
        &wrong_book,
        &library_path(&fixture),
        &prepared.id,
        PublicationAcknowledgementView {
            fingerprint: prepared.readiness_fingerprint.clone(),
            acknowledge_readiness_unavailable: false,
        },
        options(),
    );
    assert!(matches!(
        refused.failure.unwrap().code,
        PublicationFailureCodeView::PreparedAttemptPending { .. }
    ));
    let abandoned = fixture.service.abandon(
        &fixture.book_path,
        &library_path(&fixture),
        &prepared.id,
        options(),
    );
    assert!(abandoned.failure.is_none());
}

#[test]
fn context_failure_keeps_the_prepared_lease_and_abandon_can_still_close_it() {
    let fixture = fixture(true, true);
    let prepared = fixture
        .service
        .start(
            &fixture.book_path,
            &library_path(&fixture),
            options(),
            PublicationAcknowledgementView {
                fingerprint: None,
                acknowledge_readiness_unavailable: false,
            },
        )
        .prepared
        .unwrap();
    fs::remove_file(
        fixture
            .edition_dir
            .join(".iriebook/translation/edition.json"),
    )
    .unwrap();
    let failed = fixture.service.confirm(
        &fixture.book_path,
        &library_path(&fixture),
        &prepared.id,
        PublicationAcknowledgementView {
            fingerprint: prepared.readiness_fingerprint.clone(),
            acknowledge_readiness_unavailable: false,
        },
        options(),
    );
    assert!(matches!(
        failed.failure.as_ref().unwrap().code,
        PublicationFailureCodeView::EditionRequired
    ));
    assert_eq!(
        failed
            .prepared
            .as_ref()
            .map(|prepared| prepared.id.as_str()),
        Some(prepared.id.as_str())
    );

    let abandoned = fixture.service.abandon(
        &fixture.book_path,
        &library_path(&fixture),
        &prepared.id,
        options(),
    );
    assert!(abandoned.failure.is_none());
    assert!(active_attempt(&fixture).is_none());
}

#[test]
fn missing_requested_artifact_settles_partial_and_reports_the_failure() {
    let fixture = fixture(false, false);
    write_manuscript(&fixture, "## One\n\nTranslation body.\n");
    fs::remove_file(fixture.edition_dir.join("metadata.yaml")).unwrap();
    let action = fixture.service.start(
        &fixture.book_path,
        &library_path(&fixture),
        options(),
        PublicationAcknowledgementView {
            fingerprint: None,
            acknowledge_readiness_unavailable: true,
        },
    );
    assert!(action.failure.is_none());
    let run = action.run.expect("run result");
    assert!(!run.complete);
    assert!(!run.terminal);
    assert_eq!(
        run.failure,
        Some(crate::publication_views::AttemptFailureReasonView::PartialArtifacts)
    );
    assert!(!run.missing.is_empty());
}

#[test]
fn context_unavailable_start_fails_before_minting_an_attempt() {
    let fixture = fixture(true, true);
    fs::remove_file(
        fixture
            .edition_dir
            .join(".iriebook/translation/edition.json"),
    )
    .unwrap();
    let started = fixture.service.start(
        &fixture.book_path,
        &library_path(&fixture),
        options(),
        PublicationAcknowledgementView {
            fingerprint: None,
            acknowledge_readiness_unavailable: true,
        },
    );
    assert!(matches!(
        started.failure.unwrap().code,
        PublicationFailureCodeView::EditionRequired
    ));
    assert!(active_attempt(&fixture).is_none());
}

#[test]
fn no_formats_refuses_start_and_preview_before_anything_runs() {
    let fixture = fixture(false, false);
    let no_formats = PublicationOptions {
        embed_cover: false,
        epub: false,
        pdf: false,
        azw3: false,
        ..Default::default()
    };
    let started = fixture.service.start(
        &fixture.book_path,
        &library_path(&fixture),
        no_formats,
        PublicationAcknowledgementView {
            fingerprint: None,
            acknowledge_readiness_unavailable: true,
        },
    );
    assert!(matches!(
        started.failure.unwrap().code,
        PublicationFailureCodeView::NoFormatsSelected
    ));
    let preview = fixture
        .preview
        .preview(&fixture.book_path, &library_path(&fixture), no_formats);
    assert!(matches!(
        preview.failure.unwrap().code,
        PublicationFailureCodeView::NoFormatsSelected
    ));
    assert!(active_attempt(&fixture).is_none());
}

#[test]
fn no_attempt_manager_reports_store_issue_but_preview_still_works() {
    let fixture = fixture(false, false);
    write_manuscript(&fixture, "## One\n\nTranslation body.\n");
    let readiness = Arc::new(PublicationReadinessManager::new(
        fixture.editorial.clone(),
        Arc::new(SourceCoverageManager::default()),
    ));
    let publication = Arc::new(EbookPublicationManager::new(
        Arc::new(Validator),
        Arc::new(QuoteFixer),
        Arc::new(WhitespaceTrimmer),
        Arc::new(WordAnalyzer),
        Arc::new(MarkdownTransformer),
        Arc::new(WordReplacer::new()),
        iriebook::engines::default_image_reference_validator(),
        Arc::new(MockPandocAccess::new()),
        Arc::new(MockCalibreAccess::new()),
        Arc::new(MockArchiveAccess::new()),
        Arc::new(MockGitAccess::new()),
        Arc::new(WorkspaceSeriesCandidateProvider::new(
            fixture.library.clone(),
        )),
    ));
    let service = PublicationService::new(
        readiness,
        None,
        Some(PublicationFailureView {
            code: PublicationFailureCodeView::AttemptStoreUnavailable,
            message: Some("no store".into()),
        }),
        publication.clone(),
    );
    let view = service.view(&fixture.book_path, &library_path(&fixture), options());
    assert!(matches!(
        view.attempt_store_issue.unwrap().code,
        PublicationFailureCodeView::AttemptStoreUnavailable
    ));
    let preview = PublicationPreviewService::new(publication).preview(
        &fixture.book_path,
        &library_path(&fixture),
        options(),
    );
    assert!(preview.run.is_some());
}
