//! Cover workflow manager: ebook front preview/adoption and paperback wrap export.
//!
//! The manager loads book-local settings, verifies the template, asks the engine for
//! neutral geometry and a transform plan, and injects only the DesignCraft capabilities
//! each operation needs. Adoption and export stay explicit.

use crate::engines::print_cover::{
    calculate_paperback_wrap, check_template_conformance, front_trim_crop, read_template_baseline,
    wrap_transform_plan,
};
use crate::resource_access::cover_store::{
    cover_root, load_cover_config, save_cover_config, verified_template,
};
use crate::resource_access::designcraft::{
    DesignCraftFrontRenderer, DesignCraftInspection, DesignCraftInspector,
    DesignCraftPreflightAccess, DesignCraftWrapRenderer,
};
use crate::resource_access::file;
use crate::utilities::cover_metadata::CoverMergeFields;
use crate::utilities::cover_storage::{
    COVER_EXPORT_PATH, COVER_GEOMETRY_VERSION, COVER_RENDER_CONTRACT_VERSION, CoverConfig,
    CoverExportSnapshot, CoverLastExport, CoverMetadataSnapshot, CoverPrintSetup,
};
use crate::utilities::print_cover::{
    PaperbackBinding, PaperbackWrapSpec, SpineWidth, TemplateBaseline,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;

const PREVIEW_SCALE: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverPreview {
    pub path: PathBuf,
    pub width_px: u32,
    pub height_px: u32,
    pub template_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverExportResult {
    pub path: PathBuf,
    pub freshness: &'static str,
}

#[derive(Debug, Error)]
pub enum CoverWorkflowError {
    #[error("Cover configuration problem: {0}")]
    Config(String),
    #[error("Cover template problem: {0}")]
    Template(String),
    #[error("Cover render problem: {0}")]
    Render(String),
    #[error("Cover adoption problem: {0}")]
    Adoption(String),
    #[error("Cover export is blocked: {0}")]
    Blocked(String),
}

pub struct CoverWorkflow {
    inspector: Arc<dyn DesignCraftInspector>,
    preflight: Arc<dyn DesignCraftPreflightAccess>,
    front: Arc<dyn DesignCraftFrontRenderer>,
    wrap: Arc<dyn DesignCraftWrapRenderer>,
}

impl CoverWorkflow {
    pub fn new(
        inspector: Arc<dyn DesignCraftInspector>,
        preflight: Arc<dyn DesignCraftPreflightAccess>,
        front: Arc<dyn DesignCraftFrontRenderer>,
        wrap: Arc<dyn DesignCraftWrapRenderer>,
    ) -> Self {
        Self {
            inspector,
            preflight,
            front,
            wrap,
        }
    }

    pub fn preview_ebook_front(
        &self,
        book_path: &Path,
        merge: &CoverMergeFields,
        work_dir: &Path,
    ) -> Result<CoverPreview, CoverWorkflowError> {
        let (config, _inspection, baseline) = self.load_template(book_path)?;
        std::fs::create_dir_all(work_dir)
            .map_err(|error| CoverWorkflowError::Render(error.to_string()))?;
        let raw = work_dir.join("front-bleed.png");
        let render = self
            .front
            .render_front_png(
                &verified_template(book_path, &config.template).map_err(storage)?,
                &raw,
                merge,
                PREVIEW_SCALE,
            )
            .map_err(|error| CoverWorkflowError::Render(error.to_string()))?;
        if !render.merge.missing_images.is_empty() {
            return Err(CoverWorkflowError::Render(
                "merged artwork is missing".to_string(),
            ));
        }

        let crop_geometry = calculate_paperback_wrap(&PaperbackWrapSpec {
            trim: config.print_setup.trim_mm,
            bleed: config.print_setup.bleed_mm,
            fold_safety_mm: 0.0,
            minimum_spine_lettering_mm: 0.0,
            binding: PaperbackBinding::PerfectBound,
            spine: SpineWidth::Direct {
                width_mm: baseline.spine_width_mm,
            },
        })
        .map_err(|error| CoverWorkflowError::Template(error.to_string()))?;
        let crop = front_trim_crop(&crop_geometry, PREVIEW_SCALE)
            .ok_or_else(|| CoverWorkflowError::Render("preview scale is zero".to_string()))?;
        let image =
            image::open(&raw).map_err(|error| CoverWorkflowError::Render(error.to_string()))?;
        let cropped = image.crop_imm(crop.x, crop.y, crop.width, crop.height);
        let output = work_dir.join("front.png");
        cropped
            .save(&output)
            .map_err(|error| CoverWorkflowError::Render(error.to_string()))?;

        Ok(CoverPreview {
            path: output,
            width_px: crop.width,
            height_px: crop.height,
            template_sha256: config.template.sha256,
        })
    }

    /// Adopt a preview through the existing cover replacement boundary.
    pub fn adopt_ebook_front(
        &self,
        book_path: &Path,
        merge: &CoverMergeFields,
        work_dir: &Path,
    ) -> Result<PathBuf, CoverWorkflowError> {
        let preview = self.preview_ebook_front(book_path, merge, work_dir)?;
        file::replace_cover_image(book_path, &preview.path)
            .map_err(|error| CoverWorkflowError::Adoption(error.to_string()))
    }

    pub fn export_wrap(
        &self,
        book_path: &Path,
        merge: &CoverMergeFields,
        page_count: u32,
    ) -> Result<CoverExportResult, CoverWorkflowError> {
        let (mut config, inspection, baseline) = self.load_template(book_path)?;
        let template = verified_template(book_path, &config.template).map_err(storage)?;
        let preflight = self
            .preflight
            .preflight_template(&template)
            .map_err(|error| CoverWorkflowError::Render(error.to_string()))?;
        if preflight.errors > 0 {
            return Err(CoverWorkflowError::Blocked(format!(
                "DesignCraft preflight reports {} error(s)",
                preflight.errors
            )));
        }

        let spine = with_page_count(config.print_setup.spine, page_count);
        let geometry = calculate_paperback_wrap(&PaperbackWrapSpec {
            trim: config.print_setup.trim_mm,
            bleed: config.print_setup.bleed_mm,
            fold_safety_mm: config.print_setup.fold_safety_mm,
            minimum_spine_lettering_mm: config.print_setup.minimum_spine_lettering_mm,
            binding: config.print_setup.binding,
            spine,
        })
        .map_err(|error| CoverWorkflowError::Template(error.to_string()))?;
        let plan = wrap_transform_plan(&baseline, &geometry);
        let exports = cover_root(book_path).join("exports");
        std::fs::create_dir_all(&exports)
            .map_err(|error| CoverWorkflowError::Render(error.to_string()))?;
        let final_path = exports.join("wrap.pdf");
        let temporary = exports.join(format!(".wrap.tmp-{}.pdf", std::process::id()));
        let render = self
            .wrap
            .render_wrap_pdf(&template, &temporary, merge, &inspection, &plan)
            .map_err(|error| CoverWorkflowError::Render(error.to_string()))?;
        if !render.warnings.is_empty() {
            let _ = std::fs::remove_file(&temporary);
            return Err(CoverWorkflowError::Blocked(render.warnings.join("; ")));
        }
        if !render.validation.valid {
            let _ = std::fs::remove_file(&temporary);
            return Err(CoverWorkflowError::Blocked(
                render
                    .validation
                    .issues
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "PDF validation failed".to_string()),
            ));
        }
        std::fs::rename(&temporary, &final_path)
            .map_err(|error| CoverWorkflowError::Render(error.to_string()))?;

        config.last_export = Some(CoverLastExport {
            path: COVER_EXPORT_PATH.to_string(),
            exported_at: chrono::Utc::now().to_rfc3339(),
            pdf_standard: "pdf_x_4".to_string(),
            geometry_version: COVER_GEOMETRY_VERSION,
            render_contract_version: COVER_RENDER_CONTRACT_VERSION,
            snapshot: export_snapshot(
                &config.print_setup,
                &config.template.sha256,
                page_count,
                merge,
            ),
        });
        save_cover_config(book_path, &config).map_err(storage)?;
        Ok(CoverExportResult {
            path: final_path,
            freshness: "current",
        })
    }

    fn load_template(
        &self,
        book_path: &Path,
    ) -> Result<(CoverConfig, DesignCraftInspection, TemplateBaseline), CoverWorkflowError> {
        let config = load_cover_config(book_path)
            .map_err(storage)?
            .ok_or_else(|| CoverWorkflowError::Config("no cover setup is saved".to_string()))?;
        let template = verified_template(book_path, &config.template).map_err(storage)?;
        let inspection = self
            .inspector
            .inspect_template(&template)
            .map_err(|error| CoverWorkflowError::Template(error.to_string()))?;
        let baseline = read_template_baseline(
            config.print_setup.trim_mm,
            inspection.page_width_pt,
            inspection.page_height_pt,
            &inspection.fold_guides_x_pt,
        )
        .map_err(|error| CoverWorkflowError::Template(error.to_string()))?;
        let problems = check_template_conformance(&inspection.facts(), config.print_setup.trim_mm);
        if let Some(problem) = problems.first() {
            return Err(CoverWorkflowError::Template(problem.to_string()));
        }
        Ok((config, inspection, baseline))
    }
}

fn storage(error: impl std::fmt::Display) -> CoverWorkflowError {
    CoverWorkflowError::Config(error.to_string())
}

fn with_page_count(spine: SpineWidth, page_count: u32) -> SpineWidth {
    match spine {
        SpineWidth::PerPage {
            thickness_per_page_mm,
            allowance_mm,
            ..
        } => SpineWidth::PerPage {
            page_count,
            thickness_per_page_mm,
            allowance_mm,
        },
        SpineWidth::LeafCaliper {
            leaf_caliper_mm,
            allowance_mm,
            ..
        } => SpineWidth::LeafCaliper {
            page_count,
            leaf_caliper_mm,
            allowance_mm,
        },
        direct => direct,
    }
}

fn export_snapshot(
    setup: &CoverPrintSetup,
    template_sha256: &str,
    page_count: u32,
    merge: &CoverMergeFields,
) -> CoverExportSnapshot {
    CoverExportSnapshot {
        page_count,
        binding: setup.binding,
        pdf_standard: "pdf_x_4".to_string(),
        geometry_version: COVER_GEOMETRY_VERSION,
        render_contract_version: COVER_RENDER_CONTRACT_VERSION,
        printer: setup.printer.clone(),
        interior_paper: setup.interior_paper.clone(),
        cover_stock: setup.cover_stock.clone(),
        cover_finish: setup.cover_finish.clone(),
        trim_mm: setup.trim_mm,
        bleed_mm: setup.bleed_mm,
        fold_safety_mm: setup.fold_safety_mm,
        minimum_spine_lettering_mm: setup.minimum_spine_lettering_mm,
        spine: with_page_count(setup.spine, page_count),
        template_sha256: template_sha256.to_string(),
        metadata: CoverMetadataSnapshot::from(merge),
    }
}

#[cfg(test)]
#[path = "cover_workflow_tests.rs"]
mod tests;
