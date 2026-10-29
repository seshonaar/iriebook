//! Durable manual chapter editing and whole-chapter acceptance. No AI or Git
//! commit is implicit. External changes block writes pending explicit Refresh.

use crate::{
    engines::translation::chapters::detect_sections,
    resource_access::{editorial_store::EditorialStore, translation_store::TranslationStore},
    utilities::{
        editorial::{
            ChapterAcceptance, EditorialChapter, EditorialChapterText, EditorialState,
            EditorialWorkspace, Snapshot,
        },
        translation::TRANSLATION_FORMAT_VERSION,
        translation_chapters::ChapterId,
    },
};
use anyhow::{Context, Result, ensure};
use chrono::Utc;
use std::path::Path;
use uuid::Uuid;

pub struct EditorialManager;

impl EditorialManager {
    pub fn initialize(source: &Path, edition: &Path) -> Result<EditorialWorkspace> {
        let text = EditorialStore::initial_source(source, edition)?;
        if let Some(state) = EditorialStore::load(edition)? {
            return workspace(edition, state);
        }
        let manifest =
            TranslationStore::load_edition(edition)?.context("Edition manifest missing")?;
        let sections = detect_sections(&text)?;
        let source_snapshot = Snapshot::new(text.clone());
        let empty = Snapshot::new(String::new());
        let mut snapshots = vec![source_snapshot.clone(), empty.clone()];
        let chapters = sections
            .into_iter()
            .map(|section| {
                let source = Snapshot::new(text[section.range].to_owned());
                let chapter = EditorialChapter {
                    id: ChapterId::new(),
                    kind: section.kind,
                    heading: section.heading,
                    source: source.id.clone(),
                    working: empty.id.clone(),
                    acceptances: Vec::new(),
                };
                snapshots.push(source);
                chapter
            })
            .collect();
        let state = EditorialState {
            format_version: TRANSLATION_FORMAT_VERSION,
            edition_id: manifest.edition_id,
            source_id: manifest.source_id,
            revision: Uuid::new_v4(),
            source: source_snapshot.id,
            manuscript: empty.id,
            chapters,
        };
        EditorialStore::commit(edition, None, &state, &snapshots)?;
        workspace(edition, state)
    }

    pub fn open(edition: &Path) -> Result<EditorialWorkspace> {
        let state = EditorialStore::load(edition)?
            .context("Editorial workspace has not been initialized")?;
        workspace(edition, state)
    }

    pub fn save_chapter(
        edition: &Path,
        expected: &EditorialState,
        id: ChapterId,
        text: &str,
    ) -> Result<EditorialWorkspace> {
        let mut updated = expected.clone();
        let chapter = updated
            .chapters
            .iter_mut()
            .find(|c| c.id == id)
            .context("Chapter does not belong to this edition")?;
        let snapshot = Snapshot::new(text.to_owned());
        chapter.working = snapshot.id.clone();
        let mut manuscript = String::new();
        for chapter in &updated.chapters {
            if chapter.id == id {
                manuscript.push_str(text);
            } else {
                manuscript.push_str(&EditorialStore::read_snapshot(edition, &chapter.working)?);
            }
        }
        let manuscript = Snapshot::new(manuscript);
        updated.manuscript = manuscript.id.clone();
        updated.revision = Uuid::new_v4();
        EditorialStore::commit(edition, Some(expected), &updated, &[snapshot, manuscript])?;
        workspace(edition, updated)
    }

    pub fn accept_chapter(
        edition: &Path,
        expected: &EditorialState,
        id: ChapterId,
    ) -> Result<EditorialWorkspace> {
        let mut updated = expected.clone();
        let chapter = updated
            .chapters
            .iter_mut()
            .find(|c| c.id == id)
            .context("Chapter does not belong to this edition")?;
        let text = EditorialStore::read_snapshot(edition, &chapter.working)?;
        ensure!(
            !text.trim().is_empty(),
            "An untranslated empty chapter cannot be accepted"
        );
        detect_sections(&text)?;
        chapter.acceptances.push(ChapterAcceptance {
            acceptance_id: Uuid::new_v4(),
            accepted_at: Utc::now(),
            source_manuscript: updated.source.clone(),
            source: chapter.source.clone(),
            translation: chapter.working.clone(),
        });
        updated.revision = Uuid::new_v4();
        EditorialStore::commit(edition, Some(expected), &updated, &[])?;
        workspace(edition, updated)
    }

    pub fn recover_interrupted_save(edition: &Path) -> Result<EditorialWorkspace> {
        let state = EditorialStore::finish_prepared(edition)?;
        workspace(edition, state)
    }
}

fn workspace(edition: &Path, state: EditorialState) -> Result<EditorialWorkspace> {
    let chapters = state
        .chapters
        .iter()
        .map(|chapter| {
            Ok(EditorialChapterText {
                id: chapter.id,
                source: EditorialStore::read_snapshot(edition, &chapter.source)?,
                working: EditorialStore::read_snapshot(edition, &chapter.working)?,
                edited_since_acceptance: chapter
                    .acceptances
                    .last()
                    .is_some_and(|a| a.translation != chapter.working),
            })
        })
        .collect::<Result<_>>()?;
    Ok(EditorialWorkspace { state, chapters })
}
