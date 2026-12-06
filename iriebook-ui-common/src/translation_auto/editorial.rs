//! The one bridge from assembled generation output to editorial save and acceptance.

use crate::{edition_lineage::edition_folder, editorial_sessions::EditorialIntent};
use anyhow::{Context, Result, bail, ensure};
use iriebook::{
    utilities::editorial::AcceptanceState, utilities::editorial_drafts::ChapterEdit,
    utilities::translation_chapters::ChapterId,
};

use super::service::{ApplyOutcome, TranslationAutoService, metadata_is_untranslated, normalize};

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
        let metadata = view
            .saved
            .state
            .metadata
            .as_ref()
            .filter(|record| record.id == id);
        let is_metadata = metadata.is_some();
        let (acceptance, heading, working) = if let Some(record) = metadata {
            let text = view
                .saved
                .metadata
                .as_ref()
                .context("Metadata text is unavailable")?;
            (
                record.acceptance_state(),
                Some("Metadata".to_owned()),
                text.working.clone(),
            )
        } else {
            let record = view
                .saved
                .state
                .chapters
                .iter()
                .find(|record| record.id == id)
                .context("Chapter does not belong to this edition")?;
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
            (
                record.acceptance_state(),
                record.heading.clone(),
                saved.working.clone(),
            )
        };
        if acceptance == AcceptanceState::Current && !redo_current {
            return Ok(ApplyOutcome::AlreadyCurrent);
        }
        let generated = normalize(text);
        let current = normalize(&working);
        let matches = generated == current;
        // The metadata chapter's working text starts as its source projection. It is not a
        // human draft, so a book-wide run may replace it without the include-existing opt-in.
        let untranslated_metadata = is_metadata
            && view
                .saved
                .metadata
                .as_ref()
                .is_some_and(|saved| metadata_is_untranslated(&saved.source, &working));
        if !matches && !current.is_empty() && !include_existing && !untranslated_metadata {
            let label = heading.unwrap_or_else(|| id.to_string());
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
            let saved_now = if is_metadata {
                settlement
                    .view
                    .saved
                    .metadata
                    .as_ref()
                    .context("The generated metadata draft disappeared after saving")?
                    .working
                    .clone()
            } else {
                settlement
                    .view
                    .saved
                    .chapters
                    .iter()
                    .find(|saved| saved.id == id)
                    .context("The generated draft disappeared after saving")?
                    .working
                    .clone()
            };
            ensure!(
                normalize(&saved_now) == generated,
                "The generated draft was not saved as the chapter text"
            );
        }

        // Metadata acceptance publishes reader-facing files. Even a book-wide run leaves that
        // acceptance to a person; the saved draft is still the run's result.
        if is_metadata {
            return Ok(ApplyOutcome::Applied {
                accepted: false,
                message: Some("Metadata draft saved; review and accept it.".into()),
            });
        }
        if !accept {
            let message = self
                .generation
                .set_knowledge_before(book_path, &id.to_string())
                .err()
                .map(|error| {
                    format!("Draft saved, but the before version was not recorded: {error:#}")
                });
            return Ok(ApplyOutcome::Applied {
                accepted: false,
                message,
            });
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
        Ok(ApplyOutcome::Applied {
            accepted: true,
            message: None,
        })
    }
}
