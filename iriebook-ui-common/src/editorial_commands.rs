//! Framework-independent typed editor API. Desktop adapters only obtain the
//! cached sessions and delegate here; no storage schemas are exposed as IPC.

mod presentation;
mod types;
pub use types::*;

use crate::{edition_lineage::edition_folder, editorial_sessions::EditorialSessions};
use anyhow::Result;
use iriebook::utilities::{
    editorial_drafts::{ChapterEdit, EditorialToken},
    source_structure::SourceSectionAssignment,
};

pub fn open(sessions: &EditorialSessions, book_path: &str) -> Result<EditorWorkspace> {
    presentation::workspace(sessions.open(&edition_folder(book_path)?)?)
}

pub fn inspect_open(sessions: &EditorialSessions, book_path: &str) -> Result<EditorOpening> {
    opening(sessions.inspect_open(&edition_folder(book_path)?)?)
}

pub fn reconnect(
    sessions: &EditorialSessions,
    request: EditorReconnectRequest,
) -> Result<EditorWorkspace> {
    presentation::workspace(sessions.reconnect(request.edition_id, request.expected_revision)?)
}

pub fn inspect_status(
    sessions: &EditorialSessions,
    id: iriebook::utilities::translation::EditionId,
) -> Result<EditorSessionStatus> {
    let status = sessions.inspect_status(id)?;
    Ok(EditorSessionStatus {
        workspace: presentation::workspace(status.view)?,
        requires_resume: status.requires_resume,
        recovery_required: status.recovery_required,
    })
}

pub fn confirm_status(
    sessions: &EditorialSessions,
    request: EditorStatusConfirmation,
) -> Result<EditorSessionStatus> {
    let status = sessions.confirm_status(
        request.edition_id,
        request.checkpoint_id,
        request.expected_revision,
    )?;
    Ok(EditorSessionStatus {
        workspace: presentation::workspace(status.view)?,
        requires_resume: status.requires_resume,
        recovery_required: status.recovery_required,
    })
}

pub fn live_recovery(
    sessions: &EditorialSessions,
    request: EditorLiveRequest,
) -> Result<EditorOpening> {
    use crate::editorial_sessions::EditorialRecoveryAction;
    let action = match request.action {
        EditorLiveAction::Inspect => EditorialRecoveryAction::Inspect,
        EditorLiveAction::Recover => EditorialRecoveryAction::Recover,
        EditorLiveAction::Resume { checkpoint_id } => {
            EditorialRecoveryAction::Resume(checkpoint_id)
        }
    };
    opening(sessions.live_recovery(request.edition_id, request.expected_revision, action)?)
}

pub fn recover_open(sessions: &EditorialSessions, book_path: &str) -> Result<EditorOpening> {
    opening(sessions.recover_for_open(&edition_folder(book_path)?)?)
}

fn opening(state: crate::editorial_sessions::EditorialOpeningState) -> Result<EditorOpening> {
    use crate::editorial_sessions::EditorialOpeningState;
    Ok(match state {
        EditorialOpeningState::Opened(view) => EditorOpening::Opened {
            workspace: presentation::workspace(*view)?,
        },
        EditorialOpeningState::ResumeRequired {
            checkpoints,
            after_recovery,
        } => EditorOpening::ResumeRequired {
            checkpoints: checkpoints.iter().map(presentation::checkpoint).collect(),
            after_recovery,
        },
        EditorialOpeningState::RecoveryRequired => EditorOpening::RecoveryRequired,
    })
}

pub fn checkpoints(sessions: &EditorialSessions, book_path: &str) -> Result<Vec<EditorCheckpoint>> {
    Ok(sessions
        .available_checkpoints(&edition_folder(book_path)?)?
        .iter()
        .map(presentation::checkpoint)
        .collect())
}

pub fn resume(
    sessions: &EditorialSessions,
    book_path: &str,
    checkpoint_id: &str,
) -> Result<EditorWorkspace> {
    presentation::workspace(sessions.resume(
        &edition_folder(book_path)?,
        EditorialToken::parse_str(checkpoint_id)?,
    )?)
}

pub fn recover(sessions: &EditorialSessions, book_path: &str) -> Result<()> {
    sessions.recover_interrupted_save(&edition_folder(book_path)?)
}

