//! Versioned book-local DesignCraft cover configuration.
//!
//! This is the storage contract, not the renderer. Paths are book-relative and
//! the executable path is intentionally absent.

use crate::utilities::cover_metadata::CoverMergeFields;
use crate::utilities::print_cover::{Bleed, PaperTrim, PaperbackBinding, SpineWidth};
use serde::{Deserialize, Serialize};

pub const COVER_FORMAT: &str = "iriebook-designcraft-cover";
pub const COVER_VERSION: u64 = 1;
pub const COVER_GEOMETRY_VERSION: u32 = 1;
pub const COVER_RENDER_CONTRACT_VERSION: u32 = 1;
pub const COVER_TEMPLATE_PATH: &str = ".iriebook/covers/template.designcraft";
pub const COVER_CONFIG_PATH: &str = ".iriebook/covers/config.json";
pub const COVER_EXPORT_PATH: &str = ".iriebook/covers/exports/wrap.pdf";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverTemplateRef {
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverPrintSetup {
    pub binding: PaperbackBinding,
    /// Operator-facing setup labels. These are provenance, not geometry or presets.
    pub printer: String,
    pub interior_paper: String,
    pub cover_stock: String,
    pub cover_finish: String,
    pub trim_mm: PaperTrim,
    pub bleed_mm: Bleed,
    pub fold_safety_mm: f64,
    pub minimum_spine_lettering_mm: f64,
    pub spine: SpineWidth,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverMetadataSnapshot {
    pub title: String,
    pub series: String,
    pub volume: String,
    pub author: String,
    pub blurb: String,
}

impl From<&CoverMergeFields> for CoverMetadataSnapshot {
    fn from(fields: &CoverMergeFields) -> Self {
        Self {
            title: fields.title.clone(),
            series: fields.series.clone().unwrap_or_default(),
            volume: fields.volume.clone().unwrap_or_default(),
            author: fields.author.clone(),
            blurb: fields.blurb.clone().unwrap_or_default(),
        }
    }
}

impl CoverPrintSetup {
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
    pub binding: PaperbackBinding,
    pub pdf_standard: String,
    pub geometry_version: u32,
    pub render_contract_version: u32,
    pub printer: String,
    pub interior_paper: String,
    pub cover_stock: String,
    pub cover_finish: String,
    pub trim_mm: PaperTrim,
    pub bleed_mm: Bleed,
    pub fold_safety_mm: f64,
    pub minimum_spine_lettering_mm: f64,
    pub spine: SpineWidth,
    pub template_sha256: String,
    pub metadata: CoverMetadataSnapshot,
}

impl CoverExportSnapshot {
    /// Snapshot every input that produces the finished wrap artifact.
    pub fn from_inputs(
        setup: &CoverPrintSetup,
        template_sha256: &str,
        page_count: u32,
        metadata: CoverMetadataSnapshot,
    ) -> Self {
        Self {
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
            spine: setup.spine_for_page_count(page_count),
            template_sha256: template_sha256.to_string(),
            metadata,
        }
    }

    /// Compare every persisted input field explicitly. A new snapshot field must be
    /// added here; relying on struct equality alone makes omissions easy to miss.
    pub fn same_inputs(&self, other: &Self) -> bool {
        self.page_count == other.page_count
            && self.binding == other.binding
            && self.pdf_standard == other.pdf_standard
            && self.geometry_version == other.geometry_version
            && self.render_contract_version == other.render_contract_version
            && self.printer == other.printer
            && self.interior_paper == other.interior_paper
            && self.cover_stock == other.cover_stock
            && self.cover_finish == other.cover_finish
            && self.trim_mm == other.trim_mm
            && self.bleed_mm == other.bleed_mm
            && self.fold_safety_mm == other.fold_safety_mm
            && self.minimum_spine_lettering_mm == other.minimum_spine_lettering_mm
            && self.spine == other.spine
            && self.template_sha256 == other.template_sha256
            && self.metadata == other.metadata
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverLastExport {
    pub path: String,
    pub exported_at: String,
    pub pdf_standard: String,
    pub geometry_version: u32,
    pub render_contract_version: u32,
    pub snapshot: CoverExportSnapshot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverConfig {
    pub format: String,
    pub version: u64,
    pub template: CoverTemplateRef,
    pub print_setup: CoverPrintSetup,
    #[serde(default)]
    pub last_export: Option<CoverLastExport>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverExportState {
    NeverExported,
    Current,
    OutOfDate,
    Missing,
}

impl CoverExportState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NeverExported => "never_exported",
            Self::Current => "current",
            Self::OutOfDate => "out_of_date",
            Self::Missing => "missing",
        }
    }
}

/// Pure export-freshness policy. The UI displays this result; it never compares fields.
pub fn cover_export_state(
    config: &CoverConfig,
    current: &CoverExportSnapshot,
    export_exists: bool,
) -> CoverExportState {
    let Some(last) = &config.last_export else {
        return CoverExportState::NeverExported;
    };
    if !export_exists {
        return CoverExportState::Missing;
    }
    if last.snapshot.same_inputs(current) {
        CoverExportState::Current
    } else {
        CoverExportState::OutOfDate
    }
}

impl CoverConfig {
    pub fn new(template: CoverTemplateRef, print_setup: CoverPrintSetup) -> Self {
        Self {
            format: COVER_FORMAT.to_string(),
            version: COVER_VERSION,
            template,
            print_setup,
            last_export: None,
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
        let path = std::path::Path::new(&self.template.path);
        if path.is_absolute()
            || path
                .components()
                .any(|component| matches!(component, std::path::Component::ParentDir))
        {
            return Err(
                "cover template path must be book-relative and must not contain ..".to_string(),
            );
        }
        if !crate::utilities::hash::is_lowercase_sha256(&self.template.sha256) {
            return Err("cover template identity must be a lowercase SHA-256".to_string());
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "cover_storage_tests.rs"]
mod tests;
