//! Cover workflow manager: ebook front preview/adoption and paperback wrap export.
//!
//! The manager loads book-local settings, verifies the template, asks the engine for
//! neutral geometry and a transform plan, and injects only the DesignCraft capabilities
//! each operation needs. Adoption and export stay explicit.

use crate::engines::print_cover::{
    calculate_paperback_wrap, check_spine_frames, check_template_conformance, front_trim_crop,
    read_template_baseline, spine_frames_from_facts, wrap_transform_plan,
};
use crate::resource_access::cover_store::{
    cover_root, load_cover_config, save_cover_config, verified_template,
};
use crate::resource_access::designcraft::{
    DesignCraftFrontRenderer, DesignCraftInspection, DesignCraftInspector,
    DesignCraftPreflightAccess, DesignCraftWrapRenderer, DesignCraftWrapWarningKind,
};
use crate::resource_access::file;
use crate::utilities::cover_metadata::CoverMergeFields;
use crate::utilities::cover_storage::{
    COVER_EXPORT_PATH, COVER_GEOMETRY_VERSION, COVER_RENDER_CONTRACT_VERSION, CoverConfig,
    CoverExportSnapshot, CoverLastExport, CoverMetadataSnapshot, CoverPrintSetup,
};
use crate::utilities::error::IrieBookError;
use crate::utilities::print_cover::{
    PaperbackBinding, PaperbackWrapSpec, PrintCoverError, SpineFrameProblemKind, SpineWidth,
    TemplateBaseline,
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
pub struct CoverWrapPreview {
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverExportResult {
    pub path: PathBuf,
    pub freshness: &'static str,
}

#[derive(Debug, Error)]
pub enum CoverWorkflowError {
    #[error("No cover setup is saved")]
    MissingTemplate,
    #[error("Cover template cannot be used: {0}")]
    UnreadableTemplate(String),
    #[error("DesignCraft is unavailable: {0}")]
    MissingExecutable(String),
    #[error("Text does not fit the cover: {0}")]
    Overset(String),
    #[error("Spine safety check failed: {0}")]
    SpineSafety(String),
    #[error("Cover resource problem: {0}")]
    ResourceFailure(String),
    #[error("Cover render failed: {0}")]
    RenderFailed(String),
    #[error("Cover export failed: {0}")]
    ExportFailed(String),
}

impl CoverWorkflowError {
    /// Stable code consumed by the desktop error surface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::MissingTemplate => "missing_template",
            Self::UnreadableTemplate(_) => "unreadable_template",
            Self::MissingExecutable(_) => "missing_executable",
            Self::Overset(_) => "overset",
            Self::SpineSafety(_) => "spine_safety",
            Self::ResourceFailure(_) => "resource_failure",
            Self::RenderFailed(_) => "render_failed",
            Self::ExportFailed(_) => "export_failed",
        }
    }
}

pub struct CoverWorkflow {
    inspector: Arc<dyn DesignCraftInspector>,
    preflight: Arc<dyn DesignCraftPreflightAccess>,
    front: Arc<dyn DesignCraftFrontRenderer>,
    wrap: Arc<dyn DesignCraftWrapRenderer>,
}

struct LoadedTemplate {
    config: CoverConfig,
    template: PathBuf,
    inspection: DesignCraftInspection,
    baseline: TemplateBaseline,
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
        let loaded = self.load_template(book_path)?;
        std::fs::create_dir_all(work_dir)
            .map_err(|error| CoverWorkflowError::RenderFailed(error.to_string()))?;
        let raw = work_dir.join("front-bleed.png");
        let render = self
            .front
            .render_front_png(&loaded.template, &raw, merge, PREVIEW_SCALE)
            .map_err(designcraft_error)?;
        if !render.merge.missing_images.is_empty() {
            return Err(CoverWorkflowError::ResourceFailure(format!(
                "merged artwork is missing: {}",
                render.merge.missing_images.join(", ")
            )));
        }

        let crop_geometry = calculate_paperback_wrap(&PaperbackWrapSpec {
            trim: loaded.config.print_setup.trim_mm,
            bleed: loaded.config.print_setup.bleed_mm,
            fold_safety_mm: 0.0,
            minimum_spine_lettering_mm: 0.0,
            binding: PaperbackBinding::PerfectBound,
            spine: SpineWidth::Direct {
                width_mm: loaded.baseline.spine_width_mm,
            },
        })
        .map_err(geometry_error)?;
        let crop = front_trim_crop(&crop_geometry, PREVIEW_SCALE)
            .ok_or_else(|| CoverWorkflowError::RenderFailed("preview scale is zero".to_string()))?;
        let image = image::open(&raw)
            .map_err(|error| CoverWorkflowError::RenderFailed(error.to_string()))?;
        let cropped = image.crop_imm(crop.x, crop.y, crop.width, crop.height);
        let output = work_dir.join("front.png");
        cropped
            .save(&output)
            .map_err(|error| CoverWorkflowError::RenderFailed(error.to_string()))?;

