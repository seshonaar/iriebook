//! Cover workflow manager: ebook front preview/adoption and paperback wrap export.
//!
//! The manager loads book-local settings, verifies the template, asks the engine for
//! neutral geometry and a transform plan, and injects only the DesignCraft capabilities
//! each operation needs. Adoption and export stay explicit.

use crate::engines::barcode as barcode_engine;
use crate::engines::cover_measurements::{CoverMeasurementInput, render_cover_measurements};
use crate::engines::print_cover::{
    authored_template_baseline, calculate_paperback_wrap, check_image_slots, check_spine_frames,
    check_template_conformance, fit_spine_frames, front_trim_crop, rendered_bleed_mm,
    spine_frames_from_facts, wrap_transform_plan,
};
use crate::engines::printed_edges::printed_edges_plan;
use crate::managers::printed_edges::{
    PrintedEdgesExport, PrintedEdgesRequest, printed_edges_preview_destination,
};
use crate::resource_access::barcode::BarcodeRenderer;
use crate::resource_access::cover_artifacts;
use crate::resource_access::cover_artwork::{self, StagedArtwork};
use crate::resource_access::cover_store::{
    commit_wrap_export_with_measurements, load_cover_config, load_cover_state, save_cover_config,
};
use crate::resource_access::design_library::{CoverDesignLibrary, StagedDesign};
use crate::resource_access::designcraft::{
    DesignCraftFrontRenderer, DesignCraftInspection, DesignCraftInspector, DesignCraftPreflight,
    DesignCraftPreflightAccess, DesignCraftWrapRenderer, DesignCraftWrapWarningKind,
};
use crate::resource_access::edge_artwork;
use crate::resource_access::file;
use crate::utilities::cover_metadata::CoverMergeFields;
use crate::utilities::cover_storage::{
    CoverConfig, CoverDesignRef, CoverExportSnapshot, CoverLastExport, CoverMetadataSnapshot,
    CoverPrintSetup, CoverState, cover_measurements_path, cover_wrap_path,
};
use crate::utilities::cover_template::front_artwork;
use crate::utilities::error::IrieBookError;
use crate::utilities::isbn::Isbn;
use crate::utilities::print_cover::{
    Bleed, InteriorFacts, PaperTrim, PaperbackBinding, PaperbackWrapGeometry, PaperbackWrapSpec,
    PrintCoverError, SpineFrameProblemKind, SpineWidth, TemplateBaseline,
};
use crate::utilities::types::PdfPageProfile;
use crate::utilities::wrap_pdf_standard::WrapPdfStandard;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;

