//! Versioned book-local DesignCraft cover configuration.
//!
//! This is the storage contract, not the renderer. Paths are book-relative and
//! the executable path is intentionally absent.

use crate::utilities::cover_metadata::CoverMergeFields;
use crate::utilities::print_cover::{Bleed, PaperTrim, PaperbackBinding, SpineWidth};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverMetadataSnapshot {
    pub title: String,
    pub series: String,
    pub volume: String,
    pub author: String,
    pub blurb: String,
    /// Scalars from the book's `cover.yaml`, keyed by merge-field name.
    #[serde(default)]
    pub extras: BTreeMap<String, String>,
}

impl From<&CoverMergeFields> for CoverMetadataSnapshot {
    fn from(fields: &CoverMergeFields) -> Self {
        Self {
            title: fields.title.clone(),
            series: fields.series.clone().unwrap_or_default(),
            volume: fields.volume.clone().unwrap_or_default(),
            author: fields.author.clone(),
            blurb: fields.blurb.clone().unwrap_or_default(),
            extras: fields.extras.clone(),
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
            setup: CoverPrintSetup {
                spine: setup.spine_for_page_count(page_count),
                ..setup.clone()
            },
            pdf_standard: "pdf_x_4".to_string(),
            geometry_version: COVER_GEOMETRY_VERSION,
            render_contract_version: COVER_RENDER_CONTRACT_VERSION,
            template_sha256: template_sha256.to_string(),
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverConfig {
    pub format: String,
    pub version: u64,
    pub template: CoverTemplateRef,
    pub print_setup: CoverPrintSetup,
    /// The operator's final interior page count, persisted so freshness can
    /// notice a changed count before the next export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interior_page_count: Option<u32>,
    #[serde(default)]
    pub last_export: Option<CoverLastExport>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub pdf_profiles: std::collections::BTreeMap<PdfPageProfile, ProfileWrap>,
}

use crate::utilities::types::PdfPageProfile;

pub fn cover_wrap_path(profile: Option<PdfPageProfile>) -> String {
    match profile {
        Some(profile) => format!(".iriebook/covers/exports/{}/wrap.pdf", profile.path_key()),
        None => COVER_EXPORT_PATH.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileWrap {
    pub print_setup: CoverPrintSetup,
    pub interior_page_count: Option<u32>,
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
    if &last.snapshot == current {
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
            interior_page_count: None,
            last_export: None,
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
        if self.interior_page_count == Some(0) {
            return Err("interior page count must be greater than zero".to_string());
        }
        self.print_setup.validate()?;
        if self
            .last_export
            .as_ref()
            .is_some_and(|last| last.path != COVER_EXPORT_PATH)
        {
            return Err("invalid legacy wrap export path".into());
        }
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
            if wrap
                .last_export
                .as_ref()
                .is_some_and(|last| last.path != cover_wrap_path(Some(*profile)))
            {
                return Err(format!("invalid {} wrap export path", profile.label()));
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
