//! Explicit live publication recovery without replacing the owned editor branch.
use super::*;

impl EditorialSessions {
    pub fn live_recovery(
        &self,
        id: EditionId,
        revision: EditorialToken,
        action: EditorialRecoveryAction,
    ) -> Result<EditorialOpeningState> {
        let mut sessions = self.lock()?;
        let session = sessions
            .get_mut(&id)
            .context("Edition editor is not open")?;
        ensure!(
            !session.requires_reconnect,
            "Reconnect this editor explicitly before recovery"
        );
        ensure!(
            session.checkpoint.revision == revision,
            "Editor action is stale; pending work was not replaced"
        );
        match action {
            EditorialRecoveryAction::Inspect => {
                if self.editorial.recovery_required(&session.edition)? {
                    return Ok(EditorialOpeningState::RecoveryRequired);
                }
            }
            EditorialRecoveryAction::Recover => {
                // Fence even an unsuccessful/uncertain recovery. No ordinary operation
                // may continue until explicit continuation of the owned checkpoint.
                session.requires_resume = true;
                session.review = None;
                self.editorial.recover_interrupted_save(&session.edition)?;
            }
            EditorialRecoveryAction::Resume(checkpoint_id) => {
                ensure!(
                    session.requires_resume,
                    "No live recovery continuation is pending"
                );
                ensure!(
                    checkpoint_id == session.checkpoint.id,
                    "Live recovery must continue the owned checkpoint; other branches are preserved, not substituted for transient input"
                );
                ensure!(
                    !self.editorial.recovery_required(&session.edition)?,
                    "Recover the interrupted publication before selecting a checkpoint"
                );
                let checkpoint = self
                    .drafts
                    .resume_checkpoint(&session.edition, checkpoint_id)?;
                ensure!(
                    checkpoint.revision == revision,
                    "Checkpoint changed on disk; preserve input and reconcile explicitly"
                );
                // Validate the captured view before dropping the gate. No baseline
                // adoption, source observation, branch replay or acceptance occurs.
                let result = view(session, &self.drafts)?;
                session.requires_resume = false;
                return Ok(EditorialOpeningState::Opened(Box::new(result)));
            }
        }
        if session.requires_resume {
            return Ok(EditorialOpeningState::ResumeRequired {
                checkpoints: self.drafts.list_checkpoints(&session.edition)?,
                after_recovery: true,
            });
        }
        Ok(EditorialOpeningState::Opened(Box::new(view(
            session,
            &self.drafts,
        )?)))
    }
}
