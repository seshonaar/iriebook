//! Composition root for the cover workflow.
//!
//! The executable path is application configuration: production supplies the
//! default resolved from PATH, while tests or a future app-config surface can
//! supply an explicit path without touching the view adapter.

use iriebook::managers::cover_workflow::{CoverWorkflow, OperatorInteriorFacts};
use iriebook::managers::printed_edges::PrintedEdgesExporter;
use iriebook::resource_access::barcode::PngBarcodeRenderer;
use iriebook::resource_access::designcraft::{
    DEFAULT_EXECUTABLE, DesignCraftCli, DesignCraftThumbnailer,
};
use std::path::PathBuf;
use std::sync::Arc;

pub fn production_thumbnailer() -> Arc<dyn DesignCraftThumbnailer> {
    Arc::new(DesignCraftCli::new(DEFAULT_EXECUTABLE))
}

pub fn production_workflow(workspace: impl Into<PathBuf>) -> CoverWorkflow {
    workflow_with_executable(workspace, DEFAULT_EXECUTABLE)
}

pub fn workflow_with_executable(
    workspace: impl Into<PathBuf>,
    executable: impl Into<PathBuf>,
) -> CoverWorkflow {
    let cli = DesignCraftCli::new(executable);
    let printed_edges = Arc::new(PrintedEdgesExporter::new(Arc::new(cli.clone())));
    CoverWorkflow::new(
        Arc::new(cli.clone()),
        Arc::new(cli.clone()),
        Arc::new(cli.clone()),
        Arc::new(cli),
        Arc::new(PngBarcodeRenderer),
        Arc::new(OperatorInteriorFacts),
        printed_edges,
        workspace.into(),
    )
}
