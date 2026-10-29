use anyhow::Result;
use iriebook::{
    engines::{
        traits::TranslationChapterEngine,
        translation::contracts::{EditorialTransitions, TranslationChapters},
    },
    managers::{editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager},
    resource_access::{editorial_store::EditorialStore, translation_store::TranslationStore},
    utilities::{translation::EditionManifest, translation_chapters::*},
};
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

struct LockCheckingChapters {
    edition: PathBuf,
    calls: Arc<AtomicUsize>,
}

impl TranslationChapterEngine for LockCheckingChapters {
    fn detect(&self, source: &str) -> Result<Vec<DetectedSection>> {
        assert!(
            EditorialStore::lease(&self.edition).is_err(),
            "Engine validation must run while its manager holds the writer lease"
        );
        self.calls.fetch_add(1, Ordering::SeqCst);
        TranslationChapters.detect(source)
    }
    fn reconcile(&self, previous: &[ChapterRecord], source: &str) -> Result<ChapterReconciliation> {
        TranslationChapters.reconcile(previous, source)
    }
}

#[test]
fn injected_chapter_strategy_is_used_inside_the_lock_for_reads_writes_drafts_and_recovery() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source.md");
    fs::write(&source, "## First\nOriginal\n").unwrap();
    let project = TranslationStore::initialize_source(&source).unwrap();
    let edition = root.path().join("edition");
    fs::create_dir(&edition).unwrap();
    fs::write(edition.join("manuscript.md"), "").unwrap();
    TranslationStore::create_edition(
        &edition,
        &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
    )
    .unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let manager = Arc::new(EditorialManager::new(
        Arc::new(LockCheckingChapters {
            edition: edition.clone(),
            calls: calls.clone(),
        }),
        Arc::new(EditorialTransitions),
    ));
    let mut last = 0;
    let mut checked = || {
        let now = calls.load(Ordering::SeqCst);
        assert!(now > last, "Injected strategy was bypassed");
        last = now;
    };
    let state = manager.initialize(&source, &edition).unwrap().state;
    checked();
    manager.open(&edition).unwrap();
    checked();
    let saved = manager
        .save_chapter(&edition, &state, state.chapters[0].id, "Translated\n")
        .unwrap();
    checked();
    let accepted = manager
        .accept_chapter(&edition, &saved.state, state.chapters[0].id)
        .unwrap();
    checked();
    let mut next = accepted.state.clone();
    next.revision = uuid::Uuid::new_v4();
    manager
        .prepare_save(&edition, Some(&accepted.state), &next, &[])
        .unwrap();
    checked();
    manager.recover_interrupted_save(&edition).unwrap();
    checked();
    let drafts = EditorialDraftManager::new(manager);
    let draft = drafts.start(&edition).unwrap();
    checked();
    let draft = drafts
        .edit(&edition, &draft, state.chapters[0].id, "Pending\n")
        .unwrap();
    checked();
    let draft = drafts
        .accept(&edition, &draft, state.chapters[0].id)
        .unwrap();
    checked();
    let saved = drafts.flush(&edition, &draft).unwrap();
    checked();
    drafts.list_checkpoints(&edition).unwrap();
    checked();
    drafts.resume_checkpoint(&edition, saved.id).unwrap();
    checked();
    fs::write(edition.join("manuscript.md"), "External wording\n").unwrap();
    let refreshed = drafts.refresh(&source, &edition, &saved).unwrap();
    checked();
    let review = refreshed.review.unwrap();
    let edits = drafts.texts(&edition, &saved).unwrap();
    drafts.resolve(&edition, &saved, review.id, &edits).unwrap();
    checked();
}
