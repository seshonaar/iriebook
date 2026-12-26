//! Desktop-facing cover panel view adapter.
//!
//! This layer resolves book metadata, persisted settings, observed cover
//! precedence, and the workflow's typed error codes into one stable view. It
//! does not own rendering, geometry, freshness, or adoption.

use crate::managers::BookUIManager;
use iriebook::engines::print_cover::resolve_spine_width;
use iriebook::managers::cover_workflow::{CoverWorkflow, CoverWorkflowError};
use iriebook::resource_access::cover_artifacts;
use iriebook::resource_access::cover_artwork::{self, ArtworkOrigin, ArtworkSlot};
use iriebook::resource_access::cover_fields;
use iriebook::resource_access::cover_store::{
    self, cover_root, load_cover_config, load_cover_state, save_cover_config,
};
use iriebook::resource_access::design_library::CoverDesignLibrary;
use iriebook::resource_access::edge_artwork;
use iriebook::resource_access::file;
use iriebook::resource_access::pdf_pages;
use iriebook::utilities::cover_effective::{
    CoverPrecedenceFacts, EffectiveCoverProjection, EffectiveEbookCover, project_effective_cover,
};
use iriebook::utilities::cover_field_config::{
    CoverFieldConfig, CoverFieldEdit, CoverFieldFormattingChoice, CoverFieldFormattingToggle,
    STANDARD_COVER_FIELDS, is_standard_cover_field, validate_custom_variable_name,
};
use iriebook::utilities::cover_metadata::CoverMergeFields;
use iriebook::utilities::cover_storage::{
    COVER_MEASUREMENTS_FILENAME, CoverConfig, CoverExportSnapshot, CoverExportState,
    CoverLastExport, CoverMetadataSnapshot, CoverPrintSetup, CoverReceipts, CoverState,
    PrintedEdgesSnapshot, cover_export_state, cover_printed_edges_state,
};
use iriebook::utilities::error::IrieBookError;
use iriebook::utilities::print_cover::{Bleed, PaperTrim, PaperbackBinding, SpineWidth};
use iriebook::utilities::print_defaults;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CoverPanelFailure {
    pub code: String,
    pub message: String,
}

