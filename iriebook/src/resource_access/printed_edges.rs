//! DesignCraft adapter for printed edge artwork.
//!
//! One transient document is created for the whole export, with three pages of
//! different sizes. Nothing is saved and no template is shipped: the page sizes
//! come from the same wrap geometry that sized the cover.

use crate::resource_access::designcraft::{DesignCraftCli, DesignCraftPdfValidation};
use crate::resource_access::edge_artwork::StagedEdgeArtwork;
use crate::utilities::error::IrieBookError;
use crate::utilities::print_cover::mm_to_points;
use crate::utilities::printed_edges::PrintedEdgesPlan;
use crate::utilities::wrap_pdf_standard::WrapPdfStandard;
use serde::Deserialize;
use serde_json::json;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintedEdgesRender {
    pub path: PathBuf,
    pub pages: u32,
    pub validation: DesignCraftPdfValidation,
}

/// Render the three edge pages to one PDF. The caller stages the pictures and
/// decides when the artifact may replace the previous one.
pub trait DesignCraftPrintedEdgesRenderer: Send + Sync {
    fn render_printed_edges_pdf(
        &self,
        images: &StagedEdgeArtwork,
        plan: &PrintedEdgesPlan,
        output: &Path,
        title: &str,
        author: &str,
    ) -> Result<PrintedEdgesRender, IrieBookError>;
}

impl DesignCraftPrintedEdgesRenderer for DesignCraftCli {
    fn render_printed_edges_pdf(
        &self,
        images: &StagedEdgeArtwork,
        plan: &PrintedEdgesPlan,
        output: &Path,
        title: &str,
        author: &str,
    ) -> Result<PrintedEdgesRender, IrieBookError> {
        self.ensure_supported()?;
        let commands = printed_edges_commands(images, plan, output, title, author);
        let command_refs: Vec<&str> = commands.iter().map(String::as_str).collect();
        let results = self.run_blank_commands(&command_refs)?;
        let exported: RawPrintedEdgesExport = results
            .last()
            .ok_or_else(|| {
                IrieBookError::DesignCraftCommand(
                    "file.exportPdf returned no result for printed edges".to_string(),
                )
            })
            .and_then(|value| {
                serde_json::from_value(value.clone()).map_err(|error| {
                    IrieBookError::DesignCraftCommand(format!(
                        "printed edges export result is not usable: {error}"
                    ))
                })
            })?;
        if exported.pages != plan.pages.len() as u32 {
            return Err(IrieBookError::DesignCraftCommand(format!(
                "file.exportPdf wrote {} printed edge page(s); expected {}",
                exported.pages,
                plan.pages.len()
            )));
        }
        let validation = self.validate_pdf(output)?;
        Ok(PrintedEdgesRender {
            path: output.to_path_buf(),
            pages: exported.pages,
            validation,
        })
    }
}

fn printed_edges_commands(
    images: &StagedEdgeArtwork,
    plan: &PrintedEdgesPlan,
    output: &Path,
    title: &str,
    author: &str,
) -> Vec<String> {
    let first = &plan.pages[0];
    let (width_pt, height_pt) = first.page_size_points();
    let mut commands = vec![format!(
        "file.new={}",
        json!({
            "width": width_pt,
            "height": height_pt,
            "pages": plan.pages.len(),
            "bleed": mm_to_points(plan.bleed_mm()),
            "intent": "print",
            "units": "points",
            "facingPages": false
        })
    )];
    for (index, page) in plan.pages.iter().enumerate() {
        let (width_pt, height_pt) = page.page_size_points();
        commands.push(format!(
            "layout.pageSize={}",
            json!({"pages": [index + 1], "width": width_pt, "height": height_pt})
        ));
        commands.push(format!(
            "frame.create={}",
            json!({
                "spread": index,
                "rect": page.frame_bounds_points(),
                "content": "graphic"
            })
        ));
        // `file.place` without a frame uses the selected empty graphic frame,
        // which is the one just created. `object.fit` then works on the placed
        // picture, so neither command needs an id that only exists at runtime.
        commands.push(format!(
            "file.place={}",
            json!({"path": images.path(page.edge).to_string_lossy()})
        ));
        commands.push("object.fit={\"mode\":\"fillProportionally\",\"ref\":4}".to_string());
    }
    commands.push(format!(
        "file.exportPdf={}",
        json!({
            "path": output.to_string_lossy(),
            "pages": (1..=plan.pages.len()).collect::<Vec<_>>(),
            "bleed": true,
            "standard": WrapPdfStandard::CURRENT.cli_token(),
            "title": title,
            "author": author
        })
    ));
    commands
}

#[derive(Debug, Deserialize)]
struct RawPrintedEdgesExport {
    pages: u32,
    #[allow(dead_code)]
    path: String,
}

#[cfg(test)]
#[path = "printed_edges_tests.rs"]
mod tests;
