//! The one bridge from assembled generation output to editorial save and acceptance.

use crate::{edition_lineage::edition_folder, editorial_sessions::EditorialIntent};
use anyhow::{Context, Result, bail, ensure};
use iriebook::{
    utilities::editorial::AcceptanceState, utilities::editorial_drafts::ChapterEdit,
    utilities::translation_chapters::ChapterId,
};

use super::service::{ApplyOutcome, TranslationAutoService, normalize};

impl TranslationAutoService {
    pub(super) fn apply_and_accept(
        &self,
        book_path: &str,
        id: ChapterId,
        text: &str,
        include_existing: bool,
        accept: bool,
        redo_current: bool,
    ) -> Result<ApplyOutcome> {
        ensure!(
            !text.trim().is_empty(),
            "An empty translation cannot be accepted"
        );
        let edition = edition_folder(book_path)?;
        let view = self.sessions.open(&edition)?;
        ensure!(
            !view.requires_reconnect,
            "Reconnect the editor before applying a generated draft"
        );
        ensure!(
            view.review.is_none(),
            "Resolve the active Refresh review before applying a generated draft"
        );
        ensure!(
            !view.checkpoint.is_dirty(),
            "The editor has unsaved input; the generated draft was not applied"
        );
        ensure!(
            view.source_matches_at_last_refresh != Some(false),
            "The source changed since the last refresh; the generated draft was not applied"
        );
        ensure!(
            !self
                .sessions
                .generation_locks()
                .is_generating(view.saved.state.edition_id, id),
            "A generation run is active for this chapter; the generated draft was not applied"
        );
        let record = view
            .saved
            .state
            .chapters
            .iter()
            .find(|record| record.id == id)
            .context("Chapter does not belong to this edition")?;
        if record.acceptance_state() == AcceptanceState::Current && !redo_current {
            return Ok(ApplyOutcome::AlreadyCurrent);
        }
        let saved = view
            .saved
            .chapters
            .iter()
            .find(|saved| saved.id == id)
            .context("Chapter text is unavailable")?;
        ensure!(
            !saved.observed_source_differs,
            "The chapter source has an unresolved observation; the generated draft was not applied"
        );
        let generated = normalize(text);
        let current = normalize(&saved.working);
        let matches = generated == current;
        if !matches && !current.is_empty() && !include_existing {
            let label = record.heading.clone().unwrap_or_else(|| id.to_string());
            bail!(
                "Chapter '{label}' contains text that was not produced by this attempt; \
                 refusing to overwrite it"
            );
        }

        let edition_id = view.saved.state.edition_id;
        let mut expected = view.checkpoint.revision;
        if !matches {
            let settlement = self.sessions.settle(
                edition_id,
                expected,
                Some(ChapterEdit {
                    id,
                    text: text.to_owned(),
                }),
                EditorialIntent::Save,
            )?;
            if let Some(error) = settlement.operation_error {
                bail!("Saving the generated draft failed: {error}");
            }
            expected = settlement.view.checkpoint.revision;
            let saved_now = settlement
                .view
                .saved
                .chapters
                .iter()
                .find(|saved| saved.id == id)
                .context("The generated draft disappeared after saving")?;
            ensure!(
                normalize(&saved_now.working) == generated,
                "The generated draft was not saved as the chapter text"
            );
        }

        if !accept {
            return Ok(ApplyOutcome::Applied);
        }
        let settlement =
            self.sessions
                .settle(edition_id, expected, None, EditorialIntent::Accept(id))?;
        if let Some(error) = settlement.operation_error {
            bail!("Accepting the generated draft failed: {error}");
        }
        let record = settlement
            .view
            .saved
            .state
            .chapters
            .iter()
            .find(|record| record.id == id)
            .context("The chapter disappeared after acceptance")?;
        ensure!(
            record.acceptance_state() == AcceptanceState::Current,
            "The chapter did not become current after acceptance"
        );
        Ok(ApplyOutcome::Applied)
    }
}
