//! Read-only source-coverage projection.
//!
//! The manager composes the deterministic diff and the coverage policy. It never writes
//! editorial state, takes a writer lease, or advances coverage; it is a view over the
//! last explicit observation and the chapter resolution ledger.

use crate::{
    engines::traits::{SourceCoverageEngine, SourceEvolutionEngine},
    managers::editorial_manager::EditorialManager,
    utilities::{
        editorial::{EditorialState, SnapshotContents},
        source_coverage::SourceCoverageReport,
    },
};
use anyhow::{Context, Result};
use std::{path::Path, sync::Arc};

pub struct SourceCoverageManager {
    editorial: Arc<EditorialManager>,
    changes: Arc<dyn SourceEvolutionEngine>,
    coverage: Arc<dyn SourceCoverageEngine>,
}

impl Default for SourceCoverageManager {
    fn default() -> Self {
        use crate::engines::translation::contracts::{SourceChanges, SourceCoverages};
        Self::new(
            Arc::new(EditorialManager::default()),
            Arc::new(SourceChanges),
            Arc::new(SourceCoverages),
        )
    }
}

impl SourceCoverageManager {
    pub fn new(
        editorial: Arc<EditorialManager>,
        changes: Arc<dyn SourceEvolutionEngine>,
        coverage: Arc<dyn SourceCoverageEngine>,
    ) -> Self {
        Self {
            editorial,
            changes,
            coverage,
        }
    }

    /// Project every chapter from the last explicit observation. Reads without taking
    /// the edition writer lease; state and snapshots are validated by the editorial
    /// manager before any projection runs.
    pub fn project(&self, edition: &Path) -> Result<SourceCoverageReport> {
        let (state, contents) = self.editorial.open_readonly_evidence(edition)?;
        self.project_from_evidence(&state, &contents)
    }

    /// Project coverage from an already-loaded canonical evidence bundle. The caller must
    /// pass the same state/contents it uses for readiness; no second state read occurs.
    pub fn project_from_evidence(
        &self,
        state: &EditorialState,
        contents: &SnapshotContents,
    ) -> Result<SourceCoverageReport> {
        let mut chapters = Vec::with_capacity(state.chapters.len());
        for chapter in &state.chapters {
            let observed = state.observed_descriptor(chapter.id);
            let descriptor = observed.map(|(descriptor, _)| descriptor);
            let retained = observed.is_some_and(|(_, retained)| retained);
            let covered_text = contents
                .get(chapter.covered_source())
                .context("Covered source text is missing")?;
            let change_set = match descriptor {
                Some(descriptor) => {
                    let observed_text = contents
                        .get(&descriptor.source)
                        .context("Observed source text is missing")?;
                    Some(self.changes.diff(covered_text, observed_text)?)
                }
                None => None,
            };
            chapters.push(self.coverage.project_chapter(
                chapter,
                descriptor,
                retained,
                change_set.as_ref(),
                contents,
            )?);
        }
        Ok(SourceCoverageReport { chapters })
    }
}