pub fn apply(sessions: &EditorialSessions, request: EditorRequest) -> Result<EditorWorkspace> {
    let EditorRequest {
        edition_id: id,
        expected_revision: revision,
        action,
    } = request;
    let view = match action {
        EditorAction::Edit { chapter_id, text } => {
            sessions.edit(id, revision, chapter_id, &text)?
        }
        EditorAction::Flush => sessions.flush(id, revision)?,
        EditorAction::Accept { chapter_id } => sessions.accept(id, revision, chapter_id)?,
        EditorAction::Refresh => sessions.refresh(id, revision)?,
        EditorAction::Resolve {
            review_id,
            chapters,
        } => {
            let edits: Vec<_> = chapters
                .into_iter()
                .map(|c| ChapterEdit {
                    id: c.id,
                    text: c.text,
                })
                .collect();
            sessions.resolve(id, revision, review_id, &edits)?
        }
        EditorAction::Adopt {
            review_id,
            assignments,
        } => sessions.adopt_source_structure(
            id,
            revision,
            review_id,
            &assignments.into_iter().map(assignment).collect::<Vec<_>>(),
        )?,
    };
    presentation::workspace(view)
}

pub fn settle(
    sessions: &EditorialSessions,
    request: EditorWriteRequest,
) -> Result<EditorWriteResult> {
    use crate::editorial_sessions::EditorialIntent;
    let intent = match request.intent {
        EditorWriteIntent::Save => EditorialIntent::Save,
        EditorWriteIntent::Accept { chapter_id } => EditorialIntent::Accept(chapter_id),
        EditorWriteIntent::Refresh => EditorialIntent::Refresh,
        EditorWriteIntent::RefreshMetadata => EditorialIntent::RefreshMetadata,
    };
    let result = sessions.settle(
        request.edition_id,
        request.expected_revision,
        request.edit.map(|c| ChapterEdit {
            id: c.id,
            text: c.text,
        }),
        intent,
    )?;
    present_settlement(result)
}

/// Adopt a workspace returned by a non-settle publication transition (for example an
/// explicit retirement) into the same typed editor contract.
pub(crate) fn present_workspace(
    view: crate::editorial_sessions::EditorialSessionView,
) -> Result<EditorWorkspace> {
    presentation::workspace(view)
}

pub(crate) fn present_settlement(
    result: crate::editorial_sessions::EditorialSettlement,
) -> Result<EditorWriteResult> {
    Ok(EditorWriteResult {
        workspace: presentation::workspace(result.view)?,
        operation_error: result.operation_error,
    })
}

pub fn source_preview(
    sessions: &EditorialSessions,
    request: EditorReviewRequest,
) -> Result<EditorSourcePreview> {
    presentation::source_preview(sessions.review_source_structure(
        request.edition_id,
        request.expected_revision,
        request.review_id,
    )?)
}

pub fn metadata_refresh_preview(
    sessions: &EditorialSessions,
    request: MetadataRefreshRequest,
) -> Result<MetadataRefreshPreview> {
    let revision = request.expected_revision;
    let refresh = sessions.metadata_refresh_preview(request.edition_id, revision)?;
    Ok(presentation::metadata_refresh_preview(refresh, revision))
}

pub fn source_plan(
    sessions: &EditorialSessions,
    request: EditorReviewRequest,
    assignments: Vec<EditorAssignment>,
) -> Result<EditorSourcePlan> {
    let plan = sessions.plan_source_structure(
        request.edition_id,
        request.expected_revision,
        request.review_id,
        &assignments.into_iter().map(assignment).collect::<Vec<_>>(),
    )?;
    Ok(EditorSourcePlan {
        review_id: plan.review_id,
        checkpoint_revision: plan.checkpoint_revision,
        active: plan
            .correspondence
            .assignments
            .into_iter()
            .map(|a| {
                Ok(EditorAssignment {
                    section_index: u32::try_from(a.section_index)?,
                    previous: a.previous,
                })
            })
            .collect::<Result<_>>()?,
        retained: plan.correspondence.retained_previous,
    })
}

fn assignment(value: EditorAssignment) -> SourceSectionAssignment {
    SourceSectionAssignment {
        section_index: value.section_index as usize,
        previous: value.previous,
    }
}
