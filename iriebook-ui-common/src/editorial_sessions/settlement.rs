//! Machine-local exclusive session ownership across settlement and its continuation.
//! No disk lease is held across network I/O; external edits remain explicit evidence.
use super::*;
use crate::editorial_git::EditorGitInput;
use std::collections::HashSet;

pub(crate) struct EditorialSettlementLease<'a> {
    owner: &'a EditorialSessions,
}

impl EditorialSessions {
    pub(crate) fn reserve_settlement(
        &self,
        workspace: &Path,
        inputs: &[EditorGitInput],
    ) -> Result<EditorialSettlementLease<'_>> {
        ensure!(
            workspace.canonicalize()? == self.library.canonicalize()?,
            "Requested workspace is not the editor's active library"
        );
        let sessions = self.lock()?;
        let mut ids = HashSet::new();
        for input in inputs {
            ensure!(
                ids.insert(input.edition_id),
                "Duplicate edition input in editorial settlement"
            );
            let session = sessions
                .get(&input.edition_id)
                .context("Edition editor is not open in this library")?;
            ensure!(
                session.checkpoint.revision == input.expected_revision,
                "Editor revision changed before settlement"
            );
            ensure!(
                !session.requires_resume,
                "Explicit checkpoint reselection is required before settlement"
            );
            ensure!(
                !session.requires_reconnect,
                "Reconnect this editor explicitly before settlement"
            );
        }
        for (id, session) in sessions.iter() {
            ensure!(
                !session.requires_resume,
                "Explicit checkpoint reselection is required before settlement"
            );
            ensure!(
                ids.contains(id),
                "Owned editor is missing from settlement; reconnect it explicitly"
            );
        }
        // The session mutex makes reservation atomic with every ordinary operation's
        // busy check. No standard mutex guard survives an await.
        self.settlement_busy.store(true, Ordering::Release);
        Ok(EditorialSettlementLease { owner: self })
    }
}

impl EditorialSettlementLease<'_> {
    pub(crate) fn suspend(&self) -> Result<()> {
        // Reservation excludes ordinary session mutation until Drop; lifecycle
        // changes are serialized by EditorialLibraries's owner lock.
        self.set_attachment(true)
    }

    pub(crate) fn restore_attachment(&self) -> Result<()> {
        self.set_attachment(false)
    }

    fn set_attachment(&self, detached: bool) -> Result<()> {
        let mut sessions = self
            .owner
            .sessions
            .lock()
            .map_err(|_| anyhow::anyhow!("Editorial ownership is unavailable"))?;
        for session in sessions.values_mut() {
            session.requires_reconnect = detached;
        }
        self.owner.suspended.store(detached, Ordering::Release);
        Ok(())
    }

    pub(crate) fn settle_all(
        &self,
        inputs: Vec<EditorGitInput>,
    ) -> (Vec<crate::editorial_git::EditorGitOutcome>, bool) {
        use crate::{editorial_commands::present_settlement, editorial_git::EditorGitOutcome};
        let mut outcomes = Vec::new();
        let mut failed = false;
        for input in inputs {
            let edition_id = input.edition_id;
            let (settlement, error) = match self.settle(input).and_then(present_settlement) {
                Ok(result) => {
                    failed |= result.operation_error.is_some();
                    (Some(result), None)
                }
                Err(error) => {
                    failed = true;
                    (None, Some(format!("{error:#}")))
                }
            };
            outcomes.push(EditorGitOutcome {
                edition_id,
                settlement,
                error,
            });
        }
        (outcomes, failed)
    }

    pub(crate) fn settle(&self, input: EditorGitInput) -> Result<EditorialSettlement> {
        let mut sessions = self
            .owner
            .sessions
            .lock()
            .map_err(|_| anyhow::anyhow!("Editorial session ownership is unavailable"))?;
        let session = current(&mut sessions, input.edition_id, input.expected_revision)?;
        self.owner.settle_session(
            input.edition_id,
            session,
            input.edit.map(|edit| ChapterEdit {
                id: edit.id,
                text: edit.text,
            }),
            EditorialIntent::Save,
        )
    }
}

impl Drop for EditorialSettlementLease<'_> {
    fn drop(&mut self) {
        self.owner.settlement_busy.store(false, Ordering::Release);
    }
}
