//! Chapter source-coverage projection.
//!
//! The engine derives covered/observed text and the unresolved set. It does not compute
//! the diff itself: the manager supplies it, and the engine verifies every change span
//! against the exact snapshots before trusting the set.

use crate::engines::traits::SourceCoverageEngine;
use crate::utilities::{
    editorial::{EditorialChapter, SnapshotContents},
    source_coverage::{ChapterSourceCoverage, SourceChangeCoverage, SourceCoverageStatus},
    source_evolution::SourceChangeSet,
    source_structure::ObservedSourceChapter,
};
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;

/// Project one chapter's source coverage from immutable evidence and its explicit ledger.
pub fn project(
    chapter: &EditorialChapter,
    observed: Option<&ObservedSourceChapter>,
    retained: bool,
    change_set: Option<&SourceChangeSet>,
    contents: &SnapshotContents,
) -> Result<ChapterSourceCoverage> {
    let covered_source = chapter.covered_source().clone();
    let covered_text = contents
        .get(&covered_source)
        .context("Covered source text is missing")?;
    let observed_source = observed.map(|descriptor| descriptor.source.clone());
    let observed_text = observed
        .map(|descriptor| {
            contents
                .get(&descriptor.source)
                .context("Observed source text is missing")
        })
        .transpose()?;
    match (observed_text, change_set) {
        (None, None) => {}
        (None, Some(_)) => {
            anyhow::bail!("A chapter without an observed source cannot carry a change set")
        }
        (Some(_), None) => {
            anyhow::bail!("An observed chapter requires the complete source-change set")
        }
        (Some(observed_text), Some(change_set)) => {
            for change in &change_set.changes {
                let old = covered_text
                    .get(change.old.start..change.old.end)
                    .context("A source change's old span is outside the covered source")?;
                ensure!(
                    old == change.old.text,
                    "A source change's old span does not match the covered source"
                );
                let new = observed_text
                    .get(change.new.start..change.new.end)
                    .context("A source change's new span is outside the observed source")?;
                ensure!(
                    new == change.new.text,
                    "A source change's new span does not match the observed source"
                );
            }
        }
    }

    let resolutions: HashMap<_, _> = chapter
        .source_resolutions
        .iter()
        .map(|resolution| (resolution.change().clone(), resolution.kind()))
        .collect();
    let changes: Vec<_> = change_set
        .map(|change_set| {
            change_set
                .changes
                .iter()
                .map(|change| SourceChangeCoverage {
                    change: change.clone(),
                    resolution: resolutions.get(&change.id).copied(),
                })
                .collect()
        })
        .unwrap_or_default();
    let status = match &observed_source {
        None => SourceCoverageStatus::Unknown,
        Some(observed_source)
            if *observed_source == covered_source
                && changes.iter().all(SourceChangeCoverage::is_resolved) =>
        {
            SourceCoverageStatus::Current
        }
        Some(_) => {
            // Resolving every change does not advance coverage. The chapter must also be
            // accepted against the observed source, which moves the covered source forward.
            SourceCoverageStatus::Stale
        }
    };

    Ok(ChapterSourceCoverage {
        chapter: chapter.id,
        covered_source,
        observed_source,
        status,
        retained,
        retired: chapter.retired,
        changes,
    })
}

pub struct SourceCoverages;

impl SourceCoverageEngine for SourceCoverages {
    fn project_chapter(
        &self,
        chapter: &EditorialChapter,
        observed: Option<&ObservedSourceChapter>,
        retained: bool,
        change_set: Option<&SourceChangeSet>,
        contents: &SnapshotContents,
    ) -> Result<ChapterSourceCoverage> {
        project(chapter, observed, retained, change_set, contents)
    }
}