const PREVIEW_SCALE: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverPreview {
    pub path: PathBuf,
    pub width_px: u32,
    pub height_px: u32,
    pub design_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverWrapPreview {
    pub path: PathBuf,
    /// `Some` only when the full wrap and all three edge pictures existed and
    /// the disposable edge proof rendered. Never recorded as the export.
    pub printed_edges: Option<PathBuf>,
    /// Set when the edge proof was requested but could not be produced.
    pub printed_edges_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverExportResult {
    pub path: PathBuf,
    /// `Some` only when the three edge pictures existed and the edge export
    /// succeeded. Edges are best-effort, so the wrap is still exported when
    /// this is `None`.
    pub printed_edges: Option<PathBuf>,
    /// Set when edges were requested but could not be produced.
    pub printed_edges_error: Option<String>,
}

/// First implementation of the interior-facts port: the caller resolves the
/// final page count (the panel prefers the profile's generated PDF), and this
/// source validates it into the trim/page pair the engine consumes. A PDF
/// reader inside the port would first need book and profile context in the
/// signature.
pub trait InteriorFactsSource: Send + Sync {
    fn facts(&self, trim: PaperTrim, page_count: Option<u32>) -> Result<InteriorFacts, String>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct OperatorInteriorFacts;

impl InteriorFactsSource for OperatorInteriorFacts {
    fn facts(&self, trim: PaperTrim, page_count: Option<u32>) -> Result<InteriorFacts, String> {
        let page_count =
            page_count.ok_or_else(|| "the final interior page count is required".to_string())?;
        if page_count == 0 {
            return Err("the interior page count must be greater than zero".to_string());
        }
        Ok(InteriorFacts { trim, page_count })
    }
}

#[derive(Debug, Error)]
pub enum CoverWorkflowError {
    #[error("No cover design is chosen")]
    NoDesign,
    #[error("The chosen cover design is missing from the workspace")]
    MissingDesign,
    #[error("Cover design cannot be used: {0}")]
    InvalidDesign(String),
    #[error("The book has no cover picture to render")]
    MissingArtwork,
    #[error("A cover design with that name already exists")]
    DesignExists,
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
    #[error("Cover export conflict: {0}")]
    ExportConflict(String),
}

impl CoverWorkflowError {
    /// Stable code consumed by the desktop error surface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoDesign => "no_design",
            Self::MissingDesign => "missing_design",
            Self::InvalidDesign(_) => "invalid_design",
            Self::MissingArtwork => "missing_artwork",
            Self::DesignExists => "design_exists",
            Self::MissingExecutable(_) => "missing_executable",
            Self::Overset(_) => "overset",
            Self::SpineSafety(_) => "spine_safety",
            Self::ResourceFailure(_) => "resource_failure",
            Self::RenderFailed(_) => "render_failed",
            Self::ExportFailed(_) => "export_failed",
            Self::ExportConflict(_) => "export_conflict",
        }
    }
}

pub struct CoverWorkflow {
    inspector: Arc<dyn DesignCraftInspector>,
    preflight: Arc<dyn DesignCraftPreflightAccess>,
    front: Arc<dyn DesignCraftFrontRenderer>,
    wrap: Arc<dyn DesignCraftWrapRenderer>,
    barcode: Arc<dyn BarcodeRenderer>,
    interior_facts: Arc<dyn InteriorFactsSource>,
    printed_edges: Arc<dyn PrintedEdgesExport>,
    workspace: PathBuf,
}

struct RenderedWrap {
    state: CoverState,
    interior: InteriorFacts,
    temporary: PathBuf,
    design_sha256: String,
    front_artwork_sha256: String,
    wrap_artwork_sha256: String,
    geometry: PaperbackWrapGeometry,
    baseline: TemplateBaseline,
}

struct LoadedDesign {
    state: CoverState,
    _staging: tempfile::TempDir,
    staged: StagedDesign,
    artwork: StagedArtwork,
    inspection: DesignCraftInspection,
    baseline: TemplateBaseline,
}

impl CoverWorkflow {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        inspector: Arc<dyn DesignCraftInspector>,
        preflight: Arc<dyn DesignCraftPreflightAccess>,
        front: Arc<dyn DesignCraftFrontRenderer>,
        wrap: Arc<dyn DesignCraftWrapRenderer>,
        barcode: Arc<dyn BarcodeRenderer>,
        interior_facts: Arc<dyn InteriorFactsSource>,
        printed_edges: Arc<dyn PrintedEdgesExport>,
        workspace: PathBuf,
    ) -> Self {
        Self {
            inspector,
            preflight,
            front,
            wrap,
            barcode,
            interior_facts,
            printed_edges,
            workspace,
        }
    }

    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    pub fn preview_ebook_front(
        &self,
        book_path: &Path,
        merge: &CoverMergeFields,
    ) -> Result<CoverPreview, CoverWorkflowError> {
        let loaded = self.load_design(book_path)?;
        let mut merge = merge.clone();
        merge.front_artwork = loaded.artwork.front.clone();
        merge.wrap_artwork = loaded.artwork.wrap.clone();
        let work_dir = cover_artifacts::preview_dir(book_path).map_err(resource_error)?;
        let raw = work_dir.join("front-bleed.png");
        let render = self
            .front
            .render_front_png(&loaded.staged.path, &raw, &merge, PREVIEW_SCALE)
            .map_err(designcraft_error)?;
        if !render.merge.missing_images.is_empty() {
            return Err(CoverWorkflowError::ResourceFailure(format!(
                "merged artwork is missing: {}",
                render
                    .merge
                    .missing_images
                    .iter()
                    .map(|image| image.label())
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }

        let crop_geometry = calculate_paperback_wrap(&PaperbackWrapSpec {
            trim: loaded.baseline.trim,
            bleed: Bleed::all(rendered_bleed_mm(
                render.width_px,
                loaded.inspection.page_width_pt,
                PREVIEW_SCALE,
            )),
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
        let output = work_dir.join("front.png");
        cover_artifacts::crop_front(&raw, &output, crop)
            .map_err(|error| CoverWorkflowError::RenderFailed(error.to_string()))?;
        cover_artifacts::write_preview_record(
            book_path,
            &loaded.staged.sha256,
            &loaded.artwork.front_sha256,
            &CoverMetadataSnapshot::from(&merge).digest(),
        )
        .map_err(resource_error)?;

        Ok(CoverPreview {
            path: output,
            width_px: crop.width,
            height_px: crop.height,
            design_sha256: loaded.staged.sha256,
        })
    }

    /// Adopt exactly the preview the operator saw, through the existing cover
    /// replacement boundary. This never re-renders.
    pub fn adopt_ebook_front(
        &self,
        book_path: &Path,
        preview_path: &Path,
    ) -> Result<PathBuf, CoverWorkflowError> {
        let preview = cover_artifacts::verified_front_preview(book_path, preview_path)
            .map_err(resource_error)?;
        file::replace_cover_image(book_path, &preview).map_err(resource_error)
    }

    /// Adopt approved in-memory bytes, avoiding a second read of a mutable preview.
    pub fn adopt_ebook_front_bytes(
        &self,
        book_path: &Path,
        bytes: &[u8],
    ) -> Result<PathBuf, CoverWorkflowError> {
        file::replace_cover_image_from_bytes(book_path, bytes).map_err(resource_error)
    }

    /// Render a gated wrap proof without recording or replacing the last export.
    pub fn preview_wrap(
        &self,
        book_path: &Path,
        merge: &CoverMergeFields,
        page_count: Option<u32>,
    ) -> Result<CoverWrapPreview, CoverWorkflowError> {
        self.preview_wrap_for(book_path, merge, page_count, None)
    }

    pub fn preview_wrap_for(
        &self,
        book_path: &Path,
        merge: &CoverMergeFields,
        page_count: Option<u32>,
        profile: Option<PdfPageProfile>,
    ) -> Result<CoverWrapPreview, CoverWorkflowError> {
        let destination = match profile {
            Some(profile) => cover_artifacts::profile_wrap_dir(book_path, profile, true),
            None => cover_artifacts::preview_dir(book_path),
        }
        .map_err(resource_error)?
        .join("wrap-preview.pdf");
        let rendered = self.render_wrap_to(book_path, merge, page_count, &destination, profile)?;
        if let Err(error) =
            cover_artifacts::publish_generated(book_path, &rendered.temporary, &destination)
        {
            cover_artifacts::discard(&rendered.temporary);
            return Err(resource_error(error));
        }
        let (printed_edges, printed_edges_error) = self.preview_printed_edges(
            book_path,
            profile,
            &rendered.state.config,
            &rendered.geometry,
            merge,
            &rendered.design_sha256,
            rendered.interior.page_count,
        );
        Ok(CoverWrapPreview {
            path: destination,
            printed_edges,
            printed_edges_error,
        })
    }

    pub fn export_wrap(
        &self,
        book_path: &Path,
        merge: &CoverMergeFields,
        page_count: Option<u32>,
    ) -> Result<CoverExportResult, CoverWorkflowError> {
        self.export_wrap_for(book_path, merge, page_count, None)
    }

    pub fn export_wrap_for(
        &self,
        book_path: &Path,
        merge: &CoverMergeFields,
        page_count: Option<u32>,
        profile: Option<PdfPageProfile>,
    ) -> Result<CoverExportResult, CoverWorkflowError> {
        let destination = match profile {
            Some(profile) => cover_artifacts::profile_wrap_dir(book_path, profile, false),
            None => cover_artifacts::export_dir(book_path),
        }
        .map_err(resource_error)?
        .join("wrap.pdf");
        let RenderedWrap {
            mut state,
            interior,
            temporary,
            design_sha256,
            front_artwork_sha256,
            wrap_artwork_sha256,
            geometry,
            baseline,
        } = self.render_wrap_to(book_path, merge, page_count, &destination, profile)?;
        let expected = state.clone();
        let setup = match profile {
            Some(profile) => state
                .config
                .pdf_profiles
                .get(&profile)
                .expect("rendered profile setup")
                .print_setup
                .clone(),
            None => state.config.print_setup.clone(),
        };
        match profile {
            Some(profile) => {
                let wrap = state
                    .config
                    .pdf_profiles
                    .get_mut(&profile)
                    .expect("rendered profile setup");
                wrap.interior_page_count = Some(interior.page_count);
            }
            None => state.config.interior_page_count = Some(interior.page_count),
        }
        let exported_at = chrono::Utc::now().to_rfc3339();
        let snapshot = CoverExportSnapshot::from_inputs(
            &setup,
            &design_sha256,
            &front_artwork_sha256,
            &wrap_artwork_sha256,
            interior.page_count,
            CoverMetadataSnapshot::from(merge),
        );
        let export_path = cover_wrap_path(profile);
        let measurements_path = cover_measurements_path(profile);
        let printed_edges_plan = edge_pictures_ready(book_path)
            .then(|| printed_edges_plan(&geometry).map_err(|error| error.to_string()));
        let measurements = render_cover_measurements(&CoverMeasurementInput {
            exported_at: &exported_at,
            export_path: &export_path,
            measurements_path: &measurements_path,
            profile,
            design_name: &state.config.design.name,
            setup: &snapshot.setup,
            page_count: interior.page_count,
            geometry: &geometry,
            baseline: &baseline,
            metadata: &snapshot.metadata,
            pdf_standard: WrapPdfStandard::CURRENT,
            design_sha256: &design_sha256,
            front_artwork_sha256: &front_artwork_sha256,
            wrap_artwork_sha256: &wrap_artwork_sha256,
            printed_edges: printed_edges_plan.as_ref(),
        });
        let last_export = CoverLastExport {
            path: export_path,
            exported_at,
            snapshot,
        };
        match profile {
            Some(profile) => {
                state
                    .receipts
                    .pdf_profiles
                    .entry(profile)
                    .or_default()
                    .last_export = Some(last_export);
            }
            None => state.receipts.last_export = Some(last_export),
        }
        if let Err(error) = commit_wrap_export_with_measurements(
            book_path,
            &temporary,
            &destination,
            &expected,
            &state,
            measurements.as_bytes(),
        ) {
            cover_artifacts::discard(&temporary);
            return Err(commit_error(error));
        }
        let (printed_edges, printed_edges_error) = self.export_printed_edges(
            book_path,
            profile,
            &state.config,
            &geometry,
            merge,
            &design_sha256,
            interior.page_count,
        );
        Ok(CoverExportResult {
            path: destination,
            printed_edges,
            printed_edges_error,
        })
    }

    /// Best-effort edge export: the wrap is already committed, so a failure is
    /// reported instead of rolled back. `None` on both sides means the book did
    /// not ask for edges (no full wrap picture, or not all three edge pictures).
    #[allow(clippy::too_many_arguments)]
    fn export_printed_edges(
        &self,
        book_path: &Path,
        profile: Option<PdfPageProfile>,
        config: &CoverConfig,
        geometry: &PaperbackWrapGeometry,
        merge: &CoverMergeFields,
        design_sha256: &str,
        page_count: u32,
    ) -> (Option<PathBuf>, Option<String>) {
        if !edge_pictures_ready(book_path) {
            return (None, None);
        }
        match self.printed_edges.export(PrintedEdgesRequest {
            book_path,
            profile,
            geometry,
            setup: edge_setup(config, profile),
            merge,
            design_sha256,
            page_count,
        }) {
            Ok(export) => (Some(export.path), None),
            Err(error) => (None, Some(error.to_string())),
        }
    }

    /// The proof "Generate wrap" shows beside the wrap preview. It renders the
    /// same pages as the export but never publishes or records them, so a
    /// proof can never masquerade as the book's edge artifact.
    #[allow(clippy::too_many_arguments)]
    fn preview_printed_edges(
        &self,
        book_path: &Path,
        profile: Option<PdfPageProfile>,
        config: &CoverConfig,
        geometry: &PaperbackWrapGeometry,
        merge: &CoverMergeFields,
        design_sha256: &str,
        page_count: u32,
    ) -> (Option<PathBuf>, Option<String>) {
        let destination = match printed_edges_preview_destination(book_path, profile) {
            Ok(path) => path,
            Err(error) => return (None, Some(error.to_string())),
        };
        if !edge_pictures_ready(book_path) {
            // Drop a proof left over from a previous, complete set so the panel
            // never offers edges the book no longer has.
            cover_artifacts::discard(&destination);
            return (None, None);
        }
        match self.printed_edges.preview(
            PrintedEdgesRequest {
                book_path,
                profile,
                geometry,
                setup: edge_setup(config, profile),
                merge,
                design_sha256,
                page_count,
            },
            &destination,
        ) {
            Ok(preview) => (Some(preview.path), None),
            Err(error) => (None, Some(error.to_string())),
        }
    }

    fn render_wrap_to(
        &self,
        book_path: &Path,
        merge: &CoverMergeFields,
        page_count: Option<u32>,
        destination: &Path,
        profile: Option<PdfPageProfile>,
    ) -> Result<RenderedWrap, CoverWorkflowError> {
        let loaded = self.load_design(book_path)?;
        let print_setup = match profile {
            Some(profile) => {
                &loaded
                    .state
                    .config
                    .pdf_profiles
                    .get(&profile)
                    .ok_or_else(|| {
                        CoverWorkflowError::RenderFailed(format!(
                            "Save the {} print setup first",
                            profile.label()
                        ))
                    })?
                    .print_setup
            }
            None => &loaded.state.config.print_setup,
        };
        let interior = self
            .interior_facts
            .facts(print_setup.trim_mm, page_count)
            .map_err(CoverWorkflowError::RenderFailed)?;
        if !trim_agrees(interior.trim, print_setup.trim_mm) {
            return Err(CoverWorkflowError::RenderFailed(format!(
                "interior trim {:.2} × {:.2} mm does not agree with the saved cover trim {:.2} × {:.2} mm",
                interior.trim.width_mm,
                interior.trim.height_mm,
                print_setup.trim_mm.width_mm,
                print_setup.trim_mm.height_mm,
            )));
        }
        let preflight = self
            .preflight
            .preflight_template(&loaded.staged.path)
            .map_err(designcraft_error)?;
        if let Some(error) = preflight_failure(&preflight) {
            return Err(error);
        }

        let geometry = calculate_paperback_wrap(&PaperbackWrapSpec {
            trim: interior.trim,
            bleed: print_setup.bleed_mm,
            fold_safety_mm: print_setup.fold_safety_mm,
            minimum_spine_lettering_mm: print_setup.minimum_spine_lettering_mm,
            binding: print_setup.binding,
            spine: print_setup.spine_for_page_count(interior.page_count),
        })
        .map_err(geometry_error)?;

        let plan = wrap_transform_plan(
            &loaded.baseline,
            &geometry,
            &loaded.inspection.panels,
            front_artwork(&loaded.inspection.panels),
        )
        .map_err(geometry_error)?;
        let mut spine_frames = spine_frames_from_facts(&loaded.inspection.facts());
        fit_spine_frames(&mut spine_frames, &plan);
        let spine_problems = check_spine_frames(&geometry, &spine_frames);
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
                    SpineFrameProblemKind::OutsideSafeArea { overflow } => format!(
                        "{}: outside the spine safe area (spine {:.2} mm, overflow {:.2}/{:.2}/{:.2}/{:.2} mm)",
                        problem.frame,
                        geometry.spine_width_mm,
                        overflow.left_mm,
                        overflow.top_mm,
                        overflow.right_mm,
                        overflow.bottom_mm,
                    ),
                })
                .collect::<Vec<_>>()
                .join("; ");
            return Err(CoverWorkflowError::SpineSafety(messages));
        }

        let (front_artwork, wrap_artwork) = cover_artwork::wrap_pictures(
            print_setup.use_front_artwork_on_wrap,
            loaded.artwork.front.as_ref(),
            loaded.artwork.wrap.as_ref(),
        );
        let (front_artwork, wrap_artwork) = (front_artwork.cloned(), wrap_artwork.cloned());
        let front_artwork_sha256 = front_artwork
            .as_ref()
            .map(|_| loaded.artwork.front_sha256.clone())
            .unwrap_or_default();
        let wrap_artwork_sha256 = wrap_artwork
            .as_ref()
            .map(|_| loaded.artwork.wrap_sha256.clone())
            .unwrap_or_default();
        let mut merge = merge.clone();
        merge.front_artwork = front_artwork;
        merge.wrap_artwork = wrap_artwork;

        // The barcode is a wrap-only render input. Its tempdir lives until the
        // renderer has read the PNG and written the PDF; nothing about it is
        // stored as book data. Create it only when an ISBN exists.
        let _barcode_guard = match merge.isbn.clone() {
            Some(display) => {
                let directory = tempfile::Builder::new()
                    .prefix("iriebook-isbn-barcode-")
                    .tempdir()
                    .map_err(|error| {
                        CoverWorkflowError::RenderFailed(format!(
                            "could not prepare the ISBN barcode: {error}"
                        ))
                    })?;
                let isbn = Isbn::parse(&display).map_err(|error| {
                    CoverWorkflowError::RenderFailed(format!(
                        "metadata ISBN {display:?} is not usable: {error}"
                    ))
                })?;
                let path = directory.path().join("isbn-barcode.png");
                let tile = barcode_engine::tile_from_isbn(&isbn);
                self.barcode.render_tile(&tile, &path).map_err(|error| {
                    CoverWorkflowError::RenderFailed(format!(
                        "could not render the ISBN barcode: {error}"
                    ))
                })?;
                merge.isbn_barcode = Some(path);
                Some(directory)
            }
            None => None,
        };

        let temporary =
            cover_artifacts::temporary_sibling(book_path, destination).map_err(resource_error)?;
        let render = match self.wrap.render_wrap_pdf(
            &loaded.staged.path,
            &temporary,
            &merge,
            &loaded.inspection,
            &plan,
        ) {
            Ok(render) => render,
            Err(error) => {
                cover_artifacts::discard(&temporary);
                return Err(designcraft_error(error));
            }
        };

        if render.overset_stories > 0 {
            cover_artifacts::discard(&temporary);
            let detail = if render.overset_details.is_empty() {
                format!(
                    "{} merged story(ies) do not fit the cover",
                    render.overset_stories
                )
            } else {
                render.overset_details.join("; ")
            };
            return Err(CoverWorkflowError::Overset(detail));
        }
        let blocking: Vec<_> = render
            .warnings
            .iter()
            .filter(|warning| {
                matches!(
                    warning.kind,
                    DesignCraftWrapWarningKind::Overset | DesignCraftWrapWarningKind::Resource
                )
            })
            .collect();
        if let Some(overset) = blocking
            .iter()
            .find(|warning| warning.kind == DesignCraftWrapWarningKind::Overset)
        {
            cover_artifacts::discard(&temporary);
            return Err(CoverWorkflowError::Overset(overset.message.clone()));
        }
        if let Some(resource) = blocking.first() {
            cover_artifacts::discard(&temporary);
            return Err(CoverWorkflowError::ResourceFailure(
                resource.message.clone(),
            ));
        }
        if !render.validation.valid {
            cover_artifacts::discard(&temporary);
            return Err(CoverWorkflowError::ExportFailed(
                render
                    .validation
                    .issues
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "PDF validation failed".to_string()),
            ));
        }
        Ok(RenderedWrap {
            state: loaded.state,
            interior,
            temporary,
            design_sha256: loaded.staged.sha256,
            front_artwork_sha256,
            wrap_artwork_sha256,
            geometry,
            baseline: loaded.baseline,
        })
    }

    fn load_design(&self, book_path: &Path) -> Result<LoadedDesign, CoverWorkflowError> {
        let state = load_cover_state(book_path)
            .map_err(resource_error)?
            .ok_or(CoverWorkflowError::NoDesign)?;
        let library = CoverDesignLibrary::new(&self.workspace);
        if !library.exists(&state.config.design.name) {
            return Err(CoverWorkflowError::MissingDesign);
        }
        let staging = tempfile::Builder::new()
            .prefix("iriebook-design-")
            .tempdir()
            .map_err(resource_error)?;
        let staged = library
            .stage(&state.config.design.name, staging.path())
            .map_err(design_error)?;
        let artwork =
            cover_artwork::stage(book_path, &staging.path().join("artwork")).map_err(|error| {
                match error {
                    IrieBookError::CoverArtwork(_) => CoverWorkflowError::MissingArtwork,
                    other => resource_error(other),
                }
            })?;
        let inspection = self
            .inspector
            .inspect_template(&staged.path)
            .map_err(design_inspection_error)?;
        let facts = inspection.facts();
        let baseline = authored_template_baseline(&facts).map_err(design_error)?;
        let checks = check_template_conformance(&facts, baseline.trim);
        let slots = check_image_slots(&facts);
        if let Some(problem) = checks.first().or_else(|| slots.first()) {
            return Err(CoverWorkflowError::InvalidDesign(problem.to_string()));
        }
        Ok(LoadedDesign {
            state,
            _staging: staging,
            staged,
            artwork,
            inspection,
            baseline,
        })
    }

    /// Import a DesignCraft file into the workspace library after validating it.
    ///
    /// Validation uses the adapter, so it lives here rather than in the
    /// renderer-free lifecycle manager.
    pub fn import_design(&self, source: &Path, name: &str) -> Result<(), CoverWorkflowError> {
        let bytes = std::fs::read(source).map_err(|error| {
            CoverWorkflowError::InvalidDesign(format!(
                "{} cannot be read: {error}",
                source.display()
            ))
        })?;
        let staging = tempfile::Builder::new()
            .prefix("iriebook-design-import-")
            .tempdir()
            .map_err(resource_error)?;
        let staged = staging.path().join(format!("{name}.designcraft"));
        std::fs::write(&staged, &bytes).map_err(resource_error)?;
        let inspection = self
            .inspector
            .inspect_template(&staged)
            .map_err(design_inspection_error)?;
        let facts = inspection.facts();
        let baseline = authored_template_baseline(&facts).map_err(design_error)?;
        let checks = check_template_conformance(&facts, baseline.trim);
        let slots = check_image_slots(&facts);
        if let Some(problem) = checks.first().or_else(|| slots.first()) {
            return Err(CoverWorkflowError::InvalidDesign(problem.to_string()));
        }
        CoverDesignLibrary::new(&self.workspace)
            .write_new(name, &bytes)
            .map_err(|error| {
                if error.to_string().contains("already exists") {
                    CoverWorkflowError::DesignExists
                } else {
                    design_error(error)
                }
            })
    }

    /// Associate a workspace design with the book after validating it.
    ///
    /// The digest is the staged copy the next render will read, so a design
    /// that changes after this call simply reads as stale.
    pub fn associate_design(
        &self,
        book_path: &Path,
        name: &str,
    ) -> Result<CoverConfig, CoverWorkflowError> {
        let library = CoverDesignLibrary::new(&self.workspace);
        if !library.exists(name) {
            return Err(CoverWorkflowError::MissingDesign);
        }
        let staging = tempfile::Builder::new()
            .prefix("iriebook-design-")
            .tempdir()
            .map_err(resource_error)?;
        let staged = library.stage(name, staging.path()).map_err(design_error)?;
        let inspection = self
            .inspector
            .inspect_template(&staged.path)
            .map_err(design_inspection_error)?;
        let facts = inspection.facts();
        let baseline = authored_template_baseline(&facts).map_err(design_error)?;
        let checks = check_template_conformance(&facts, baseline.trim);
        let slots = check_image_slots(&facts);
        if let Some(problem) = checks.first().or_else(|| slots.first()) {
            return Err(CoverWorkflowError::InvalidDesign(problem.to_string()));
        }
        let mut config = load_cover_config(book_path)
            .map_err(resource_error)?
            .unwrap_or_else(|| {
                CoverConfig::new(
                    CoverDesignRef {
                        name: name.to_string(),
                        sha256: staged.sha256.clone(),
                    },
                    CoverPrintSetup::for_authored_design(baseline.trim, baseline.spine_width_mm),
                )
            });
        config.design = CoverDesignRef {
            name: name.to_string(),
            sha256: staged.sha256.clone(),
        };
        save_cover_config(book_path, &config).map_err(resource_error)?;
        Ok(config)
    }
}

/// Edges need a full wrap picture plus all three edge pictures; a partial set
/// is not a smaller edge job, it is no edge job.
fn edge_pictures_ready(book_path: &Path) -> bool {
    cover_artwork::resolve(book_path).wrap.is_some()
        && edge_artwork::resolve(book_path).all_present()
}

fn edge_setup(config: &CoverConfig, profile: Option<PdfPageProfile>) -> &CoverPrintSetup {
    match profile {
        Some(profile) => {
            &config
                .pdf_profiles
                .get(&profile)
                .expect("rendered profile setup")
                .print_setup
        }
        None => &config.print_setup,
    }
}

fn trim_agrees(left: PaperTrim, right: PaperTrim) -> bool {
    (left.width_mm - right.width_mm).abs() < 1e-6 && (left.height_mm - right.height_mm).abs() < 1e-6
}

fn resource_error(error: impl std::fmt::Display) -> CoverWorkflowError {
    CoverWorkflowError::ResourceFailure(error.to_string())
}

fn commit_error(error: IrieBookError) -> CoverWorkflowError {
    match error {
        IrieBookError::CoverExportConflict(message) => CoverWorkflowError::ExportConflict(message),
        other => resource_error(other),
    }
}

fn design_error(error: impl std::fmt::Display) -> CoverWorkflowError {
    CoverWorkflowError::InvalidDesign(error.to_string())
}

fn design_inspection_error(error: IrieBookError) -> CoverWorkflowError {
    match error {
        IrieBookError::DesignCraftUnavailable(message) => {
            CoverWorkflowError::MissingExecutable(message)
        }
        other => CoverWorkflowError::InvalidDesign(other.to_string()),
    }
}

fn designcraft_error(error: IrieBookError) -> CoverWorkflowError {
    match error {
        IrieBookError::DesignCraftUnavailable(message) => {
            CoverWorkflowError::MissingExecutable(message)
        }
        IrieBookError::DesignCraftTemplate(message) => CoverWorkflowError::InvalidDesign(message),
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

/// The staged template still carries merge placeholders, so a DesignCraft
/// preflight overset describes the placeholder text, not the merged value. The
/// merged render's own overset check is authoritative; this gate keeps the
/// resource and font faults that the merge cannot repair.
fn preflight_failure(preflight: &DesignCraftPreflight) -> Option<CoverWorkflowError> {
    let issue = preflight
        .issues
        .iter()
        .filter(|issue| issue.severity.eq_ignore_ascii_case("error"))
        .find(|issue| !issue.kind.to_ascii_lowercase().contains("overset"));
    let Some(issue) = issue else {
        return (preflight.issues.is_empty() && preflight.errors > 0).then(|| {
            CoverWorkflowError::RenderFailed(format!(
                "DesignCraft preflight reports {} error(s)",
                preflight.errors
            ))
        });
    };
    let kind = issue.kind.to_ascii_lowercase();
    Some(
        if kind.contains("font")
            || kind.contains("link")
            || kind.contains("resource")
            || kind.contains("image")
        {
            CoverWorkflowError::ResourceFailure(issue.message.clone())
        } else {
            CoverWorkflowError::RenderFailed(issue.message.clone())
        },
    )
}

#[cfg(test)]
#[path = "cover_workflow_tests.rs"]
mod tests;