        Ok(CoverPreview {
            path: output,
            width_px: crop.width,
            height_px: crop.height,
            template_sha256: loaded.config.template.sha256,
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
        file::replace_cover_image(book_path, &preview.path).map_err(resource_error)
    }

    /// Render a gated wrap proof without recording or replacing the last export.
    pub fn preview_wrap(
        &self,
        book_path: &Path,
        merge: &CoverMergeFields,
        page_count: u32,
    ) -> Result<CoverWrapPreview, CoverWorkflowError> {
        let destination = cover_root(book_path)
            .join("previews")
            .join("wrap-preview.pdf");
        self.render_wrap_to(book_path, merge, page_count, &destination)?;
        Ok(CoverWrapPreview { path: destination })
    }

    pub fn export_wrap(
        &self,
        book_path: &Path,
        merge: &CoverMergeFields,
        page_count: u32,
    ) -> Result<CoverExportResult, CoverWorkflowError> {
        let destination = cover_root(book_path).join("exports").join("wrap.pdf");
        let mut config = self.render_wrap_to(book_path, merge, page_count, &destination)?;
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
        save_cover_config(book_path, &config).map_err(resource_error)?;
        Ok(CoverExportResult {
            path: destination,
            freshness: "current",
        })
    }

    fn render_wrap_to(
        &self,
        book_path: &Path,
        merge: &CoverMergeFields,
        page_count: u32,
        destination: &Path,
    ) -> Result<CoverConfig, CoverWorkflowError> {
        if page_count == 0 {
            return Err(CoverWorkflowError::RenderFailed(
                "the interior page count must be greater than zero".to_string(),
            ));
        }
        let loaded = self.load_template(book_path)?;
        let preflight = self
            .preflight
            .preflight_template(&loaded.template)
            .map_err(designcraft_error)?;
        if preflight.errors > 0 {
            return Err(preflight_failure(&preflight));
        }

        let geometry = calculate_paperback_wrap(&PaperbackWrapSpec {
            trim: loaded.config.print_setup.trim_mm,
            bleed: loaded.config.print_setup.bleed_mm,
            fold_safety_mm: loaded.config.print_setup.fold_safety_mm,
            minimum_spine_lettering_mm: loaded.config.print_setup.minimum_spine_lettering_mm,
            binding: loaded.config.print_setup.binding,
            spine: with_page_count(loaded.config.print_setup.spine, page_count),
        })
        .map_err(geometry_error)?;

        let spine_problems = check_spine_frames(
            &geometry,
            &spine_frames_from_facts(&loaded.inspection.facts()),
        );
        if !spine_problems.is_empty() {
            let messages = spine_problems
                .iter()
                .map(|problem| match &problem.kind {
                    SpineFrameProblemKind::LetteringBelowMinimum {
                        spine_width_mm,
                        minimum_mm,
                    } => format!(
                        "{}: spine width {spine_width_mm:.2} mm is below the {minimum_mm:.2} mm lettering minimum",
                        problem.frame
                    ),
                    SpineFrameProblemKind::OutsideSafeArea { .. } => {
                        format!("{}: outside the spine safe area", problem.frame)
                    }
                })
                .collect::<Vec<_>>()
                .join("; ");
            return Err(CoverWorkflowError::SpineSafety(messages));
        }

        let plan = wrap_transform_plan(&loaded.baseline, &geometry);
        let destination_parent = destination.parent().ok_or_else(|| {
            CoverWorkflowError::RenderFailed("wrap destination has no parent folder".to_string())
        })?;
        std::fs::create_dir_all(destination_parent)
            .map_err(|error| CoverWorkflowError::RenderFailed(error.to_string()))?;
        let temporary = destination_parent.join(format!(
            ".{}.tmp-{}.pdf",
            destination
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("wrap"),
            std::process::id()
        ));
        let render = match self.wrap.render_wrap_pdf(
            &loaded.template,
            &temporary,
            merge,
            &loaded.inspection,
            &plan,
        ) {
            Ok(render) => render,
            Err(error) => {
                let _ = std::fs::remove_file(&temporary);
                return Err(designcraft_error(error));
            }
        };

        let blocking: Vec<_> = render
            .warnings
            .iter()
            .filter(|warning| warning.blocks_finished_export())
            .collect();
        if let Some(overset) = blocking
            .iter()
            .find(|warning| warning.kind == DesignCraftWrapWarningKind::Overset)
        {
            let _ = std::fs::remove_file(&temporary);
            return Err(CoverWorkflowError::Overset(overset.message.clone()));
        }
        if let Some(resource) = blocking.first() {
            let _ = std::fs::remove_file(&temporary);
            return Err(CoverWorkflowError::ResourceFailure(
                resource.message.clone(),
            ));
        }
        if !render.validation.valid {
            let _ = std::fs::remove_file(&temporary);
            return Err(CoverWorkflowError::ExportFailed(
                render
                    .validation
                    .issues
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "PDF validation failed".to_string()),
            ));
        }
        std::fs::rename(&temporary, destination)
            .map_err(|error| CoverWorkflowError::RenderFailed(error.to_string()))?;
        Ok(loaded.config)
    }

