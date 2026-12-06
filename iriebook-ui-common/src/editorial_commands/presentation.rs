use super::types::*;
use crate::editorial_sessions::EditorialSessionView;
use anyhow::{Context, Result};
use iriebook::utilities::{
    editorial::SnapshotId,
    editorial_drafts::DraftCheckpoint,
    source_structure::SourceStructurePreview,
    translation_metadata::{MetadataRefresh, MetadataRefreshAction},
};

pub(super) fn checkpoint(value: &DraftCheckpoint) -> EditorCheckpoint {
    EditorCheckpoint {
        id: value.id,
        revision: value.revision,
        edition_id: value.baseline.edition_id,
        dirty: value.is_dirty(),
    }
}

pub(super) fn workspace(view: EditorialSessionView) -> Result<EditorWorkspace> {
    let baseline = &view.checkpoint.baseline;
    let descriptors = baseline.source_descriptors();
    let metadata = match (
        baseline.metadata.as_ref(),
        view.saved.metadata.as_ref(),
        view.metadata.as_ref(),
    ) {
        (Some(record), Some(saved), Some(edit)) => {
            let hash = SnapshotId::for_text(&edit.text);
            let last = record.acceptances.last();
            Some(EditorChapter {
                id: record.id,
                kind: EditorSectionKind::Metadata,
                heading: None,
                source: saved.source.clone(),
                text: edit.text.clone(),
                saved_text: saved.working.clone(),
                saved: hash == record.working,
                accepted: last.is_some_and(|a| a.translation == hash),
                edited_since_acceptance: last.is_some_and(|a| a.translation != hash),
                retained: false,
                retired: false,
                observed_source_differs: false,
                acceptances: record
                    .acceptances
                    .iter()
                    .map(|a| EditorAcceptance {
                        id: a.acceptance_id,
                        accepted_at: a.accepted_at.to_rfc3339(),
                        source_manuscript: a.source_manuscript.as_str().into(),
                        source: a.source.as_str().into(),
                        translation: a.translation.as_str().into(),
                    })
                    .collect(),
            })
        }
        _ => None,
    };
    let chapters: Vec<EditorChapter> = view
        .chapters
        .into_iter()
        .map(|edit| {
            let saved = view
                .saved
                .chapters
                .iter()
                .find(|c| c.id == edit.id)
                .context("Saved chapter presentation missing")?;
            let record = baseline
                .chapters
                .iter()
                .find(|c| c.id == edit.id)
                .context("Chapter evidence missing")?;
            let descriptor = descriptors
                .iter()
                .find(|d| d.id == edit.id)
                .context("Source descriptor missing")?;
            let hash = SnapshotId::for_text(&edit.text);
            let last = record.acceptances.last();
            Ok(EditorChapter {
                id: edit.id,
                kind: kind(descriptor.kind),
                heading: descriptor.heading.clone(),
                source: saved.source.clone(),
                text: edit.text,
                saved_text: saved.working.clone(),
                saved: hash == record.working,
                accepted: last.is_some_and(|a| a.translation == hash),
                edited_since_acceptance: last.is_some_and(|a| a.translation != hash),
                retained: saved.retained,
                retired: saved.retired,
                observed_source_differs: saved.observed_source_differs,
                acceptances: record
                    .acceptances
                    .iter()
                    .map(|a| EditorAcceptance {
                        id: a.acceptance_id,
                        accepted_at: a.accepted_at.to_rfc3339(),
                        source_manuscript: a.source_manuscript.as_str().into(),
                        source: a.source.as_str().into(),
                        translation: a.translation.as_str().into(),
                    })
                    .collect(),
            })
        })
        .collect::<Result<_>>()?;
    let review = view
        .review
        .map(|r| {
            let (external_source, external_translation) = view
                .review_texts
                .context("Refresh text presentation missing")?;
            let observed = view
                .review_saved
                .context("Observed saved presentation missing")?;
            let descriptors = r.observed.source_descriptors();
            let observed_chapters = observed
                .chapters
                .into_iter()
                .map(|chapter| {
                    let descriptor = descriptors
                        .iter()
                        .find(|d| d.id == chapter.id)
                        .context("Observed source descriptor missing")?;
                    Ok(EditorReviewChapter {
                        id: chapter.id,
                        heading: descriptor.heading.clone(),
                        kind: kind(descriptor.kind),
                        source: chapter.source,
                        saved_text: chapter.working,
                    })
                })
                .collect::<Result<_>>()?;
            Ok::<_, anyhow::Error>(EditorReview {
                id: r.id,
                source_changed: r.source_changed(),
                translation_changed: r.external_manuscript != r.checkpoint.baseline.manuscript,
                saved_state_changed: r.observed != r.checkpoint.baseline,
                observed_revision: r.observed.revision,
                observed_chapters,
                external_source,
                external_translation,
            })
        })
        .transpose()?;
    Ok(EditorWorkspace {
        requires_reconnect: view.requires_reconnect,
        edition_id: baseline.edition_id,
        checkpoint_id: view.checkpoint.id,
        revision: view.checkpoint.revision,
        saved_revision: baseline.revision,
        dirty: view.checkpoint.is_dirty(),
        source_matches_at_last_refresh: view.source_matches_at_last_refresh,
        chapters: metadata.into_iter().chain(chapters).collect(),
        review,
    })
}

