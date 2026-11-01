//! Machine-local attachment; never selects/replays a durable branch or refreshes disk.
use super::*;

impl EditorialSessions {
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
