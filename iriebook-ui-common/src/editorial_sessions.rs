//! Library-bound ownership for portable editor branches. Navigation never reloads
//! an existing session; external observations enter only through explicit Refresh.
//!
//! A clean open creates a fresh branch head rather than reusing an old one: a head is mutable,
//! and two processes must never share one. The previous clean head contains no wording the
//! saved manuscript does not already have, so history retention retires it. Dirty heads are
//! never guessed around; they require explicit resume.

use anyhow::{Context, Result, bail, ensure};
use iriebook::{
    managers::{
        editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager,
        editorial_retention::EditorialRetentionManager, generation_locks::ChapterGenerationLocks,
        source_structure::SourceStructureManager,
    },
    utilities::{
        editorial::{EditorialState, EditorialWorkspace},
        editorial_drafts::{ChapterEdit, DraftCheckpoint, EditorialToken, RefreshReview},
        source_structure::{SourceSectionAssignment, SourceStructurePlan, SourceStructurePreview},
        translation::EditionId,
        translation_chapters::ChapterId,
    },
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

mod lifecycle;
mod recovery;
mod settlement;

pub struct EditorialSessionView {
    pub requires_reconnect: bool,
    pub checkpoint: DraftCheckpoint,
    pub chapters: Vec<ChapterEdit>,
    /// The whole-book metadata chapter, when the edition has one.
    pub metadata: Option<ChapterEdit>,
    pub review: Option<RefreshReview>,
    pub saved: iriebook::utilities::editorial::EditorialWorkspace,
    /// (source, translation), captured at explicit Refresh, never live file reads.
    pub review_texts: Option<(String, String)>,
    pub review_saved: Option<iriebook::utilities::editorial::EditorialWorkspace>,
    /// No file watching: this fact is only about the last explicit Refresh.
    pub source_matches_at_last_refresh: Option<bool>,
}

pub struct EditorialSessionStatus {
    pub view: EditorialSessionView,
    pub requires_resume: bool,
    pub recovery_required: bool,
}

pub enum EditorialIntent {
    Save,
    Accept(ChapterId),
    Refresh,
    RefreshMetadata,
}

pub enum EditorialRecoveryAction {
    Inspect,
    Recover,
    Resume(EditorialToken),
}

pub enum EditorialOpeningState {
    Opened(Box<EditorialSessionView>),
    ResumeRequired {
        checkpoints: Vec<DraftCheckpoint>,
        after_recovery: bool,
    },
    RecoveryRequired,
}

pub struct EditorialSettlement {
    pub view: EditorialSessionView,
    /// Checkpoint succeeded but the requested canonical operation failed. Return
    /// the new revision so the adapter never loses track of durable pending input.
    pub operation_error: Option<String>,
}

/// One canonical transition that may or may not publish new state. `Unchanged` is used
/// when an engine examined the current state and refused to write (for example an
/// ambiguous source-update target); it must not move the checkpoint.
#[allow(clippy::large_enum_variant)]
pub enum SessionTransition<T> {
    Published(EditorialWorkspace),
    Unchanged(T),
}

/// The session result of one transition. `Published` carries the adopted view; `Unchanged`
/// carries whatever typed refusal the transition produced and leaves the checkpoint alone.
#[allow(clippy::large_enum_variant)]
pub enum SessionTransitionResult<T> {
    Published(EditorialSessionView),
    Unchanged(T),
}

impl EditorialSettlement {
    fn succeeded(self) -> Result<EditorialSessionView> {
        if let Some(error) = self.operation_error {
            bail!(error);
        }
        Ok(self.view)
    }
}

struct Session {
    requires_reconnect: bool,
    source: PathBuf,
    edition: PathBuf,
    checkpoint: DraftCheckpoint,
    review: Option<RefreshReview>,
    source_matches_at_last_refresh: Option<bool>,
    requires_resume: bool,
    last_retention: Instant,
}

/// A long editing session can orphan many text versions without ever closing. Retention is
/// best-effort and throttled so ordinary saves do not pay for a directory scan each time.
const RETENTION_INTERVAL: Duration = Duration::from_secs(10 * 60);

pub struct EditorialSessions {
    settlement_busy: AtomicBool,
    retired: AtomicBool,
    suspended: AtomicBool,
    editorial: Arc<EditorialManager>,
    drafts: Arc<EditorialDraftManager>,
    structures: Arc<SourceStructureManager>,
    /// Consulted, never held here: generation ownership is a core fact. The session only
    /// decides what a refusal means for the editor.
    generation_locks: Arc<ChapterGenerationLocks>,
    library: PathBuf,
    sessions: Mutex<HashMap<EditionId, Session>>,
}

impl EditorialSessions {
    /// The generation registry is a required argument: an editor and a generation run that
    /// do not share one would silently not see each other, so an unshared registry must be
    /// unrepresentable rather than merely discouraged.
    pub fn new(library: PathBuf, generation_locks: Arc<ChapterGenerationLocks>) -> Self {
        let editorial = Arc::new(EditorialManager::default());
        let drafts = Arc::new(EditorialDraftManager::new(editorial.clone()));
        let structures = Arc::new(SourceStructureManager::new(
            drafts.clone(),
            Arc::new(iriebook::engines::translation::contracts::SourceStructures),
        ));
        Self::with_managers(library, editorial, drafts, structures, generation_locks)
    }

    pub fn with_managers(
        library: PathBuf,
        editorial: Arc<EditorialManager>,
        drafts: Arc<EditorialDraftManager>,
        structures: Arc<SourceStructureManager>,
        generation_locks: Arc<ChapterGenerationLocks>,
    ) -> Self {
        Self {
            settlement_busy: AtomicBool::new(false),
            retired: AtomicBool::new(false),
            suspended: AtomicBool::new(false),
            editorial,
            drafts,
            structures,
            generation_locks,
            library,
            sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn open(&self, edition: &Path) -> Result<EditorialSessionView> {
        match self.inspect_open(edition)? {
            EditorialOpeningState::Opened(view) => Ok(*view),
            EditorialOpeningState::ResumeRequired { .. } => bail!(
                "Pending editor checkpoints exist; select one explicitly to resume before opening new work"
            ),
            EditorialOpeningState::RecoveryRequired => bail!(
                "An interrupted editorial save needs explicit recovery before further operations"
            ),
        }
    }

    pub fn inspect_open(&self, edition: &Path) -> Result<EditorialOpeningState> {
        let (edition, source) = self.resolve_paths(edition)?;
        // Opening serializes with every other session operation, including a cached
        // session read. Holding the session lock before file leases keeps concurrent
        // callers from racing the edition writer lock.
        let mut sessions = self.lock()?;
        if let Some(session) = sessions.values().find(|s| s.edition == edition) {
            if self.editorial.pending_editorial_present(&edition)?
                && self.editorial.recovery_required(&edition)?
            {
                return Ok(EditorialOpeningState::RecoveryRequired);
            }
            if session.requires_resume {
                return Ok(EditorialOpeningState::ResumeRequired {
                    checkpoints: self.drafts.list_checkpoints(&edition)?,
                    after_recovery: true,
                });
            }
            return Ok(EditorialOpeningState::Opened(Box::new(view(
                session,
                &self.drafts,
            )?)));
        }
        if let Err(error) = self.editorial.migrate_local_history(&edition) {
            tracing::warn!(
                edition = %edition.display(),
                error = %format!("{error:#}"),
                "Local history migration was skipped"
            );
        }
        if self.editorial.pending_editorial_present(&edition)?
            && self.editorial.recovery_required(&edition)?
        {
            return Ok(EditorialOpeningState::RecoveryRequired);
        }
        let checkpoints = self.drafts.list_checkpoints(&edition)?;
        if checkpoints.iter().any(|c| c.is_dirty()) {
            return Ok(EditorialOpeningState::ResumeRequired {
                checkpoints,
                after_recovery: false,
            });
        }
        // A clean open starts a fresh branch head so two processes never share a mutable head.
        // The previous clean heads are interchangeable with the saved baseline now; retire the
        // dead ones before creating this session's head. Dirty heads returned above, and the
        // retention pass refuses to guess around a pending write.
        match EditorialRetentionManager.cleanup(&edition) {
            Ok(report) if report.deleted_checkpoints > 0 || report.deleted_snapshots > 0 => {
                tracing::info!(
                    deleted_checkpoints = report.deleted_checkpoints,
                    deleted_snapshots = report.deleted_snapshots,
                    reclaimed_bytes = report.reclaimed_bytes,
                    "Retired dead editorial history"
                );
            }
            Ok(_) => {}
            Err(error) => {
                tracing::warn!(
                    edition = %edition.display(),
                    error = %format!("{error:#}"),
                    "Editorial history retention was skipped"
                );
            }
        }
        let workspace = self.editorial.initialize(&source, &edition)?;
        ensure!(
            !sessions.contains_key(&workspace.state.edition_id),
            "This edition already has an editor at a different path; preserve it and reopen explicitly"
        );
        let checkpoint = self.drafts.start(&edition)?;
        let id = checkpoint.baseline.edition_id;
        sessions.insert(
            id,
            Session {
                requires_reconnect: false,
                source,
                edition,
                checkpoint,
                review: None,
                source_matches_at_last_refresh: None,
                requires_resume: false,
                last_retention: Instant::now(),
            },
        );
        Ok(EditorialOpeningState::Opened(Box::new(view(
            &sessions[&id],
            &self.drafts,
        )?)))
    }

    pub fn available_checkpoints(&self, edition: &Path) -> Result<Vec<DraftCheckpoint>> {
        let (edition, _) = self.resolve_paths(edition)?;
        self.drafts.list_checkpoints(&edition)
    }

    /// Read-only observation of the original book's current metadata files.
    pub fn metadata_refresh_preview(
        &self,
        id: EditionId,
        expected_revision: EditorialToken,
    ) -> Result<iriebook::utilities::translation_metadata::MetadataRefresh> {
        let mut sessions = self.lock()?;
        let session = current(&mut sessions, id, expected_revision)?;
        self.drafts
            .metadata_refresh_preview(&session.source, &session.edition, &session.checkpoint)
    }

    /// Explicitly finish a published disk intent, without replaying or choosing a
    /// checkpoint. Existing branches survive; callers must explicitly resume and
    /// Refresh before reconciling any resulting canonical/checkpoint difference.
    pub fn recover_interrupted_save(&self, edition: &Path) -> Result<()> {
        let (edition, _) = self.resolve_paths(edition)?;
        let _sessions = self.lock()?;
        self.editorial.recover_interrupted_save(&edition)?;
        Ok(())
    }

    /// Recovery is not resume: preserve every branch and return explicit choices.
    pub fn recover_for_open(&self, edition: &Path) -> Result<EditorialOpeningState> {
        let (edition, _) = self.resolve_paths(edition)?;
        let mut sessions = self.lock()?;
        let checkpoints = self.drafts.list_checkpoints(&edition)?;
        self.editorial.recover_interrupted_save(&edition)?;
        for session in sessions.values_mut().filter(|s| s.edition == edition) {
            session.requires_resume = true;
            session.review = None;
        }
        Ok(EditorialOpeningState::ResumeRequired {
            checkpoints,
            after_recovery: true,
        })
    }

    pub fn resume(
        &self,
        edition: &Path,
        checkpoint_id: EditorialToken,
    ) -> Result<EditorialSessionView> {
        let (edition, source) = self.resolve_paths(edition)?;
        let mut sessions = self.lock()?;
        ensure!(
            !self.editorial.recovery_required(&edition)?,
            "Recover the interrupted publication before selecting a checkpoint"
        );
        let checkpoint = self.drafts.resume_checkpoint(&edition, checkpoint_id)?;
        let id = checkpoint.baseline.edition_id;
        if let Some(session) = sessions.get(&id) {
            ensure!(
                session.edition == edition
                    && (session.requires_resume || session.checkpoint.id == checkpoint_id),
                "Another checkpoint is already open; preserve that session before switching branches"
            );
        }
        // Resume is explicit, including after a failed canonical publication. It
        // does not adopt external text or choose an old Refresh review silently.
        sessions.insert(
            id,
            Session {
                requires_reconnect: false,
                source,
                edition,
                checkpoint,
                review: None,
                source_matches_at_last_refresh: None,
                requires_resume: false,
                last_retention: Instant::now(),
            },
        );
        view(&sessions[&id], &self.drafts)
    }

    /// The shared registry, so application wiring reuses this exact instance rather than
    /// constructing a second one that the editor would never observe.
    pub fn generation_locks(&self) -> Arc<ChapterGenerationLocks> {
        self.generation_locks.clone()
    }

    /// The library this session registry is attached to. Auto-run uses it to refuse a request
    /// that names a different library than the one the editor actually owns.
    pub fn library(&self) -> &Path {
        &self.library
    }

    /// Read-only consultation. Never takes the edition lease, never inspects files: a
    /// chapter-local lock must not become an edition-wide one.
    pub fn generating_chapters(&self, id: EditionId) -> Vec<ChapterId> {
        self.generation_locks.generating(id)
    }

    fn ensure_not_generating(&self, id: EditionId, chapter: ChapterId) -> Result<()> {
        ensure!(
            !self.generation_locks.is_generating(id, chapter),
            "This chapter is being generated; wait for it to finish or cancel it before editing"
        );
        Ok(())
    }

    pub fn edit(
        &self,
        id: EditionId,
        expected_revision: EditorialToken,
        chapter: ChapterId,
        text: &str,
    ) -> Result<EditorialSessionView> {
        self.ensure_not_generating(id, chapter)?;
        let mut sessions = self.lock()?;
        let session = current(&mut sessions, id, expected_revision)?;
        let checkpoint = self
            .drafts
            .edit(&session.edition, &session.checkpoint, chapter, text)?;
        session.checkpoint = checkpoint;
        session.review = None;
        view(session, &self.drafts)
    }

    /// One shared-owner operation: checkpoint exact input before trying canonical
    /// save/accept/Refresh. Never silently retry publication or discard the branch.
    pub fn settle(
        &self,
        id: EditionId,
        expected_revision: EditorialToken,
        edit: Option<ChapterEdit>,
        intent: EditorialIntent,
    ) -> Result<EditorialSettlement> {
        let mut sessions = self.lock()?;
        let session = current(&mut sessions, id, expected_revision)?;
        self.settle_session(id, session, edit, intent)
    }

    fn settle_session(
        &self,
        id: EditionId,
        session: &mut Session,
        edit: Option<ChapterEdit>,
        intent: EditorialIntent,
    ) -> Result<EditorialSettlement> {
        if let Some(edit) = &edit {
            self.ensure_not_generating(id, edit.id)?;
        }
        if let Some(edit) = edit {
            session.checkpoint =
                self.drafts
                    .edit(&session.edition, &session.checkpoint, edit.id, &edit.text)?;
            session.review = None;
        }
        let refresh_intent = matches!(&intent, EditorialIntent::Refresh);
        let result = match intent {
            EditorialIntent::Save => self
                .drafts
                .flush(&session.edition, &session.checkpoint)
                .map(|checkpoint| (checkpoint, None)),
            EditorialIntent::Accept(chapter) => self
                .drafts
                .accept(&session.edition, &session.checkpoint, chapter)
                .map(|checkpoint| (checkpoint, None)),
            EditorialIntent::Refresh => self
                .drafts
                .prepare_refresh(&session.edition, &session.checkpoint)
                .and_then(|checkpoint| {
                    session.checkpoint = checkpoint;
                    session.review = None;
                    self.drafts.observe_refresh(
                        &session.source,
                        &session.edition,
                        &session.checkpoint,
                    )
                })
                .map(|result| {
                    session.source_matches_at_last_refresh =
                        Some(result.review.as_ref().is_none_or(|r| !r.source_changed()));
                    (result.checkpoint, result.review)
                }),
            EditorialIntent::RefreshMetadata => self
                .drafts
                .refresh_metadata(&session.source, &session.edition, &session.checkpoint)
                .map(|checkpoint| (checkpoint, None)),
        };
        let operation_error = match result {
            Ok((checkpoint, review)) => {
                session.checkpoint = checkpoint;
                session.review = review;
                None
            }
            Err(error) => Some(format!("{error:#}")),
        };
        if operation_error.is_none()
            && !refresh_intent
            && session.last_retention.elapsed() >= RETENTION_INTERVAL
        {
            match EditorialRetentionManager
                .cleanup_protected(&session.edition, &[session.checkpoint.id])
            {
                Ok(report) if report.deleted_checkpoints > 0 || report.deleted_snapshots > 0 => {
                    tracing::info!(
                        deleted_checkpoints = report.deleted_checkpoints,
                        deleted_snapshots = report.deleted_snapshots,
                        reclaimed_bytes = report.reclaimed_bytes,
                        "Retired dead editorial history after settlement"
                    );
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::warn!(
                        edition = %session.edition.display(),
                        error = %format!("{error:#}"),
                        "Editorial history retention was skipped after settlement"
                    );
                }
            }
            session.last_retention = Instant::now();
        }
        Ok(EditorialSettlement {
            view: view(session, &self.drafts)?,
            operation_error,
        })
    }

    pub fn flush(
        &self,
        id: EditionId,
        expected_revision: EditorialToken,
    ) -> Result<EditorialSessionView> {
        self.settle(id, expected_revision, None, EditorialIntent::Save)?
            .succeeded()
    }

    pub fn refresh(
        &self,
        id: EditionId,
        expected_revision: EditorialToken,
    ) -> Result<EditorialSessionView> {
        self.settle(id, expected_revision, None, EditorialIntent::Refresh)?
            .succeeded()
    }

    pub fn accept(
        &self,
        id: EditionId,
        expected_revision: EditorialToken,
        chapter: ChapterId,
    ) -> Result<EditorialSessionView> {
        self.settle(
            id,
            expected_revision,
            None,
            EditorialIntent::Accept(chapter),
        )?
        .succeeded()
    }

    pub fn resolve(
        &self,
        id: EditionId,
        expected_revision: EditorialToken,
        review_id: EditorialToken,
        edits: &[ChapterEdit],
    ) -> Result<EditorialSessionView> {
        let mut sessions = self.lock()?;
        let session = current(&mut sessions, id, expected_revision)?;
        ensure!(
            session.review.as_ref().is_some_and(|r| r.id == review_id),
            "Refresh review is not active in this editor session"
        );
        session.checkpoint =
            self.drafts
                .resolve(&session.edition, &session.checkpoint, review_id, edits)?;
        session.review = None;
        view(session, &self.drafts)
    }

    /// Run one explicit publication transition against the settled baseline while the
    /// session owns navigation. Pending wording and an unresolved Refresh review are
    /// refused rather than silently discarded. The transition owns the durable write; the
    /// session only adopts the resulting checkpoint so later edits start from it.
    pub fn publication_transition(
        &self,
        id: EditionId,
        expected_revision: EditorialToken,
        transition: impl FnOnce(&Path, &EditorialState) -> Result<EditorialWorkspace>,
    ) -> Result<EditorialSessionView> {
        match self.session_transition(
            id,
            expected_revision,
            "before changing publication",
            |edition, state| transition(edition, state).map(SessionTransition::Published),
        )? {
            SessionTransitionResult::Published(view) => Ok(view),
            SessionTransitionResult::Unchanged(()) => {
                anyhow::bail!("A publication transition cannot be unchanged")
            }
        }
    }

    /// Run one source-update transition against the settled baseline. The transition may
    /// write working text (apply), record a resolution without prose, or advance coverage;
    /// `Unchanged(T)` carries a typed no-write outcome and leaves the checkpoint untouched.
    /// Pending wording and an unresolved Refresh review are refused for the same reason as
    /// publication.
    pub fn source_update_transition<T>(
        &self,
        id: EditionId,
        expected_revision: EditorialToken,
        transition: impl FnOnce(&Path, &EditorialState) -> Result<SessionTransition<T>>,
    ) -> Result<SessionTransitionResult<T>> {
        self.session_transition(
            id,
            expected_revision,
            "before reviewing source updates",
            transition,
        )
    }

    fn session_transition<T>(
        &self,
        id: EditionId,
        expected_revision: EditorialToken,
        refusal: &str,
        transition: impl FnOnce(&Path, &EditorialState) -> Result<SessionTransition<T>>,
    ) -> Result<SessionTransitionResult<T>> {
        let mut sessions = self.lock()?;
        let session = current(&mut sessions, id, expected_revision)?;
        ensure!(
            !session.checkpoint.is_dirty(),
            "Save or discard pending wording {refusal}"
        );
        ensure!(
            session.review.is_none(),
            "Resolve the active Refresh review {refusal}"
        );
        let result = match transition(&session.edition, &session.checkpoint.baseline)? {
            SessionTransition::Published(workspace) => {
                session.checkpoint = self.drafts.adopt_published(
                    &session.edition,
                    &session.checkpoint,
                    workspace.state,
                )?;
                SessionTransitionResult::Published(view(session, &self.drafts)?)
            }
            SessionTransition::Unchanged(outcome) => SessionTransitionResult::Unchanged(outcome),
        };
        session.review = None;
        Ok(result)
    }

    /// Inspect only the active, explicitly refreshed source observation. Does not
    /// change navigation, local wording, source coverage, or acceptance history.
    pub fn review_source_structure(
        &self,
        id: EditionId,
        expected_revision: EditorialToken,
        review_id: EditorialToken,
    ) -> Result<SourceStructurePreview> {
        let mut sessions = self.lock()?;
        let session = current(&mut sessions, id, expected_revision)?;
        ensure_active_review(session, review_id)?;
        self.structures
            .preview(&session.edition, &session.checkpoint, review_id)
    }

    pub fn plan_source_structure(
        &self,
        id: EditionId,
        expected_revision: EditorialToken,
        review_id: EditorialToken,
        assignments: &[SourceSectionAssignment],
    ) -> Result<SourceStructurePlan> {
        let mut sessions = self.lock()?;
        let session = current(&mut sessions, id, expected_revision)?;
        ensure_active_review(session, review_id)?;
        self.structures.plan(
            &session.edition,
            &session.checkpoint,
            review_id,
            assignments,
        )
    }

    pub fn adopt_source_structure(
        &self,
        id: EditionId,
        expected_revision: EditorialToken,
        review_id: EditorialToken,
        assignments: &[SourceSectionAssignment],
    ) -> Result<EditorialSessionView> {
        let mut sessions = self.lock()?;
        let session = current(&mut sessions, id, expected_revision)?;
        ensure_active_review(session, review_id)?;
        session.checkpoint = self.structures.adopt(
            &session.edition,
            &session.checkpoint,
            review_id,
            assignments,
        )?;
        session.review = None;
        // Observed ordering is not a new source-coverage claim. Preserve the
        // freshness fact captured by the last explicit Refresh.
        view(session, &self.drafts)
    }

    /// Legacy library replacement is safe only before any editor is attached.
    /// Even a clean checkpoint may have widget-local input. Retire under the same
    /// mutex as open/reservation so stale AppState Arcs cannot attach work later.
    /// Explicit settled switching/reconnection is a separate workflow.
    pub fn retire_if_unowned(&self) -> Result<()> {
        let sessions = self.lock()?;
        ensure!(
            sessions.is_empty(),
            "Use explicit settled library switching while translation editors are open. Your current library and input are preserved."
        );
        self.retired.store(true, Ordering::Release);
        Ok(())
    }

    fn lock(&self) -> Result<MutexGuard<'_, HashMap<EditionId, Session>>> {
        let sessions = self.sessions.lock().map_err(|_| {
            anyhow::anyhow!(
                "Editorial session ownership is unavailable; durable checkpoints remain on disk"
            )
        })?;
        ensure!(
            !self.retired.load(Ordering::Acquire),
            "This library owner is retired; reconnect explicitly before editing"
        );
        ensure!(
            !self.suspended.load(Ordering::Acquire),
            "This library owner is detached; switch back and reconnect explicitly before editing"
        );
        ensure!(
            !self.settlement_busy.load(Ordering::Acquire),
            "An editorial settlement operation owns this library; wait for it to finish"
        );
        Ok(sessions)
    }

    fn resolve_paths(&self, edition: &Path) -> Result<(PathBuf, PathBuf)> {
        crate::edition_lineage::resolve_edition_source(&self.library, edition)
    }
}

fn current(
    sessions: &mut HashMap<EditionId, Session>,
    id: EditionId,
    expected_revision: EditorialToken,
) -> Result<&mut Session> {
    let session = sessions
        .get_mut(&id)
        .context("Edition editor is not open")?;
    ensure!(
        !session.requires_reconnect,
        "Reconnect this editor explicitly before continuing"
    );
    ensure!(
        !session.requires_resume,
        "Select a checkpoint explicitly after publication recovery"
    );
    ensure!(
        session.checkpoint.revision == expected_revision,
        "Editor action is stale; pending work was not replaced"
    );
    Ok(session)
}

fn view(session: &Session, drafts: &EditorialDraftManager) -> Result<EditorialSessionView> {
    Ok(EditorialSessionView {
        requires_reconnect: session.requires_reconnect,
        checkpoint: session.checkpoint.clone(),
        chapters: drafts.texts(&session.edition, &session.checkpoint)?,
        metadata: drafts.metadata_text(&session.edition, &session.checkpoint)?,
        review: session.review.clone(),
        saved: drafts.captured_workspace(&session.edition, &session.checkpoint.baseline)?,
        review_saved: session
            .review
            .as_ref()
            .map(|review| drafts.captured_workspace(&session.edition, &review.observed))
            .transpose()?,
        review_texts: session
            .review
            .as_ref()
            .map(|review| drafts.review_texts(&session.edition, review))
            .transpose()?,
        source_matches_at_last_refresh: session.source_matches_at_last_refresh,
    })
}

fn ensure_active_review(session: &Session, review_id: EditorialToken) -> Result<()> {
    ensure!(
        session
            .review
            .as_ref()
            .is_some_and(|review| review.id == review_id),
        "Refresh review is not active in this editor session"
    );
    Ok(())
}
