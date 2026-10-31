//! Machine-local exclusive session ownership across settlement and asynchronous Git.
//! No disk lease is held across network I/O; external edits remain explicit evidence.
use super::*;
use crate::editorial_git::EditorGitInput;
use std::collections::HashSet;

pub(crate) struct EditorialGitLease<'a> {
    owner: &'a EditorialSessions,
}

impl EditorialSessions {
    pub(crate) fn reserve_git(
        &self,
        workspace: &Path,
        inputs: &[EditorGitInput],
    ) -> Result<EditorialGitLease<'_>> {
        ensure!(
            workspace.canonicalize()? == self.library.canonicalize()?,
            "Git workspace is not the editor's active library"
        );
        let sessions = self.lock()?;
        let mut ids = HashSet::new();
        for input in inputs {
            ensure!(
                ids.insert(input.edition_id),
                "Duplicate edition input in Git settlement"
            );
            let session = sessions
                .get(&input.edition_id)
                .context("Edition editor is not open in this library")?;
            ensure!(
                session.checkpoint.revision == input.expected_revision,
                "Editor revision changed before Git settlement"
            );
            ensure!(
                !session.requires_resume,
                "Explicit checkpoint reselection is required before Git settlement"
            );
        }
        for (id, session) in sessions.iter() {
            ensure!(
                !session.requires_resume,
                "Explicit checkpoint reselection is required before Git settlement"
            );
            ensure!(
                ids.contains(id),
                "Owned editor is missing from Git settlement; reconnect it explicitly"
            );
        }
        // The session mutex makes reservation atomic with every ordinary operation's
        // busy check. No standard mutex guard survives an await.
        self.git_busy.store(true, Ordering::Release);
        Ok(EditorialGitLease { owner: self })
    }
}

impl EditorialGitLease<'_> {
    pub(crate) fn settle(&self, input: EditorGitInput) -> Result<EditorialSettlement> {
        let mut sessions = self
            .owner
            .sessions
            .lock()
            .map_err(|_| anyhow::anyhow!("Editorial session ownership is unavailable"))?;
        let session = current(&mut sessions, input.edition_id, input.expected_revision)?;
        self.owner.settle_session(
            session,
            input.edit.map(|edit| ChapterEdit {
                id: edit.id,
                text: edit.text,
            }),
            EditorialIntent::Save,
        )
    }
}

impl Drop for EditorialGitLease<'_> {
    fn drop(&mut self) {
        self.owner.git_busy.store(false, Ordering::Release);
    }
}
