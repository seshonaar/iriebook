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
use crate::utilities::printed_edges::{PrintedEdgeDigests, PrintedEdgesError};
use crate::utilities::types::PdfPageProfile;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintedEdgesArtifact {
    pub path: PathBuf,
}

/// Everything the edge export needs from the wrap step. Passing one value keeps
/// the wrap workflow and the exporter from growing parallel argument lists.
pub struct PrintedEdgesRequest<'a> {
    pub book_path: &'a Path,
    pub profile: Option<PdfPageProfile>,
    pub geometry: &'a PaperbackWrapGeometry,
    pub setup: &'a CoverPrintSetup,
    pub merge: &'a CoverMergeFields,
    pub design_sha256: &'a str,
    pub page_count: u32,
}

/// The wrap workflow depends on this capability, not on the concrete exporter.
pub trait PrintedEdgesExport: Send + Sync {
    /// Render, validate, publish and record the official `printed_edges.pdf`.
    fn export(
        &self,
        request: PrintedEdgesRequest<'_>,
    ) -> Result<PrintedEdgesArtifact, PrintedEdgesExportError>;

    /// Render and validate the same three pages at `destination` without
    /// publishing or recording anything. "Generate wrap" uses this for a
    /// disposable proof; only [`Self::export`] changes the book's edge state.
    fn preview(
        &self,
        request: PrintedEdgesRequest<'_>,
        destination: &Path,
    ) -> Result<PrintedEdgesArtifact, PrintedEdgesExportError>;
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

    /// Stage the three pictures and render the validated PDF to `output`.
    /// Publication and recording stay with the caller so preview and export can
    /// share one render path.
    fn render(
        &self,
        request: &PrintedEdgesRequest<'_>,
        output: &Path,
    ) -> Result<RenderedPrintedEdges, PrintedEdgesExportError> {
        let staging = tempfile::Builder::new()
            .prefix("iriebook-edges-")
            .tempdir()
            .map_err(|error| PrintedEdgesExportError::Publish(error.to_string()))?;
        let images = edge_artwork::stage(request.book_path, staging.path())
            .map_err(|error| PrintedEdgesExportError::Publish(error.to_string()))?
            .ok_or(PrintedEdgesExportError::Incomplete)?;

        let plan = printed_edges_plan(request.geometry)?;
        let render = self
            .renderer
            .render_printed_edges_pdf(
                &images,
                &plan,
                output,
                &request.merge.title,
                &request.merge.author,
            )
            .map_err(|error| PrintedEdgesExportError::Render(error.to_string()))?;
        if !render.validation.valid {
            return Err(PrintedEdgesExportError::Validation(
                render
                    .validation
                    .issues
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "PDF validation failed".to_string()),
            ));
        }
        Ok(RenderedPrintedEdges {
            path: output.to_path_buf(),
            digests: images.digests,
        })
    }
}

struct RenderedPrintedEdges {
    path: PathBuf,
    digests: PrintedEdgeDigests,
}

impl PrintedEdgesExport for PrintedEdgesExporter {
    fn export(
        &self,
        request: PrintedEdgesRequest<'_>,
    ) -> Result<PrintedEdgesArtifact, PrintedEdgesExportError> {
        let destination = destination(request.book_path, request.profile)
            .map_err(|error| PrintedEdgesExportError::Publish(error.to_string()))?;
        let temporary = cover_artifacts::temporary_sibling(request.book_path, &destination)
            .map_err(|error| PrintedEdgesExportError::Publish(error.to_string()))?;

        let rendered = match self.render(&request, &temporary) {
            Ok(rendered) => rendered,
            Err(error) => {
                cover_artifacts::discard(&temporary);
                return Err(error);
            }
        };

        let snapshot = PrintedEdgesSnapshot::from_inputs(
            request.setup,
            request.design_sha256,
            &rendered.digests,
            request.page_count,
            CoverMetadataSnapshot::from(request.merge),
        );
        let last = PrintedEdgesLastExport {
            path: cover_edges_path(request.profile),
            exported_at: chrono::Utc::now().to_rfc3339(),
            snapshot,
        };
        if let Err(error) = commit_printed_edges(
            request.book_path,
            &temporary,
            &destination,
            request.profile,
            last,
        ) {
            cover_artifacts::discard(&temporary);
            return Err(PrintedEdgesExportError::Publish(error.to_string()));
        }
        Ok(PrintedEdgesArtifact { path: destination })
    }

    fn preview(
        &self,
        request: PrintedEdgesRequest<'_>,
        destination: &Path,
    ) -> Result<PrintedEdgesArtifact, PrintedEdgesExportError> {
        let temporary = cover_artifacts::temporary_sibling(request.book_path, destination)
            .map_err(|error| PrintedEdgesExportError::Publish(error.to_string()))?;
        let rendered = match self.render(&request, &temporary) {
            Ok(rendered) => rendered,
            Err(error) => {
                cover_artifacts::discard(&temporary);
                return Err(error);
            }
        };
        if let Err(error) =
            cover_artifacts::publish_generated(request.book_path, &rendered.path, destination)
        {
            cover_artifacts::discard(&rendered.path);
            return Err(PrintedEdgesExportError::Publish(error.to_string()));
        }
        Ok(PrintedEdgesArtifact {
            path: destination.to_path_buf(),
        })
    }
}

fn destination(
    book_path: &Path,
    profile: Option<PdfPageProfile>,
) -> Result<PathBuf, IrieBookError> {
    Ok(edge_directory(book_path, profile, false)?.join("printed_edges.pdf"))
}

/// Disposable proof written by "Generate wrap"; never recorded and never
/// mistaken for the exported artifact.
pub fn printed_edges_preview_destination(
    book_path: &Path,
    profile: Option<PdfPageProfile>,
) -> Result<PathBuf, IrieBookError> {
    Ok(edge_directory(book_path, profile, true)?.join("printed-edges-preview.pdf"))
}

fn edge_directory(
    book_path: &Path,
    profile: Option<PdfPageProfile>,
    preview: bool,
) -> Result<PathBuf, IrieBookError> {
    match profile {
        Some(profile) => cover_artifacts::profile_wrap_dir(book_path, profile, preview),
        None if preview => cover_artifacts::preview_dir(book_path),
        None => cover_artifacts::export_dir(book_path),
    }
}
