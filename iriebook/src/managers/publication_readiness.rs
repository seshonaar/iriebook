//! Read-only readiness orchestration: one evidence read, one coverage baseline, one pure
//! projection.

use crate::{
    managers::{editorial_manager::EditorialManager, source_coverage::SourceCoverageManager},
    utilities::{
        publication_context::PublicationContext,
        publication_readiness::{
            AssessmentInfo, PublicationReadiness, ReadinessError, ReadinessEvidence,
        },
    },
};
use anyhow::Result;
use std::{path::Path, sync::Arc};

pub struct PublicationReadinessManager {
    editorial: Arc<EditorialManager>,
    coverage: Arc<SourceCoverageManager>,
}

impl Default for PublicationReadinessManager {
    fn default() -> Self {
        Self::new(
            Arc::new(EditorialManager::default()),
            Arc::new(SourceCoverageManager::default()),
        )
    }
}

impl PublicationReadinessManager {
    pub fn new(editorial: Arc<EditorialManager>, coverage: Arc<SourceCoverageManager>) -> Self {
        Self {
            editorial,
            coverage,
        }
    }

    /// Loads state/contents once and derives coverage from that same evidence before the pure
    /// readiness projection.
    pub fn project(
        &self,
        edition: &Path,
        context: &PublicationContext,
        assessment: Option<AssessmentInfo>,
    ) -> Result<PublicationReadiness, ReadinessError> {
        let (state, contents) = self
            .editorial
            .open_readonly_evidence(edition)
            .map_err(|error| ReadinessError::Evidence(error.to_string()))?;
        let coverage = self
            .coverage
            .project_from_evidence(&state, &contents)
            .map_err(|error| ReadinessError::Evidence(error.to_string()))?;
        ReadinessEvidence::new(&state, &contents, &coverage).project(context, assessment)
    }
}