pub(super) fn metadata_refresh_preview(
    refresh: MetadataRefresh,
    revision: iriebook::utilities::editorial_drafts::EditorialToken,
) -> MetadataRefreshPreview {
    MetadataRefreshPreview {
        revision,
        fields: refresh
            .fields
            .into_iter()
            .map(|field| MetadataRefreshFieldView {
                label: field.key.label(),
                action: match field.action {
                    MetadataRefreshAction::Added => "added",
                    MetadataRefreshAction::Changed => "changed",
                    MetadataRefreshAction::Removed => "removed",
                }
                .into(),
                old_source: field.old_source,
                new_source: field.new_source,
                translation_kept: field.translation_kept,
            })
            .collect(),
    }
}

pub(super) fn source_preview(preview: SourceStructurePreview) -> Result<EditorSourcePreview> {
    let sections = preview
        .alignment
        .sections
        .iter()
        .enumerate()
        .map(|(index, section)| {
            Ok(EditorSourceSection {
                index: u32::try_from(index)?,
                kind: kind(section.kind),
                heading: section.heading.clone(),
                text: preview
                    .source
                    .get(section.range.clone())
                    .context("Source section range is invalid")?
                    .into(),
                matched_previous: preview
                    .alignment
                    .matches
                    .iter()
                    .find(|m| m.section_index == index)
                    .map(|m| m.id),
                uncertain: preview.alignment.unresolved_sections.contains(&index),
                new_section: preview.alignment.new_sections.contains(&index),
            })
        })
        .collect::<Result<_>>()?;
    Ok(EditorSourcePreview {
        review_id: preview.review_id,
        checkpoint_revision: preview.checkpoint_revision,
        sections,
        previous: preview
            .previous
            .into_iter()
            .map(|p| EditorSourceEvidence {
                id: p.chapter.id,
                source: p.source,
                saved: p.saved,
                pending: p.pending,
            })
            .collect(),
        unresolved_previous: preview.alignment.unresolved_previous,
    })
}

fn kind(value: iriebook::utilities::translation_chapters::SectionKind) -> EditorSectionKind {
    use iriebook::utilities::translation_chapters::SectionKind;
    match value {
        SectionKind::Opening => EditorSectionKind::Opening,
        SectionKind::Chapter => EditorSectionKind::Chapter,
        SectionKind::WholeManuscript => EditorSectionKind::WholeManuscript,
    }
}
