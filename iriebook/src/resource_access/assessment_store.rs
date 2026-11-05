//! Immutable, versioned assessment report publication.
//!
//! A report is filed under its operation identity and never replaced: a new assessment is a new
//! operation and a new file. Reads validate the version from the type, the report's own invariants
//! and the operation it is filed under, so an untrusted directory cannot smuggle a verdict.

use crate::{
    resource_access::translation_store::{
        VersionedFile, atomic_write, lock, read_manifest, state_folder,
    },
    utilities::assessment::{ASSESSMENT_FORMAT_VERSION, AssessmentReport},
    utilities::chapter_operations::OperationId,
};
use anyhow::{Context, Result, ensure};
use std::path::PathBuf;

const PARTS: &[&str] = &[".iriebook", "translation", "assessments"];

impl VersionedFile for AssessmentReport {
    const FORMAT_VERSION: u32 = ASSESSMENT_FORMAT_VERSION;
}

pub struct AssessmentStore {
    edition: PathBuf,
}

impl AssessmentStore {
    pub fn new(edition: impl Into<PathBuf>) -> Self {
        Self {
            edition: edition.into(),
        }
    }

    /// Publish a validated report under its operation identity. Existing reports are never
    /// replaced: immutability is enforced by refusing the write rather than by convention.
    pub fn publish(&self, report: &AssessmentReport) -> Result<()> {
        report.validate()?;
        let folder = state_folder(&self.edition, PARTS, true)?
            .context("Assessment storage is unavailable")?;
        let root = state_folder(&self.edition, &[".iriebook"], false)?
            .context("Book storage is missing")?;
        let _lock = lock(&root)?;
        let path = folder.join(format!("{}.json", report.provenance.operation));
        ensure!(
            !path.try_exists()?,
            "An assessment report already exists for this operation; reports are immutable"
        );
        atomic_write(&path, report, false)
    }

    pub fn read(&self, operation: OperationId) -> Result<Option<AssessmentReport>> {
        let Some(folder) = state_folder(&self.edition, PARTS, false)? else {
            return Ok(None);
        };
        let Some(report) =
            read_manifest::<AssessmentReport>(&folder.join(format!("{operation}.json")))?
        else {
            return Ok(None);
        };
        report.validate()?;
        ensure!(
            report.provenance.operation == operation,
            "An assessment report is filed under a different operation"
        );
        Ok(Some(report))
    }

    /// Every readable report, oldest first. An unreadable report is an error, not silently
    /// skipped: a directory that cannot be interpreted must not look empty.
    pub fn list(&self) -> Result<Vec<AssessmentReport>> {
        let Some(folder) = state_folder(&self.edition, PARTS, false)? else {
            return Ok(Vec::new());
        };
        let mut reports = Vec::new();
        for entry in std::fs::read_dir(&folder)? {
            let path = entry?.path();
            if path.extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|value| value.to_str()) else {
                continue;
            };
            // One definition of "a report this store returns": the per-operation read path,
            // including its filing-name check. A renamed or copied file cannot enter here.
            let operation = OperationId::try_from(stem).with_context(|| {
                format!(
                    "Assessment file name is not an operation id: {}",
                    path.display()
                )
            })?;
            if let Some(report) = self.read(operation)? {
                reports.push(report);
            }
        }
        reports.sort_by_key(|report| report.provenance.created_at);
        Ok(reports)
    }
}

#[cfg(test)]
#[path = "assessment_store_tests.rs"]
mod tests;
