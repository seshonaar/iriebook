//! Composition root for the cover workflow.
//!
//! The executable path is application configuration: production supplies the
//! default resolved from PATH, while tests or a future app-config surface can
//! supply an explicit path without touching the view adapter.

use iriebook::managers::cover_workflow::{CoverWorkflow, OperatorInteriorFacts};
use iriebook::resource_access::designcraft::{DEFAULT_EXECUTABLE, DesignCraftCli};
use std::path::PathBuf;
use std::sync::Arc;

pub fn production_workflow() -> CoverWorkflow {
    workflow_with_executable(DEFAULT_EXECUTABLE)
}

pub fn workflow_with_executable(executable: impl Into<PathBuf>) -> CoverWorkflow {
    let cli = DesignCraftCli::new(executable);
    CoverWorkflow::new(
        Arc::new(cli.clone()),
        Arc::new(cli.clone()),
        Arc::new(cli.clone()),
        Arc::new(cli),
        Arc::new(OperatorInteriorFacts),
    )
}
