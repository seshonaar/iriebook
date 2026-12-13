//! Printed edge export orchestration.
//!
//! The wrap owns the geometry; this exporter turns that geometry and the three
//! book pictures into one validated PDF. It is best-effort by contract: the
//! caller commits the wrap first and reports any failure after it.

use crate::engines::printed_edges::printed_edges_plan;
use crate::resource_access::cover_artifacts;
use crate::resource_access::cover_store::commit_printed_edges;
use crate::resource_access::edge_artwork;
use crate::resource_access::printed_edges::DesignCraftPrintedEdgesRenderer;
use crate::utilities::cover_metadata::CoverMergeFields;
use crate::utilities::cover_storage::{
    CoverMetadataSnapshot, CoverPrintSetup, PrintedEdgesLastExport, PrintedEdgesSnapshot,
    cover_edges_path,
};
use crate::utilities::error::IrieBookError;
use crate::utilities::print_cover::PaperbackWrapGeometry;
use crate::utilities::printed_edges::PrintedEdgesError;
use crate::utilities::types::PdfPageProfile;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintedEdgesExport {
    pub path: PathBuf,
}

#[derive(Debug, Error)]
pub enum PrintedEdgesExportError {
    #[error("printed edge geometry is invalid: {0}")]
    Geometry(#[from] PrintedEdgesError),
    #[error("printed edge pictures are incomplete; all three are required")]
    Incomplete,
    #[error("printed edge pages could not be rendered: {0}")]
    Render(String),
    #[error("printed edges PDF failed validation: {0}")]
    Validation(String),
    #[error("printed edges could not be published: {0}")]
    Publish(String),
}

pub struct PrintedEdgesExporter {
    renderer: Arc<dyn DesignCraftPrintedEdgesRenderer>,
}

impl PrintedEdgesExporter {
    pub fn new(renderer: Arc<dyn DesignCraftPrintedEdgesRenderer>) -> Self {
        Self { renderer }
    }

    /// Stage the three pictures, render and validate the PDF, then publish it
    /// and record its own freshness snapshot.
    #[allow(clippy::too_many_arguments)]
    pub fn export(
        &self,
        book_path: &Path,
        profile: Option<PdfPageProfile>,
        geometry: &PaperbackWrapGeometry,
        setup: &CoverPrintSetup,
        merge: &CoverMergeFields,
        design_sha256: &str,
        page_count: u32,
    ) -> Result<PrintedEdgesExport, PrintedEdgesExportError> {
        let staging = tempfile::Builder::new()
            .prefix("iriebook-edges-")
            .tempdir()
            .map_err(|error| PrintedEdgesExportError::Publish(error.to_string()))?;
        let images = edge_artwork::stage(book_path, staging.path())
            .map_err(|error| PrintedEdgesExportError::Publish(error.to_string()))?
            .ok_or(PrintedEdgesExportError::Incomplete)?;

        let plan = printed_edges_plan(geometry)?;
        let destination = destination(book_path, profile)
            .map_err(|error| PrintedEdgesExportError::Publish(error.to_string()))?;
        let temporary = cover_artifacts::temporary_sibling(book_path, &destination)
            .map_err(|error| PrintedEdgesExportError::Publish(error.to_string()))?;

        let render = match self.renderer.render_printed_edges_pdf(
            &images,
            &plan,
            &temporary,
            &merge.title,
            &merge.author,
        ) {
            Ok(render) => render,
            Err(error) => {
                cover_artifacts::discard(&temporary);
                return Err(PrintedEdgesExportError::Render(error.to_string()));
            }
        };
        if !render.validation.valid {
            cover_artifacts::discard(&temporary);
            return Err(PrintedEdgesExportError::Validation(
                render
                    .validation
                    .issues
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "PDF validation failed".to_string()),
            ));
        }

        let snapshot = PrintedEdgesSnapshot::from_inputs(
            setup,
            design_sha256,
            &images.digests,
            page_count,
            CoverMetadataSnapshot::from(merge),
        );
        let last = PrintedEdgesLastExport {
            path: cover_edges_path(profile),
            exported_at: chrono::Utc::now().to_rfc3339(),
            snapshot,
        };
        if let Err(error) = commit_printed_edges(book_path, &temporary, &destination, profile, last)
        {
            cover_artifacts::discard(&temporary);
            return Err(PrintedEdgesExportError::Publish(error.to_string()));
        }
        Ok(PrintedEdgesExport { path: destination })
    }
}

fn destination(
    book_path: &Path,
    profile: Option<PdfPageProfile>,
) -> Result<PathBuf, IrieBookError> {
    let directory = match profile {
        Some(profile) => cover_artifacts::profile_wrap_dir(book_path, profile, false)?,
        None => cover_artifacts::export_dir(book_path)?,
    };
    Ok(directory.join("printed_edges.pdf"))
}