impl CoverPanelFailure {
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

impl From<CoverWorkflowError> for CoverPanelFailure {
    fn from(error: CoverWorkflowError) -> Self {
        Self::new(error.code(), error.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CoverDesignView {
    pub name: String,
    /// Digest recorded when the front preview or adoption was made.
    pub sha256: String,
    /// Digest of the design file now.
    pub current_sha256: String,
    pub stale: bool,
    pub present: bool,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct CoverSetupView {
    pub binding: String,
    pub printer: String,
    pub interior_paper: String,
    pub cover_stock: String,
    pub cover_finish: String,
    pub trim_width_mm: f64,
    pub trim_height_mm: f64,
    pub bleed_mm: f64,
    pub bleed_uniform: bool,
    pub fold_safety_mm: f64,
    pub minimum_spine_lettering_mm: f64,
    pub spine_mode: String,
    pub spine_width_mm: Option<f64>,
    pub thickness_per_page_mm: Option<f64>,
    pub leaf_caliper_mm: Option<f64>,
    pub allowance_mm: Option<f64>,
    pub page_count: Option<u32>,
    pub use_front_artwork_on_wrap: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct CoverLastExportView {
    pub path: String,
    pub measurements_path: Option<String>,
    pub exported_at: String,
    pub pdf_standard: String,
    pub page_count: u32,
    pub binding: String,
    pub printer: String,
    pub interior_paper: String,
    pub cover_stock: String,
    pub cover_finish: String,
    pub trim_width_mm: f64,
    pub trim_height_mm: f64,
    pub spine_mode: String,
    pub spine_width_mm: Option<f64>,
    pub design_sha256: String,
    pub metadata_title: String,
    pub metadata_author: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CoverArtworkFileView {
    pub path: String,
    pub file_name: String,
    pub width_px: u32,
    pub height_px: u32,
    pub byte_size: u32,
    /// Modification stamp the panel appends to the picture URL, so replacing a
    /// picture at the same path refreshes the tile instead of a cached bitmap.
    pub revision: String,
    /// True when `cover.jpg` is standing in for an absent raw front.
    pub fallback: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CoverArtworkView {
    pub front: Option<CoverArtworkFileView>,
    pub wrap: Option<CoverArtworkFileView>,
    pub edge_top: Option<CoverArtworkFileView>,
    pub edge_side: Option<CoverArtworkFileView>,
    pub edge_bottom: Option<CoverArtworkFileView>,
}

/// The pictures a book owns; distinct from the effective `cover.jpg`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CoverArtworkSlot {
    Front,
    Wrap,
    EdgeTop,
    EdgeSide,
    EdgeBottom,
}

impl From<CoverArtworkSlot> for ArtworkSlot {
    fn from(slot: CoverArtworkSlot) -> Self {
        match slot {
            CoverArtworkSlot::Front => ArtworkSlot::Front,
            CoverArtworkSlot::Wrap => ArtworkSlot::Wrap,
            CoverArtworkSlot::EdgeTop => ArtworkSlot::EdgeTop,
            CoverArtworkSlot::EdgeSide => ArtworkSlot::EdgeSide,
            CoverArtworkSlot::EdgeBottom => ArtworkSlot::EdgeBottom,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CoverVariableView {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CoverFieldKind {
    /// One of the core-owned standard bindings, defaulted from metadata/blurb.
    Standard,
    /// A non-standard book-local merge field.
    Custom,
}

/// Core-resolved formatting presentation for one field row. `choice` is the
/// closed legal storage choice; the booleans are display projections computed
/// by core, so presentation never derives toggle state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CoverFieldFormattingView {
    pub choice: CoverFieldFormattingChoice,
    pub markdown: bool,
    pub uppercase: bool,
}

/// One row of the Cover tab field editor. Standard rows show their derived
/// default as a watermark when no override is saved; custom rows have no
/// default. `value` is the saved override or custom text, never the default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CoverFieldRowView {
    pub name: String,
    pub kind: CoverFieldKind,
    pub value: String,
    pub default_value: String,
    pub formatting: CoverFieldFormattingView,
}

/// An explicit user-edited field value and formatting choice returned to the
/// core field save operation. The core classifies the trimmed name against the
/// standard catalog; presentation never supplies a standard/custom mode switch
/// or contradictory formatting flags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CoverFieldInput {
    pub name: String,
    pub value: String,
    pub formatting: CoverFieldFormattingChoice,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct CoverPanelState {
    pub design: Option<CoverDesignView>,
    pub artwork: CoverArtworkView,
    pub setup: Option<CoverSetupView>,
    pub export_state: String,
    pub last_export: Option<CoverLastExportView>,
    /// Editor rows: standard bindings in catalog order with their derived
    /// defaults, then custom variables in name order.
    pub fields: Vec<CoverFieldRowView>,
    /// Core-owned initial formatting for a newly added custom variable row.
    pub new_custom_formatting: CoverFieldFormattingView,
    /// Book-local custom variables in name order.
    pub custom_variables: Vec<CoverVariableView>,
    /// Parser or filesystem failure for the file backing the editor. Empty when
    /// the variables loaded cleanly.
    pub custom_variables_error: Option<String>,
    /// Absolute path of `cover.yaml`, used as a repair escape hatch.
    pub custom_variables_path: String,
    /// Current page count read from the selected profile's generated interior
    /// PDF. `None` when no profile is selected or the PDF is absent/unreadable.
    pub detected_page_count: Option<u32>,
    /// Retained diagnostic: the effective ebook cover precedence. The panel
    /// uses the path below for adoption; this label is not currently displayed.
    pub effective_cover: EffectiveEbookCover,
    /// Effective book-root cover path, when the projection selects it. The
    /// adoption UI consumes this field.
    pub effective_cover_path: Option<String>,
    pub preview_path: Option<String>,
    pub preview_revision: Option<String>,
    /// SHA-256 of the stored front preview, used to adopt exactly what the
    /// operator sees when the preview was rendered in an earlier session.
    pub preview_content_sha256: Option<String>,
    pub preview_stale: bool,
    /// Last wrap preview PDF for the selected profile, when present on disk.
    pub wrap_preview_path: Option<String>,
    pub wrap_preview_revision: Option<String>,
    /// Disposable edge proof written by "Generate wrap", when present on disk.
    pub wrap_edges_preview_path: Option<String>,
    /// Freshness of `printed_edges.pdf` for the selected setup.
    pub printed_edges_state: String,
    /// Absolute path of the edge PDF when it exists on disk.
    pub printed_edges_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct CoverExportView {
    pub panel: CoverPanelState,
    /// Set when the wrap exported but the best-effort edge artwork did not.
    pub printed_edges_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CoverSetupInput {
    pub binding: String,
    pub printer: String,
    pub interior_paper: String,
    pub cover_stock: String,
    pub cover_finish: String,
    pub trim_width_mm: String,
    pub trim_height_mm: String,
    pub bleed_mm: String,
    pub fold_safety_mm: String,
    pub minimum_spine_lettering_mm: String,
    pub spine_mode: String,
    pub spine_width_mm: String,
    pub thickness_per_page_mm: String,
    pub leaf_caliper_mm: String,
    pub allowance_mm: String,
    pub page_count: Option<String>,
    pub use_front_artwork_on_wrap: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CoverPreviewView {
    pub path: String,
    pub width_px: u32,
    pub height_px: u32,
    pub design_sha256: String,
    pub content_sha256: String,
    pub revision: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CoverWrapPreviewView {
    pub path: String,
    pub revision: String,
    /// Disposable edge proof written by the same "Generate wrap" run, when the
    /// book had a full wrap and all three edge pictures.
    pub printed_edges_path: Option<String>,
    /// Set when the edge proof was requested but could not be produced.
    pub printed_edges_error: Option<String>,
    /// Effective count the preview was rendered with (the profile PDF wins).
    pub page_count: u32,
    /// Count read from the profile PDF; `None` when the typed fallback was used.
    /// This is the marker the panel uses for the read-only "detected" state.
    pub detected_page_count: Option<u32>,
}

pub use crate::cover_composition::production_workflow;

fn standard_field_defaults(book_path: &Path) -> Option<CoverMergeFields> {
    let metadata = file::load_metadata(book_path).ok().flatten()?;
    let blurb = file::load_blurb(book_path).ok().flatten();
    Some(CoverMergeFields::from_metadata(&metadata, blurb))
}

fn formatting_view(choice: CoverFieldFormattingChoice) -> CoverFieldFormattingView {
    CoverFieldFormattingView {
        choice,
        markdown: choice.markdown(),
        uppercase: choice.uppercase(),
    }
}

fn field_rows(
    config: Option<&CoverFieldConfig>,
    defaults: Option<&CoverMergeFields>,
) -> Vec<CoverFieldRowView> {
    let mut rows = Vec::new();
    for name in STANDARD_COVER_FIELDS {
        let formatting = config
            .map(|config| config.resolved_formatting(name).choice())
            .unwrap_or_else(|| CoverFieldFormattingChoice::default_for(name));
        rows.push(CoverFieldRowView {
            name: name.to_owned(),
            kind: CoverFieldKind::Standard,
            value: config
                .and_then(|config| config.standard_override(name))
                .unwrap_or_default()
                .to_owned(),
            default_value: defaults
                .map(|defaults| defaults.standard_value(name))
                .unwrap_or_default(),
            formatting: formatting_view(formatting),
        });
    }
    if let Some(config) = config {
        for (name, entry) in config.custom_entries() {
            rows.push(CoverFieldRowView {
                name: name.to_owned(),
                kind: CoverFieldKind::Custom,
                value: entry.value.clone().unwrap_or_default(),
                default_value: String::new(),
                formatting: formatting_view(entry.resolved_formatting(name).choice()),
            });
        }
    }
    rows
}

/// Apply one explicit formatting toggle intent through core policy and return
/// the canonical view for the row.
pub fn toggle_field_formatting(
    formatting: CoverFieldFormattingChoice,
    toggle: CoverFieldFormattingToggle,
) -> CoverFieldFormattingView {
    formatting_view(formatting.toggled(toggle))
}

pub fn panel_state(
    book_path: &Path,
    workspace: &Path,
) -> Result<CoverPanelState, CoverPanelFailure> {
    panel_state_for(book_path, workspace, None)
}

use iriebook::utilities::types::PdfPageProfile;

pub fn profile_panel_state(
    book_path: &Path,
    workspace: &Path,
    profile: PdfPageProfile,
) -> Result<CoverPanelState, CoverPanelFailure> {
    panel_state_for(book_path, workspace, Some(profile))
}

fn artwork_view(book_path: &Path) -> CoverArtworkView {
    let resolved = cover_artwork::resolve(book_path);
    let view = |path: &Path, fallback: bool| {
        let file = cover_artwork::describe(path)?;
        Some(CoverArtworkFileView {
            path: path_string(path),
            file_name: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            width_px: file.width_px,
            height_px: file.height_px,
            byte_size: file.byte_size.min(u32::MAX as u64) as u32,
            revision: cover_artifacts::preview_revision(path).unwrap_or_else(|_| "0".to_string()),
            fallback,
        })
    };
    let edges = edge_artwork::resolve(book_path);
    CoverArtworkView {
        front: resolved.front.as_ref().and_then(|front| {
            view(
                &front.path,
                front.origin == ArtworkOrigin::EffectiveFallback,
            )
        }),
        wrap: resolved.wrap.as_deref().and_then(|path| view(path, false)),
        edge_top: edges.top.as_deref().and_then(|path| view(path, false)),
        edge_side: edges.side.as_deref().and_then(|path| view(path, false)),
        edge_bottom: edges.bottom.as_deref().and_then(|path| view(path, false)),
    }
}

fn profile_pdf_page_count(book_path: &Path, profile: PdfPageProfile) -> Option<u32> {
    let path = file::get_profile_pdf_path(book_path, profile).ok()?;
    pdf_pages::page_count(&path)
}

/// Re-read the selected profile's generated interior PDF. The count is not
/// saved and does not mark the print setup dirty; preview and export use it
/// directly, and a successful export records it in the snapshot.
pub fn read_profile_page_count(
    book_path: &Path,
    profile: PdfPageProfile,
) -> Result<Option<u32>, CoverPanelFailure> {
    Ok(profile_pdf_page_count(book_path, profile))
}

/// The generated PDF is the environment truth for a profile render. The
/// operator's typed value remains the fallback when no readable PDF exists.
fn page_count_for_render(
    book_path: &Path,
    profile: Option<PdfPageProfile>,
    requested: u32,
) -> (u32, Option<u32>) {
    let detected = profile.and_then(|profile| profile_pdf_page_count(book_path, profile));
    (detected.unwrap_or(requested), detected)
}

fn panel_state_for(
    book_path: &Path,
    workspace: &Path,
    profile: Option<PdfPageProfile>,
) -> Result<CoverPanelState, CoverPanelFailure> {
    let detected_page_count =
        profile.and_then(|profile| profile_pdf_page_count(book_path, profile));
    let custom_variables_path = cover_fields::path(book_path);
    let loaded_fields = cover_fields::load(book_path);
    let custom_variables_error = loaded_fields.as_ref().err().map(ToString::to_string);
    let config = loaded_fields.as_ref().ok();
    let custom_variables = config
        .map(|config| {
            config
                .custom_values()
                .into_iter()
                .map(|(name, value)| CoverVariableView { name, value })
                .collect()
        })
        .unwrap_or_default();
    let defaults = standard_field_defaults(book_path);
    let fields = field_rows(config, defaults.as_ref());
    let mut state = load_cover_state(book_path).map_err(config_failure)?;
    let design = state
        .as_ref()
        .map(|state| design_view(workspace, &state.config));
    if let Some(profile) = profile {
        state = state.and_then(|mut state| {
            let wrap = state.config.pdf_profiles.remove(&profile)?;
            state.config.print_setup = wrap.print_setup;
            state.config.interior_page_count = wrap.interior_page_count;
            let receipts = state
                .receipts
                .pdf_profiles
                .remove(&profile)
                .unwrap_or_default();
            state.receipts = CoverReceipts {
                last_export: receipts.last_export,
                last_printed_edges: receipts.last_printed_edges,
                pdf_profiles: Default::default(),
            };
            Some(state)
        });
    }
    let setup = state
        .as_ref()
        .map(|state| {
            let config = &state.config;
            let page_count = detected_page_count
                .or(config.interior_page_count)
                .or_else(|| {
                    state
                        .receipts
                        .last_export
                        .as_ref()
                        .map(|last| last.snapshot.page_count)
                })
                .or_else(|| stored_page_count(&config.print_setup.spine));
            setup_view(&config.print_setup, page_count)
        })
        .or_else(|| {
            profile.map(|profile| {
                let setup = print_defaults::for_profile(profile, detected_page_count);
                setup_view(&setup, detected_page_count)
            })
        });
    let last_export = state
        .as_ref()
        .and_then(|state| state.receipts.last_export.as_ref())
        .map(|last| last_export_view(book_path, last));
    let export_state = export_state(
        book_path,
        workspace,
        state.as_ref(),
        detected_page_count,
        profile,
    )?;
    let (printed_edges_state, printed_edges_path) = printed_edges_state(
        book_path,
        workspace,
        state.as_ref(),
        detected_page_count,
        profile,
    )?;
    let projection = effective_cover(book_path);
    let preview = cover_root(book_path).join("previews").join("front.png");
    let preview_path = preview.is_file().then(|| path_string(&preview));
    let preview_revision = preview_path
        .as_ref()
        .map(|_| cover_artifacts::preview_revision(&preview).unwrap_or_else(|_| "0".to_string()));
    let preview_content_sha256 = preview_path
        .as_ref()
        .and_then(|_| cover_artifacts::preview_content_sha256(&preview).ok());
    let preview_stale = match (preview_path.is_some(), state.as_ref()) {
        (false, _) => false,
        (true, Some(state)) => {
            let config = &state.config;
            let current = CoverDesignLibrary::new(workspace)
                .digest(&config.design.name)
                .unwrap_or_default();
            let (front_artwork, _) = iriebook::resource_access::cover_artwork::digests(book_path);
            let current_metadata = current_merge(book_path)
                .ok()
                .flatten()
                .map(|merge| CoverMetadataSnapshot::from(&merge).digest());
            cover_artifacts::preview_record(book_path)
                .map(|(design, artwork, metadata)| {
                    design != current
                        || artwork != front_artwork
                        || metadata.as_deref() != current_metadata.as_deref()
                })
                .unwrap_or(true)
        }
        (true, None) => true,
    };
    let wrap_preview_dir = match profile {
        Some(profile) => cover_root(book_path)
            .join("previews")
            .join(profile.path_key()),
        None => cover_root(book_path).join("previews"),
    };
    let wrap_preview = wrap_preview_dir.join("wrap-preview.pdf");
    let wrap_preview_path = wrap_preview.is_file().then(|| path_string(&wrap_preview));
    let wrap_preview_revision = wrap_preview_path.as_ref().map(|_| {
        cover_artifacts::preview_revision(&wrap_preview).unwrap_or_else(|_| "0".to_string())
    });
    let wrap_edges_preview = wrap_preview_dir.join("printed-edges-preview.pdf");
    let wrap_edges_preview_path = wrap_edges_preview
        .is_file()
        .then(|| path_string(&wrap_edges_preview));

    Ok(CoverPanelState {
        design,
        artwork: artwork_view(book_path),
        setup,
        export_state: export_state.as_str().to_string(),
        last_export,
        fields,
        new_custom_formatting: formatting_view(CoverFieldFormattingChoice::default_for("")),
        custom_variables,
        custom_variables_error,
        custom_variables_path: path_string(&custom_variables_path),
        detected_page_count,
        effective_cover: projection.effective_cover,
        effective_cover_path: (projection.effective_cover == EffectiveEbookCover::BookRoot)
            .then(|| path_string(&file::get_book_folder(book_path).join("cover.jpg"))),
        preview_path,
        preview_revision,
        preview_content_sha256,
        preview_stale,
        wrap_preview_path,
        wrap_preview_revision,
        wrap_edges_preview_path,
        printed_edges_state: printed_edges_state.as_str().to_string(),
        printed_edges_path,
    })
}

/// Associate a workspace design with the book after validation.
pub fn associate_design(
    workflow: &CoverWorkflow,
    book_path: &Path,
    name: &str,
) -> Result<CoverPanelState, CoverPanelFailure> {
    workflow.associate_design(book_path, name)?;
    panel_state(book_path, workflow.workspace())
}

/// Install a chosen picture as the book's raw front or wrap and return the
/// refreshed panel. The effective `cover.jpg` is never written here.
pub fn set_artwork(
    book_path: &Path,
    workspace: &Path,
    slot: CoverArtworkSlot,
    source: &Path,
) -> Result<CoverPanelState, CoverPanelFailure> {
    cover_artwork::install(book_path, slot.into(), source).map_err(artwork_failure)?;
    panel_state(book_path, workspace)
}

/// Remove the book's raw picture for `slot`; `cover.jpg` is left alone.
pub fn clear_artwork(
    book_path: &Path,
    workspace: &Path,
    slot: CoverArtworkSlot,
) -> Result<CoverPanelState, CoverPanelFailure> {
    cover_artwork::clear(book_path, slot.into()).map_err(resource_failure)?;
    panel_state(book_path, workspace)
}

fn artwork_failure(error: IrieBookError) -> CoverPanelFailure {
    match error {
        IrieBookError::CoverArtwork(message) => CoverPanelFailure::new("invalid_artwork", message),
        other => resource_failure(other),
    }
}

fn insert_custom_entry<T>(
    custom: &mut BTreeMap<String, T>,
    raw_name: &str,
    value_is_blank: bool,
    edit: T,
) -> Result<(), CoverPanelFailure> {
    let name = raw_name.trim();
    if name.is_empty() && value_is_blank {
        return Ok(());
    }
    if name.is_empty() {
        return Err(CoverPanelFailure::new(
            "invalid_cover_fields",
            "Every custom variable needs a name.",
        ));
    }
    validate_custom_variable_name(name)
        .map_err(|message| CoverPanelFailure::new("invalid_cover_fields", message))?;
    if custom.insert(name.to_owned(), edit).is_some() {
        return Err(CoverPanelFailure::new(
            "invalid_cover_fields",
            format!("The custom variable {name:?} is listed more than once."),
        ));
    }
    Ok(())
}

fn resolve_field_inputs(
    fields: &[CoverFieldInput],
) -> Result<
    (
        BTreeMap<String, CoverFieldEdit>,
        BTreeMap<String, CoverFieldEdit>,
    ),
    CoverPanelFailure,
> {
    let mut standard = BTreeMap::new();
    let mut custom = BTreeMap::new();
    for field in fields {
        let name = field.name.trim();
        let edit = CoverFieldEdit {
            value: field.value.clone(),
            formatting: field.formatting,
        };
        if is_standard_cover_field(name) {
            if standard.insert(name.to_owned(), edit).is_some() {
                return Err(CoverPanelFailure::new(
                    "invalid_cover_fields",
                    format!("The standard cover field {name:?} is listed more than once."),
                ));
            }
        } else {
            insert_custom_entry(&mut custom, name, field.value.trim().is_empty(), edit)?;
        }
    }
    for field in STANDARD_COVER_FIELDS {
        if !standard.contains_key(field) {
            return Err(CoverPanelFailure::new(
                "invalid_cover_fields",
                format!("Missing standard cover field {field:?}."),
            ));
        }
    }
    Ok((standard, custom))
}

/// Replace the book's custom cover variables after validating names and
/// duplicates. Completely blank rows are ignored so an "Add variable" row can
/// stay open while other values are saved.
pub fn save_custom_variables(
    book_path: &Path,
    workspace: &Path,
    variables: &[CoverVariableView],
) -> Result<CoverPanelState, CoverPanelFailure> {
    let mut fields = BTreeMap::new();
    for variable in variables {
        insert_custom_entry(
            &mut fields,
            &variable.name,
            variable.value.trim().is_empty(),
            variable.value.clone(),
        )?;
    }
    let existing = cover_fields::load(book_path).map_err(cover_fields_failure)?;
    let updated = existing.with_custom_values(&fields);
    cover_fields::save(book_path, &updated).map_err(cover_fields_failure)?;
    panel_state(book_path, workspace)
}

/// Replace all edited cover field values and explicit formatting choices from
/// the Cover tab editor. Standard blank values revert to metadata/blurb
/// defaults (never persisted); custom entries are replaced; other style
/// properties stay intact.
pub fn save_fields(
    book_path: &Path,
    workspace: &Path,
    fields: &[CoverFieldInput],
) -> Result<CoverPanelState, CoverPanelFailure> {
    let existing = cover_fields::load(book_path).map_err(cover_fields_failure)?;
    let (standard, custom) = resolve_field_inputs(fields)?;
    let updated = existing.with_editor_values(&standard, &custom);
    cover_fields::save(book_path, &updated).map_err(cover_fields_failure)?;
    panel_state(book_path, workspace)
}

fn cover_fields_failure(error: IrieBookError) -> CoverPanelFailure {
    match error {
        IrieBookError::CoverStorage(message) => {
            CoverPanelFailure::new("invalid_cover_fields", message)
        }
        other => resource_failure(other),
    }
}

pub fn save_setup(
    book_path: &Path,
    workspace: &Path,
    input: &CoverSetupInput,
) -> Result<CoverPanelState, CoverPanelFailure> {
    let existing = load_cover_config(book_path).map_err(resource_failure)?;
    let page_count = optional_page_count(input.page_count.as_deref())?;
    let setup = parse_setup(input)?;
    let mut config = existing
        .ok_or_else(|| CoverPanelFailure::new("no_design", "Choose a cover design first"))?;
    config.print_setup = setup;
    config.interior_page_count = page_count;
    save_cover_config(book_path, &config).map_err(resource_failure)?;
    panel_state(book_path, workspace)
}

pub fn save_profile_setup(
    book_path: &Path,
    workspace: &Path,
    profile: PdfPageProfile,
    input: &CoverSetupInput,
) -> Result<CoverPanelState, CoverPanelFailure> {
    let mut input = input.clone();
    let trim = profile.trim_mm();
    input.trim_width_mm = trim.width_mm.to_string();
    input.trim_height_mm = trim.height_mm.to_string();
    let setup = parse_setup(&input)?;
    let count = optional_page_count(input.page_count.as_deref())?;
    cover_store::save_profile_wrap(book_path, profile, setup, count).map_err(resource_failure)?;
    profile_panel_state(book_path, workspace, profile)
}

pub fn preview_front(
    workflow: &CoverWorkflow,
    book_path: &Path,
) -> Result<CoverPreviewView, CoverPanelFailure> {
    let merge = merge_fields(book_path)?;
    let preview = workflow.preview_ebook_front(book_path, &merge)?;
    Ok(CoverPreviewView {
        revision: cover_artifacts::preview_revision(&preview.path).map_err(resource_failure)?,
        content_sha256: cover_artifacts::preview_content_sha256(&preview.path)
            .map_err(resource_failure)?,
        path: path_string(&preview.path),
        width_px: preview.width_px,
        height_px: preview.height_px,
        design_sha256: preview.design_sha256,
    })
}

pub fn latest_front_preview_path(
    book_path: &Path,
) -> Result<std::path::PathBuf, CoverPanelFailure> {
    cover_artifacts::latest_front_preview(book_path).map_err(resource_failure)
}

/// Adopt the book-scoped preview with the revision the operator approved.
/// The desktop commands use this; no frontend path is trusted.
pub fn adopt_approved_front(
    workflow: &CoverWorkflow,
    book_ui_manager: &Arc<Mutex<BookUIManager>>,
    book_path: &Path,
    content_sha256: &str,
) -> Result<CoverPanelState, CoverPanelFailure> {
    let preview = cover_artifacts::latest_front_preview(book_path).map_err(resource_failure)?;
    let bytes = cover_artifacts::verified_front_preview_bytes(book_path, &preview, content_sha256)
        .map_err(resource_failure)?;
    let cover_path = workflow.adopt_ebook_front_bytes(book_path, &bytes)?;
    book_ui_manager
        .lock()
        .map_err(|_| CoverPanelFailure::new("resource_failure", "cover cache is unavailable"))?
        .refresh_cover(&cover_path);
    panel_state(book_path, workflow.workspace())
}

/// Internal/acceptance helper for an approved preview artifact inside the book.
pub fn adopt_front(
    workflow: &CoverWorkflow,
    book_ui_manager: &Arc<Mutex<BookUIManager>>,
    book_path: &Path,
    preview_path: &Path,
) -> Result<CoverPanelState, CoverPanelFailure> {
    let cover_path = workflow.adopt_ebook_front(book_path, preview_path)?;
    book_ui_manager
        .lock()
        .map_err(|_| CoverPanelFailure::new("resource_failure", "cover cache is unavailable"))?
        .refresh_cover(&cover_path);
    panel_state(book_path, workflow.workspace())
}

pub fn preview_wrap(
    workflow: &CoverWorkflow,
    book_path: &Path,
    page_count: u32,
) -> Result<CoverWrapPreviewView, CoverPanelFailure> {
    preview_wrap_for(workflow, book_path, page_count, None)
}

pub fn preview_wrap_for(
    workflow: &CoverWorkflow,
    book_path: &Path,
    page_count: u32,
    profile: Option<PdfPageProfile>,
) -> Result<CoverWrapPreviewView, CoverPanelFailure> {
    let (page_count, detected_page_count) = page_count_for_render(book_path, profile, page_count);
    let merge = wrap_merge_fields(book_path, profile)?;
    let preview = workflow.preview_wrap_for(book_path, &merge, Some(page_count), profile)?;
    Ok(CoverWrapPreviewView {
        revision: cover_artifacts::preview_revision(&preview.path).map_err(resource_failure)?,
        path: path_string(&preview.path),
        printed_edges_path: preview.printed_edges.as_deref().map(path_string),
        printed_edges_error: preview.printed_edges_error,
        page_count,
        detected_page_count,
    })
}

pub fn export_wrap(
    workflow: &CoverWorkflow,
    book_path: &Path,
    page_count: u32,
) -> Result<CoverExportView, CoverPanelFailure> {
    let merge = wrap_merge_fields(book_path, None)?;
    let result = workflow.export_wrap(book_path, &merge, Some(page_count))?;
    Ok(CoverExportView {
        panel: panel_state(book_path, workflow.workspace())?,
        printed_edges_error: result.printed_edges_error,
    })
}

pub fn export_profile_wrap(
    workflow: &CoverWorkflow,
    book_path: &Path,
    profile: PdfPageProfile,
    page_count: u32,
) -> Result<CoverExportView, CoverPanelFailure> {
    let (page_count, _) = page_count_for_render(book_path, Some(profile), page_count);
    let merge = wrap_merge_fields(book_path, Some(profile))?;
    let result = workflow.export_wrap_for(book_path, &merge, Some(page_count), Some(profile))?;
    Ok(CoverExportView {
        panel: profile_panel_state(book_path, workflow.workspace(), profile)?,
        printed_edges_error: result.printed_edges_error,
    })
}

fn parse_setup(input: &CoverSetupInput) -> Result<CoverPrintSetup, CoverPanelFailure> {
    if input.binding != "perfect_bound" {
        return Err(invalid_setup(
            "Only perfect-bound paperback wraps are supported",
        ));
    }
    let trim = PaperTrim {
        width_mm: parse_number(&input.trim_width_mm, "trim width")?,
        height_mm: parse_number(&input.trim_height_mm, "trim height")?,
    };
    let bleed = Bleed::all(parse_number(&input.bleed_mm, "bleed")?);
    let fold_safety_mm = parse_number(&input.fold_safety_mm, "fold safety")?;
    let minimum_spine_lettering_mm =
        parse_number(&input.minimum_spine_lettering_mm, "minimum spine lettering")?;
    let spine = match input.spine_mode.as_str() {
        "given" => SpineWidth::Direct {
            width_mm: parse_number(&input.spine_width_mm, "spine width")?,
        },
        "per_page" => SpineWidth::PerPage {
            page_count: require_page_count(input.page_count.as_deref())?,
            thickness_per_page_mm: parse_number(
                &input.thickness_per_page_mm,
                "thickness per page",
            )?,
            allowance_mm: parse_number(&input.allowance_mm, "spine allowance")?,
        },
        "leaf_caliper" => SpineWidth::LeafCaliper {
            page_count: require_page_count(input.page_count.as_deref())?,
            leaf_caliper_mm: parse_number(&input.leaf_caliper_mm, "leaf caliper")?,
            allowance_mm: parse_number(&input.allowance_mm, "spine allowance")?,
        },
        other => {
            return Err(invalid_setup(format!(
                "unknown spine source mode {other:?}"
            )));
        }
    };

    let setup = CoverPrintSetup {
        binding: PaperbackBinding::PerfectBound,
        printer: input.printer.trim().to_string(),
        interior_paper: input.interior_paper.trim().to_string(),
        cover_stock: input.cover_stock.trim().to_string(),
        cover_finish: input.cover_finish.trim().to_string(),
        trim_mm: trim,
        bleed_mm: bleed,
        fold_safety_mm,
        minimum_spine_lettering_mm,
        spine,
        use_front_artwork_on_wrap: input.use_front_artwork_on_wrap,
    };
    setup.validate().map_err(invalid_setup)?;
    Ok(setup)
}

fn optional_page_count(page_count: Option<&str>) -> Result<Option<u32>, CoverPanelFailure> {
    let Some(value) = page_count.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let parsed = value
        .parse::<u32>()
        .map_err(|_| invalid_setup("the final interior page count must be a whole number"))?;
    if parsed == 0 {
        return Err(invalid_setup(
            "the final interior page count must be greater than zero",
        ));
    }
    Ok(Some(parsed))
}

fn require_page_count(page_count: Option<&str>) -> Result<u32, CoverPanelFailure> {
    let parsed = page_count
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| invalid_setup("the final interior page count is required"))?
        .parse::<u32>()
        .map_err(|_| invalid_setup("the final interior page count must be a whole number"))?;
    if parsed == 0 {
        return Err(invalid_setup(
            "the final interior page count must be greater than zero",
        ));
    }
    Ok(parsed)
}

fn parse_number(value: &str, field: &str) -> Result<f64, CoverPanelFailure> {
    let parsed: f64 = value
        .trim()
        .parse()
        .map_err(|_| invalid_setup(format!("{field} must be a number")))?;
    if !parsed.is_finite() {
        return Err(invalid_setup(format!("{field} must be finite")));
    }
    Ok(parsed)
}

fn invalid_setup(message: impl Into<String>) -> CoverPanelFailure {
    CoverPanelFailure::new("invalid_setup", message)
}

/// The one assembly of the current render inputs. Preview and export freshness
/// both consume this, so adding an input here updates both.
fn current_merge(book_path: &Path) -> Result<Option<CoverMergeFields>, CoverPanelFailure> {
    let Some(metadata) = file::load_metadata(book_path).map_err(resource_failure)? else {
        return Ok(None);
    };
    let blurb = file::load_blurb(book_path).map_err(resource_failure)?;
    let config = cover_fields::load(book_path).map_err(resource_failure)?;
    Ok(Some(CoverMergeFields::from_metadata_with_config(
        &metadata, blurb, &config,
    )))
}

fn merge_fields(book_path: &Path) -> Result<CoverMergeFields, CoverPanelFailure> {
    let merge = current_merge(book_path)?
        .ok_or_else(|| CoverPanelFailure::new("missing_metadata", "Book metadata is missing"))?;
    merge.validate().map_err(|message| {
        CoverPanelFailure::new(
            "missing_metadata",
            format!("Book metadata is incomplete: {message}"),
        )
    })?;
    Ok(merge)
}

/// A wrap belongs to a printed edition. Its barcode prefers the ISBN that the
/// selected print profile prints on its own copyright page, then falls back to
/// edition metadata. The generic path has no profile, so it uses metadata only.
/// Reading the profile is optional and never materialises one.
fn wrap_merge(
    book_path: &Path,
    profile: Option<PdfPageProfile>,
) -> Result<Option<CoverMergeFields>, CoverPanelFailure> {
    let Some(merge) = current_merge(book_path)? else {
        return Ok(None);
    };
    let Some(profile) = profile else {
        return Ok(Some(merge));
    };
    let isbn = file::read_pdf_profile_document(book_path, profile)
        .ok()
        .flatten()
        .and_then(|document| document.print_isbn().map(str::to_string));
    Ok(Some(merge.with_print_isbn(isbn.as_deref())))
}

fn wrap_merge_fields(
    book_path: &Path,
    profile: Option<PdfPageProfile>,
) -> Result<CoverMergeFields, CoverPanelFailure> {
    let merge = wrap_merge(book_path, profile)?
        .ok_or_else(|| CoverPanelFailure::new("missing_metadata", "Book metadata is missing"))?;
    merge.validate().map_err(|message| {
        CoverPanelFailure::new(
            "missing_metadata",
            format!("Book metadata is incomplete: {message}"),
        )
    })?;
    Ok(merge)
}

fn export_state(
    book_path: &Path,
    workspace: &Path,
    state: Option<&CoverState>,
    detected_page_count: Option<u32>,
    profile: Option<PdfPageProfile>,
) -> Result<CoverExportState, CoverPanelFailure> {
    let Some(state) = state else {
        return Ok(CoverExportState::NeverExported);
    };
    let config = &state.config;
    let Some(last) = state.receipts.last_export.as_ref() else {
        return Ok(CoverExportState::NeverExported);
    };
    let path = file::get_book_folder(book_path).join(&last.path);
    let metadata = wrap_merge(book_path, profile)?
        .map(|merge| CoverMetadataSnapshot::from(&merge))
        .unwrap_or_default();
    let current_sha256 = CoverDesignLibrary::new(workspace)
        .digest(&config.design.name)
        .unwrap_or_default();
    let (front_artwork_sha256, wrap_artwork_sha256) =
        iriebook::resource_access::cover_artwork::wrap_digests(
            book_path,
            config.print_setup.use_front_artwork_on_wrap,
        );
    let current = CoverExportSnapshot::from_inputs(
        &config.print_setup,
        &current_sha256,
        &front_artwork_sha256,
        &wrap_artwork_sha256,
        detected_page_count.unwrap_or_else(|| {
            config
                .interior_page_count
                .unwrap_or(last.snapshot.page_count)
        }),
        metadata,
    );
    Ok(cover_export_state(Some(last), &current, path.is_file()))
}

fn printed_edges_state(
    book_path: &Path,
    workspace: &Path,
    state: Option<&CoverState>,
    detected_page_count: Option<u32>,
    profile: Option<PdfPageProfile>,
) -> Result<(CoverExportState, Option<String>), CoverPanelFailure> {
    let Some(state) = state else {
        return Ok((CoverExportState::NeverExported, None));
    };
    let config = &state.config;
    let Some(last) = state.receipts.last_printed_edges.as_ref() else {
        return Ok((CoverExportState::NeverExported, None));
    };
    let path = file::get_book_folder(book_path).join(&last.path);
    let metadata = wrap_merge(book_path, profile)?
        .map(|merge| CoverMetadataSnapshot::from(&merge))
        .unwrap_or_default();
    let design_sha256 = CoverDesignLibrary::new(workspace)
        .digest(&config.design.name)
        .unwrap_or_default();
    let page_count = detected_page_count
        .or(config.interior_page_count)
        .unwrap_or(last.snapshot.page_count);
    let current = PrintedEdgesSnapshot::from_inputs(
        &config.print_setup,
        &design_sha256,
        &edge_artwork::digests(book_path),
        page_count,
        metadata,
    );
    let state = cover_printed_edges_state(Some(last), &current, path.is_file());
    Ok((state, path.is_file().then(|| path_string(&path))))
}

fn effective_cover(book_path: &Path) -> EffectiveCoverProjection {
    let book_root = file::get_book_folder(book_path);
    project_effective_cover(CoverPrecedenceFacts {
        book_root_cover_exists: book_root.join("cover.jpg").is_file(),
    })
}

fn design_view(workspace: &Path, config: &CoverConfig) -> CoverDesignView {
    let library = CoverDesignLibrary::new(workspace);
    let current = library.digest(&config.design.name);
    let present = current.is_ok();
    let current_sha256 = current.as_deref().unwrap_or_default().to_string();
    let problem = current.err().map(|error| error.to_string());
    CoverDesignView {
        name: config.design.name.clone(),
        sha256: config.design.sha256.clone(),
        stale: present && current_sha256 != config.design.sha256,
        current_sha256,
        present,
        problem,
    }
}

fn setup_view(setup: &CoverPrintSetup, page_count: Option<u32>) -> CoverSetupView {
    let (spine_mode, spine_width_mm, thickness_per_page_mm, leaf_caliper_mm, allowance_mm) =
        match setup.spine {
            SpineWidth::Direct { width_mm } => ("given", Some(width_mm), None, None, None),
            SpineWidth::PerPage {
                thickness_per_page_mm,
                allowance_mm,
                ..
            } => (
                "per_page",
                None,
                Some(thickness_per_page_mm),
                None,
                Some(allowance_mm),
            ),
            SpineWidth::LeafCaliper {
                leaf_caliper_mm,
                allowance_mm,
                ..
            } => (
                "leaf_caliper",
                None,
                None,
                Some(leaf_caliper_mm),
                Some(allowance_mm),
            ),
        };
    let bleed_uniform = setup.bleed_mm.top_mm == setup.bleed_mm.right_mm
        && setup.bleed_mm.top_mm == setup.bleed_mm.bottom_mm
        && setup.bleed_mm.top_mm == setup.bleed_mm.left_mm;
    CoverSetupView {
        binding: binding_label(setup.binding).to_string(),
        printer: setup.printer.clone(),
        interior_paper: setup.interior_paper.clone(),
        cover_stock: setup.cover_stock.clone(),
        cover_finish: setup.cover_finish.clone(),
        trim_width_mm: setup.trim_mm.width_mm,
        trim_height_mm: setup.trim_mm.height_mm,
        bleed_mm: setup.bleed_mm.top_mm,
        bleed_uniform,
        fold_safety_mm: setup.fold_safety_mm,
        minimum_spine_lettering_mm: setup.minimum_spine_lettering_mm,
        spine_mode: spine_mode.to_string(),
        spine_width_mm,
        thickness_per_page_mm,
        leaf_caliper_mm,
        allowance_mm,
        page_count,
        use_front_artwork_on_wrap: setup.use_front_artwork_on_wrap,
    }
}

fn stored_page_count(spine: &SpineWidth) -> Option<u32> {
    match spine {
        SpineWidth::PerPage { page_count, .. } | SpineWidth::LeafCaliper { page_count, .. } => {
            Some(*page_count)
        }
        SpineWidth::Direct { .. } => None,
    }
}

fn last_export_view(book_path: &Path, last: &CoverLastExport) -> CoverLastExportView {
    let snapshot = &last.snapshot;
    let setup = &snapshot.setup;
    let (spine_mode, spine_width_mm) = match setup.spine {
        SpineWidth::Direct { .. } => ("given", resolve_spine_width(&setup.spine).ok()),
        SpineWidth::PerPage { .. } => ("per_page", resolve_spine_width(&setup.spine).ok()),
        SpineWidth::LeafCaliper { .. } => ("leaf_caliper", resolve_spine_width(&setup.spine).ok()),
    };
    let wrap_path = file::get_book_folder(book_path).join(&last.path);
    let measurements_path = wrap_path.with_file_name(COVER_MEASUREMENTS_FILENAME);
    CoverLastExportView {
        path: path_string(&wrap_path),
        measurements_path: measurements_path
            .is_file()
            .then(|| path_string(&measurements_path)),
        exported_at: last.exported_at.clone(),
        pdf_standard: snapshot.pdf_standard.clone(),
        page_count: snapshot.page_count,
        binding: binding_label(setup.binding).to_string(),
        printer: setup.printer.clone(),
        interior_paper: setup.interior_paper.clone(),
        cover_stock: setup.cover_stock.clone(),
        cover_finish: setup.cover_finish.clone(),
        trim_width_mm: setup.trim_mm.width_mm,
        trim_height_mm: setup.trim_mm.height_mm,
        spine_mode: spine_mode.to_string(),
        spine_width_mm,
        design_sha256: snapshot.design_sha256.clone(),
        metadata_title: snapshot.metadata.title.clone(),
        metadata_author: snapshot.metadata.author.clone(),
    }
}

fn binding_label(binding: PaperbackBinding) -> &'static str {
    match binding {
        PaperbackBinding::PerfectBound => "perfect_bound",
        PaperbackBinding::Hinged => "hinged",
        PaperbackBinding::TurnIn => "turn_in",
        PaperbackBinding::Flap => "flap",
    }
}

fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn resource_failure(error: impl std::fmt::Display) -> CoverPanelFailure {
    CoverPanelFailure::new("resource_failure", error.to_string())
}

fn config_failure(error: IrieBookError) -> CoverPanelFailure {
    match error {
        IrieBookError::CoverStorage(message) => CoverPanelFailure::new("invalid_config", message),
        other => resource_failure(other),
    }
}

#[cfg(test)]
#[path = "cover_panel_tests.rs"]
mod tests;
