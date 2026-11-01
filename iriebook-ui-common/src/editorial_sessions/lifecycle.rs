//! Machine-local attachment; never selects/replays a durable branch or refreshes disk.
use super::*;

impl EditorialSessions {
    pub fn inspect_status(&self, id: EditionId) -> Result<EditorialSessionStatus> {
        let sessions = self.lock()?;
        let session = sessions.get(&id).context("Edition editor is not open")?;
        Ok(EditorialSessionStatus {
            view: view(session, &self.drafts)?,
            requires_resume: session.requires_resume,
            recovery_required: self.editorial.recovery_required(&session.edition)?,
        })
    }

    pub fn confirm_status(
        &self,
        id: EditionId,
        checkpoint: EditorialToken,
        revision: EditorialToken,
    ) -> Result<EditorialSessionStatus> {
        let mut sessions = self.lock()?;
        let session = sessions
            .get_mut(&id)
            .context("Edition editor is not open")?;
        ensure!(
            session.checkpoint.id == checkpoint,
            "Owned checkpoint changed; preserve input instead of substituting a branch"
        );
        ensure!(
            session.checkpoint.revision == revision,
            "Editor status changed after inspection; inspect again before confirming"
        );
        ensure!(
            self.drafts
                .resume_checkpoint(&session.edition, checkpoint)?
                .revision
                == revision,
            "Checkpoint changed on disk; preserve input and reconcile explicitly"
        );
        let mut result = EditorialSessionStatus {
            view: view(session, &self.drafts)?,
            requires_resume: session.requires_resume,
            recovery_required: self.editorial.recovery_required(&session.edition)?,
        };
        // Acknowledging observed ownership does not recover publication or clear
        // the explicit checkpoint-continuation gate.
        session.requires_reconnect = false;
        result.view.requires_reconnect = false;
        Ok(result)
    }

    pub fn reconnect(
        &self,
        id: EditionId,
        revision: EditorialToken,
    ) -> Result<EditorialSessionView> {
        let mut sessions = self.lock()?;
        let session = sessions
            .get_mut(&id)
            .context("Edition editor is not open")?;
        ensure!(
            session.checkpoint.revision == revision,
            "Editor action is stale; pending work was not replaced"
        );
        ensure!(
            !session.requires_resume,
            "Explicit checkpoint selection is required after recovery"
        );
        ensure!(
            !self.editorial.recovery_required(&session.edition)?,
            "An interrupted publication needs explicit recovery before reconnecting"
        );
        ensure!(
            self.drafts
                .resume_checkpoint(&session.edition, session.checkpoint.id)?
                .revision
                == revision,
            "Checkpoint changed on disk; preserve input and inspect before continuing"
        );
        let mut result = view(session, &self.drafts)?;
        session.requires_reconnect = false;
        result.requires_reconnect = false;
        Ok(result)
    }

    pub(crate) fn reactivate(&self) -> Result<()> {
        let _sessions = self
            .sessions
            .lock()
            .map_err(|_| anyhow::anyhow!("Editorial ownership is unavailable"))?;
        ensure!(
            !self.retired.load(Ordering::Acquire),
            "Retired library ownership cannot be reactivated"
        );
        ensure!(
            !self.settlement_busy.load(Ordering::Acquire),
            "An editorial operation still owns this library"
        );
        self.suspended.store(false, Ordering::Release);
        Ok(())
    }
}