    fn load_template(&self, book_path: &Path) -> Result<LoadedTemplate, CoverWorkflowError> {
        let config = load_cover_config(book_path)
            .map_err(resource_error)?
            .ok_or(CoverWorkflowError::MissingTemplate)?;
        let candidate = file::get_book_folder(book_path).join(&config.template.path);
        if !candidate.is_file() {
            return Err(CoverWorkflowError::MissingTemplate);
        }
        let template = verified_template(book_path, &config.template).map_err(template_error)?;
        let inspection = self
            .inspector
            .inspect_template(&template)
            .map_err(template_error)?;
        let baseline = read_template_baseline(
            config.print_setup.trim_mm,
            inspection.page_width_pt,
            inspection.page_height_pt,
            &inspection.fold_guides_x_pt,
        )
        .map_err(template_error)?;
        if let Some(problem) =
            check_template_conformance(&inspection.facts(), config.print_setup.trim_mm).first()
        {
            return Err(CoverWorkflowError::UnreadableTemplate(problem.to_string()));
        }
        Ok(LoadedTemplate {
            config,
            template,
            inspection,
            baseline,
        })
    }
}

fn resource_error(error: impl std::fmt::Display) -> CoverWorkflowError {
    CoverWorkflowError::ResourceFailure(error.to_string())
}

fn template_error(error: impl std::fmt::Display) -> CoverWorkflowError {
    CoverWorkflowError::UnreadableTemplate(error.to_string())
}

fn designcraft_error(error: IrieBookError) -> CoverWorkflowError {
    match error {
        IrieBookError::DesignCraftUnavailable(message) => {
            CoverWorkflowError::MissingExecutable(message)
        }
        IrieBookError::DesignCraftTemplate(message) => {
            CoverWorkflowError::UnreadableTemplate(message)
        }
        IrieBookError::DesignCraftMerge(message)
            if message.contains("merged artwork is missing") =>
        {
            CoverWorkflowError::ResourceFailure(message)
        }
        IrieBookError::CoverStorage(message) => CoverWorkflowError::ResourceFailure(message),
        other => CoverWorkflowError::RenderFailed(other.to_string()),
    }
}

fn geometry_error(error: PrintCoverError) -> CoverWorkflowError {
    match error {
        PrintCoverError::FoldSafetyExceedsSpine
        | PrintCoverError::InvalidSpineWidth
        | PrintCoverError::InvalidThickness
        | PrintCoverError::InvalidCaliper
        | PrintCoverError::InvalidAllowance
        | PrintCoverError::InvalidPageCount => CoverWorkflowError::SpineSafety(error.to_string()),
        other => CoverWorkflowError::RenderFailed(other.to_string()),
    }
}

fn preflight_failure(
    preflight: &crate::resource_access::designcraft::DesignCraftPreflight,
) -> CoverWorkflowError {
    let issue = preflight
        .issues
        .iter()
        .find(|issue| issue.severity.eq_ignore_ascii_case("error"));
    let Some(issue) = issue else {
        return CoverWorkflowError::RenderFailed(format!(
            "DesignCraft preflight reports {} error(s)",
            preflight.errors
        ));
    };
    let kind = issue.kind.to_ascii_lowercase();
    if kind.contains("overset") {
        CoverWorkflowError::Overset(issue.message.clone())
    } else if kind.contains("font")
        || kind.contains("link")
        || kind.contains("resource")
        || kind.contains("image")
    {
        CoverWorkflowError::ResourceFailure(issue.message.clone())
    } else {
        CoverWorkflowError::RenderFailed(issue.message.clone())
    }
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
