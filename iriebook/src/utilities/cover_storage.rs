//! Versioned book-local DesignCraft cover configuration.
//!
//! This is the storage contract, not the renderer. Paths are book-relative and
//! the executable path is intentionally absent.

use crate::utilities::cover_field_config::CoverFieldFormatting;
use crate::utilities::cover_metadata::CoverMergeFields;
use crate::utilities::hash::sha256_hex_bytes;
use crate::utilities::print_cover::{Bleed, PaperTrim, PaperbackBinding, SpineWidth};
use crate::utilities::printed_edges::PrintedEdgeDigests;
use crate::utilities::wrap_pdf_standard::WrapPdfStandard;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const COVER_FORMAT: &str = "iriebook-designcraft-cover";
pub const COVER_VERSION: u64 = 2;
pub const COVER_GEOMETRY_VERSION: u32 = 1;
/// Bumped when renderer behaviour changes that the typed setup and the recorded
/// PDF standard cannot express. Version 2 made a full wrap print alone unless
/// `use_front_artwork_on_wrap` opts back into the dual picture; older exports
/// were composed with both pictures. Output-standard changes are tracked by
/// `pdf_standard` instead, so this version stays put when only the standard moves.
pub const COVER_RENDER_CONTRACT_VERSION: u32 = 2;
/// Bumped when the edge page rendering changes independently of the wrap.
pub const PRINTED_EDGES_RENDER_CONTRACT_VERSION: u32 = 1;
pub const COVER_CONFIG_PATH: &str = ".iriebook/covers/config.json";
/// Local export receipts beside the ignored exports; never tracked.
pub const COVER_RECEIPTS_PATH: &str = ".iriebook/covers/exports/receipts.json";
/// Raw front artwork; falls back to the effective `cover.jpg` when absent.
pub const COVER_FRONT_ARTWORK_PATH: &str = "cover-art.jpg";
/// Raw full artwork with no spine trace.
pub const COVER_WRAP_ARTWORK_PATH: &str = "cover-wrap.jpg";
/// Effective ebook cover, and the legacy raw front.
pub const COVER_EFFECTIVE_PATH: &str = "cover.jpg";
pub const COVER_EXPORT_PATH: &str = ".iriebook/covers/exports/wrap.pdf";
/// Human-readable physical measurements exported beside `wrap.pdf`.
pub const COVER_MEASUREMENTS_FILENAME: &str = "wrap-measurements.txt";
pub const COVER_PRINTED_EDGES_PATH: &str = ".iriebook/covers/exports/printed_edges.pdf";
/// Raw pictures printed on the three cut edges of the text block.
pub const COVER_EDGE_TOP_ARTWORK_PATH: &str = "cover-edge-top.jpg";
pub const COVER_EDGE_SIDE_ARTWORK_PATH: &str = "cover-edge-side.jpg";
pub const COVER_EDGE_BOTTOM_ARTWORK_PATH: &str = "cover-edge-bottom.jpg";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverDesignRef {
    pub name: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverPrintSetup {
    pub binding: PaperbackBinding,
    /// Operator-facing setup labels. These are provenance, not geometry or presets.
    #[serde(default)]
    pub printer: String,
    #[serde(default)]
    pub interior_paper: String,
    #[serde(default)]
    pub cover_stock: String,
    #[serde(default)]
    pub cover_finish: String,
    pub trim_mm: PaperTrim,
    pub bleed_mm: Bleed,
    pub fold_safety_mm: f64,
    pub minimum_spine_lettering_mm: f64,
    pub spine: SpineWidth,
    /// Also place the front picture in the front panel when a full wrap picture
    /// exists. Off by default, so the full wrap prints alone. Without a wrap
    /// picture the front still supplies the front panel either way.
    #[serde(default)]
    pub use_front_artwork_on_wrap: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverMetadataSnapshot {
    pub title: String,
    pub series: String,
    pub volume: String,
    /// Effective short spine volume line.
    #[serde(default)]
    pub side_volume: String,
    pub author: String,
    pub blurb: String,
    /// Validated ISBN-13 display form when the metadata carries one.
    #[serde(default)]
    pub isbn: String,
    /// Non-standard scalar fields from the book's `cover.yaml`, keyed by
    /// merge-field name.
    #[serde(default)]
    pub extras: BTreeMap<String, String>,
    /// Formatting that differs from each field's default, keyed by merge-field
    /// name. Defaults are derived, never persisted here.
    #[serde(default)]
    pub field_formatting: BTreeMap<String, CoverFieldFormatting>,
}

impl CoverMetadataSnapshot {
    /// Stable digest of every text value that reaches a design merge. Artwork
    /// paths are tracked separately by the preview record.
    pub fn digest(&self) -> String {
        let bytes = serde_json::to_vec(self)
            .expect("cover metadata snapshot contains only strings and string maps");
        sha256_hex_bytes(&bytes)
    }
}

impl From<&CoverMergeFields> for CoverMetadataSnapshot {
    fn from(fields: &CoverMergeFields) -> Self {
        Self {
            title: fields.title.clone(),
            series: fields.series.clone().unwrap_or_default(),
            volume: fields.volume.clone().unwrap_or_default(),
            side_volume: fields.side_volume(),
            author: fields.author.clone(),
            blurb: fields.blurb.clone().unwrap_or_default(),
            isbn: fields.isbn.clone().unwrap_or_default(),
            extras: fields.extras.clone(),
            field_formatting: fields.field_formatting.clone(),
        }
    }
}

impl CoverPrintSetup {
    /// Validate the typed setup at the storage/UI boundary. The engine keeps its
    /// own geometry validation; this catches bad operator input before a write.
    pub fn validate(&self) -> Result<(), String> {
        if self.binding != PaperbackBinding::PerfectBound {
            return Err("Only perfect-bound paperback wraps are supported".to_string());
        }
        require_positive(self.trim_mm.width_mm, "trim width")?;
        require_positive(self.trim_mm.height_mm, "trim height")?;
        for (label, value) in [
            ("bleed top", self.bleed_mm.top_mm),
            ("bleed right", self.bleed_mm.right_mm),
            ("bleed bottom", self.bleed_mm.bottom_mm),
            ("bleed left", self.bleed_mm.left_mm),
            ("fold safety", self.fold_safety_mm),
            ("minimum spine lettering", self.minimum_spine_lettering_mm),
        ] {
            require_non_negative(value, label)?;
        }
        match self.spine {
            SpineWidth::Direct { width_mm } => require_positive(width_mm, "spine width")?,
            SpineWidth::PerPage {
                page_count,
                thickness_per_page_mm,
                allowance_mm,
            } => {
                require_page_count(page_count)?;
                require_positive(thickness_per_page_mm, "thickness per page")?;
                require_non_negative(allowance_mm, "spine allowance")?;
            }
            SpineWidth::LeafCaliper {
                page_count,
                leaf_caliper_mm,
                allowance_mm,
            } => {
                require_page_count(page_count)?;
                require_positive(leaf_caliper_mm, "leaf caliper")?;
                require_non_negative(allowance_mm, "spine allowance")?;
            }
        }
        Ok(())
    }

    /// Starting setup for a freshly associated design: the design's authored
    /// trim and spine, no bleed or safety. Print profiles override it.
    pub fn for_authored_design(trim: PaperTrim, spine_width_mm: f64) -> Self {
        Self {
            binding: PaperbackBinding::PerfectBound,
            printer: String::new(),
            interior_paper: String::new(),
            cover_stock: String::new(),
            cover_finish: String::new(),
            trim_mm: trim,
            bleed_mm: Bleed::all(0.0),
            fold_safety_mm: 0.0,
            minimum_spine_lettering_mm: 0.0,
            spine: SpineWidth::Direct {
                width_mm: spine_width_mm,
            },
            use_front_artwork_on_wrap: false,
        }
    }

    /// Resolve a calculated spine source against the final interior page count.
    /// Direct printer-given widths ignore the count by design.
    pub fn spine_for_page_count(&self, page_count: u32) -> SpineWidth {
        match self.spine {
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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverExportSnapshot {
    pub page_count: u32,
    /// Flattened into the version-1 JSON shape. Keeping the whole setup here
    /// makes every setup field participate in freshness structurally.
    #[serde(flatten)]
    pub setup: CoverPrintSetup,
    pub pdf_standard: String,
    pub geometry_version: u32,
    pub render_contract_version: u32,
    pub design_sha256: String,
    /// Digests of the staged raw pictures this artifact was rendered from.
    #[serde(default)]
    pub front_artwork_sha256: String,
    #[serde(default)]
    pub wrap_artwork_sha256: String,
    pub metadata: CoverMetadataSnapshot,
}

impl CoverExportSnapshot {
    /// Snapshot every input that produces the finished wrap artifact.
    pub fn from_inputs(
        setup: &CoverPrintSetup,
        design_sha256: &str,
        front_artwork_sha256: &str,
        wrap_artwork_sha256: &str,
        page_count: u32,
        metadata: CoverMetadataSnapshot,
    ) -> Self {
        Self {
            page_count,
            setup: CoverPrintSetup {
                spine: setup.spine_for_page_count(page_count),
                ..setup.clone()
            },
            pdf_standard: WrapPdfStandard::CURRENT.snapshot_key().to_string(),
            geometry_version: COVER_GEOMETRY_VERSION,
            render_contract_version: COVER_RENDER_CONTRACT_VERSION,
            design_sha256: design_sha256.to_string(),
            front_artwork_sha256: front_artwork_sha256.to_string(),
            wrap_artwork_sha256: wrap_artwork_sha256.to_string(),
            metadata,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverLastExport {
    pub path: String,
    pub exported_at: String,
    pub snapshot: CoverExportSnapshot,
}

/// The inputs that produce `printed_edges.pdf`. The wrap record stays separate
/// so replacing an edge picture never marks the wrap itself out of date.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrintedEdgesSnapshot {
    pub page_count: u32,
    #[serde(flatten)]
    pub setup: CoverPrintSetup,
    pub pdf_standard: String,
    pub geometry_version: u32,
    pub render_contract_version: u32,
    pub design_sha256: String,
    pub metadata: CoverMetadataSnapshot,
    #[serde(default)]
    pub top_artwork_sha256: String,
    #[serde(default)]
    pub side_artwork_sha256: String,
    #[serde(default)]
    pub bottom_artwork_sha256: String,
}

impl PrintedEdgesSnapshot {
    pub fn from_inputs(
        setup: &CoverPrintSetup,
        design_sha256: &str,
        digests: &PrintedEdgeDigests,
        page_count: u32,
        metadata: CoverMetadataSnapshot,
    ) -> Self {
        Self {
            page_count,
            setup: CoverPrintSetup {
                spine: setup.spine_for_page_count(page_count),
                ..setup.clone()
            },
            pdf_standard: WrapPdfStandard::CURRENT.snapshot_key().to_string(),
            geometry_version: COVER_GEOMETRY_VERSION,
            render_contract_version: PRINTED_EDGES_RENDER_CONTRACT_VERSION,
            design_sha256: design_sha256.to_string(),
            metadata,
            top_artwork_sha256: digests.top_sha256.clone(),
            side_artwork_sha256: digests.side_sha256.clone(),
            bottom_artwork_sha256: digests.bottom_sha256.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrintedEdgesLastExport {
    pub path: String,
    pub exported_at: String,
    pub snapshot: PrintedEdgesSnapshot,
}

/// A design name is a file stem, never a path.
pub fn validate_design_name(name: &str) -> Result<(), String> {
    let invalid = name.is_empty()
        || name == "."
        || name == ".."
        || name.starts_with('.')
        || name.ends_with('.')
        || name.ends_with(' ')
        || name.chars().any(|character| {
            character.is_control()
                || matches!(
                    character,
                    '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
                )
        });
    if invalid {
        return Err(format!("design name {name:?} is not a plain file name"));
    }
    Ok(())
}

/// Local export receipts: the snapshots of generated artifacts on this machine.
///
/// These are derived observations about ignored PDFs, not book data. They live
/// in the ignored `exports/receipts.json`, never in the versioned config.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CoverReceipts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_export: Option<CoverLastExport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_printed_edges: Option<PrintedEdgesLastExport>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pdf_profiles: BTreeMap<PdfPageProfile, ProfileReceipts>,
}

impl CoverReceipts {
    pub fn is_empty(&self) -> bool {
        self.last_export.is_none()
            && self.last_printed_edges.is_none()
            && self.pdf_profiles.values().all(|profile| {
                profile.last_export.is_none() && profile.last_printed_edges.is_none()
            })
    }

    pub fn validate(&self) -> Result<(), String> {
        if self
            .last_export
            .as_ref()
            .is_some_and(|last| last.path != COVER_EXPORT_PATH)
        {
            return Err("invalid legacy wrap export path".into());
        }
        if self
            .last_printed_edges
            .as_ref()
            .is_some_and(|last| last.path != COVER_PRINTED_EDGES_PATH)
        {
            return Err("invalid printed edges export path".into());
        }
        if self
            .last_printed_edges
            .as_ref()
            .is_some_and(|last| last.snapshot.page_count == 0)
        {
            return Err("printed edges page count must be greater than zero".to_string());
        }
        for (profile, receipts) in &self.pdf_profiles {
            if receipts
                .last_export
                .as_ref()
                .is_some_and(|last| last.path != cover_wrap_path(Some(*profile)))
            {
                return Err(format!("invalid {} wrap export path", profile.label()));
            }
            if receipts
                .last_printed_edges
                .as_ref()
                .is_some_and(|last| last.path != cover_edges_path(Some(*profile)))
            {
                return Err(format!(
                    "invalid {} printed edges export path",
                    profile.label()
                ));
            }
            if receipts
                .last_printed_edges
                .as_ref()
                .is_some_and(|last| last.snapshot.page_count == 0)
            {
                return Err(format!(
                    "invalid {} printed edges page count",
                    profile.label()
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ProfileReceipts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_export: Option<CoverLastExport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_printed_edges: Option<PrintedEdgesLastExport>,
}

/// Durable settings together with this machine's local export receipts.
///
/// Only `config` is stored in the versioned `config.json`; `receipts` is stored
/// beside the ignored exports. Keeping the combined in-memory value lets the
/// freshness policy compare both without making presentation read two files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverState {
    pub config: CoverConfig,
    pub receipts: CoverReceipts,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverConfig {
    pub format: String,
    pub version: u64,
    pub design: CoverDesignRef,
    pub print_setup: CoverPrintSetup,
    /// The operator's final interior page count, persisted so freshness can
    /// notice a changed count before the next export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interior_page_count: Option<u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pdf_profiles: BTreeMap<PdfPageProfile, ProfileWrap>,
}

use crate::utilities::types::PdfPageProfile;

pub fn cover_wrap_path(profile: Option<PdfPageProfile>) -> String {
    match profile {
        Some(profile) => format!(".iriebook/covers/exports/{}/wrap.pdf", profile.path_key()),
        None => COVER_EXPORT_PATH.to_string(),
    }
}

pub fn cover_measurements_path(profile: Option<PdfPageProfile>) -> String {
    match profile {
        Some(profile) => format!(
            ".iriebook/covers/exports/{}/{}",
            profile.path_key(),
            COVER_MEASUREMENTS_FILENAME
        ),
        None => format!(".iriebook/covers/exports/{COVER_MEASUREMENTS_FILENAME}"),
    }
}

pub fn cover_edges_path(profile: Option<PdfPageProfile>) -> String {
    match profile {
        Some(profile) => format!(
            ".iriebook/covers/exports/{}/printed_edges.pdf",
            profile.path_key()
        ),
        None => COVER_PRINTED_EDGES_PATH.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileWrap {
    pub print_setup: CoverPrintSetup,
    pub interior_page_count: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverExportState {
    NeverExported,
    Current,
    DesignChanged,
    OutOfDate,
    Missing,
}

impl CoverExportState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NeverExported => "never_exported",
            Self::Current => "current",
            Self::DesignChanged => "design_changed",
            Self::OutOfDate => "out_of_date",
            Self::Missing => "missing",
        }
    }
}

/// Pure export-freshness policy. The UI displays this result; it never compares fields.
pub fn cover_export_state(
    last: Option<&CoverLastExport>,
    current: &CoverExportSnapshot,
    export_exists: bool,
) -> CoverExportState {
    let Some(last) = last else {
        return CoverExportState::NeverExported;
    };
    if !export_exists {
        return CoverExportState::Missing;
    }
    if &last.snapshot == current {
        return CoverExportState::Current;
    }
    let mut previous = last.snapshot.clone();
    let mut next = current.clone();
    previous.design_sha256.clear();
    next.design_sha256.clear();
    if previous == next {
        CoverExportState::DesignChanged
    } else {
        CoverExportState::OutOfDate
    }
}

/// Freshness policy for `printed_edges.pdf`, independent of the wrap record.
pub fn cover_printed_edges_state(
    last: Option<&PrintedEdgesLastExport>,
    current: &PrintedEdgesSnapshot,
    export_exists: bool,
) -> CoverExportState {
    let Some(last) = last else {
        return CoverExportState::NeverExported;
    };
    if !export_exists {
        return CoverExportState::Missing;
    }
    if &last.snapshot == current {
        return CoverExportState::Current;
    }
    let mut previous = last.snapshot.clone();
    let mut next = current.clone();
    previous.design_sha256.clear();
    next.design_sha256.clear();
    if previous == next {
        CoverExportState::DesignChanged
    } else {
        CoverExportState::OutOfDate
    }
}

impl CoverConfig {
    pub fn new(design: CoverDesignRef, print_setup: CoverPrintSetup) -> Self {
        Self {
            format: COVER_FORMAT.to_string(),
            version: COVER_VERSION,
            design,
            print_setup,
            interior_page_count: None,
            pdf_profiles: Default::default(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.format != COVER_FORMAT {
            return Err(format!(
                "cover config format is {:?}; expected {COVER_FORMAT:?}",
                self.format
            ));
        }
        if self.version != COVER_VERSION {
            return Err(format!(
                "cover config version {} is unsupported; this build supports {COVER_VERSION}",
                self.version
            ));
        }
        validate_design_name(&self.design.name)?;
        if !crate::utilities::hash::is_lowercase_sha256(&self.design.sha256) {
            return Err("cover design identity must be a lowercase SHA-256".to_string());
        }
        if self.interior_page_count == Some(0) {
            return Err("interior page count must be greater than zero".to_string());
        }
        self.print_setup.validate()?;
        for (profile, wrap) in &self.pdf_profiles {
            wrap.print_setup.validate()?;
            let trim = profile.trim_mm();
            if (wrap.print_setup.trim_mm.width_mm - trim.width_mm).abs() > 1e-6
                || (wrap.print_setup.trim_mm.height_mm - trim.height_mm).abs() > 1e-6
                || wrap.interior_page_count == Some(0)
            {
                return Err(format!(
                    "invalid {} wrap trim or page count",
                    profile.label()
                ));
            }
        }
        Ok(())
    }
}

fn require_positive(value: f64, label: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{label} must be finite and greater than zero"));
    }
    Ok(())
}

fn require_non_negative(value: f64, label: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 {
        return Err(format!("{label} must be finite and non-negative"));
    }
    Ok(())
}

fn require_page_count(value: u32) -> Result<(), String> {
    if value == 0 {
        return Err("interior page count must be greater than zero".to_string());
    }
    Ok(())
}

#[cfg(test)]
#[path = "cover_storage_tests.rs"]
mod tests;
