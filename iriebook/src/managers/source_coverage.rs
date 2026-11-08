//! Read-only source-coverage projection.
//!
//! The manager composes the deterministic diff and the coverage policy. It never writes
//! editorial state, takes a writer lease, or advances coverage; it is a view over the
//! last explicit observation and the chapter resolution ledger.

use crate::{
    engines::traits::{SourceCoverageEngine, SourceEvolutionEngine},
    managers::editorial_manager::EditorialManager,
    utilities::{
        source_coverage::SourceCoverageReport, source_evolution::SourceChangeSet,
        source_structure::ObservedSourceChapter,
    },
};
use anyhow::{Context, Result};
use std::{collections::HashMap, path::Path, sync::Arc};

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
        let mut observed: HashMap<_, (&ObservedSourceChapter, bool)> = HashMap::new();
        if let Some(structure) = &state.source_structure {
            for descriptor in &structure.chapters {
                observed.insert(descriptor.id, (descriptor, false));
            }
            for descriptor in &structure.retained {
                observed.insert(descriptor.id, (descriptor, true));
            }
        }

        let mut chapters = Vec::with_capacity(state.chapters.len());
        for chapter in &state.chapters {
            let entry = observed.get(&chapter.id);
            let descriptor = entry.map(|(descriptor, _)| *descriptor);
            let retained = entry.is_some_and(|(_, retained)| *retained);
            let covered_source = chapter
                .acceptances
                .last()
                .map(|acceptance| &acceptance.source)
                .unwrap_or(&chapter.source);
            let covered_text = contents
                .get(covered_source)
                .context("Covered source text is missing")?;
            let change_set = match descriptor {
                Some(descriptor) => {
                    let observed_text = contents
                        .get(&descriptor.source)
                        .context("Observed source text is missing")?;
                    self.changes.diff(covered_text, observed_text)?
                }
                None => SourceChangeSet::empty(),
            };
            chapters.push(self.coverage.project_chapter(
                chapter,
                descriptor,
                retained,
                &change_set,
                &contents,
            )?);
        }
        Ok(SourceCoverageReport { chapters })
    }
}
