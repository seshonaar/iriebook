//! Neutral template facts and roles.
//!
//! The DesignCraft adapter reports these facts. The print-cover engine owns the
//! conformance decision and the target geometry.

use crate::utilities::print_cover::PanelRole;

/// An authored front frame with this name may be cropped to fill print bleed.
pub const FRONT_ARTWORK_PANEL_NAME: &str = "Replace this picture";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrontArtworkFact {
    pub id: u64,
    pub bounds_pt: [f64; 4],
}

pub fn front_artwork(panels: &[TemplatePanelFact]) -> Option<FrontArtworkFact> {
    panels.iter().find_map(|panel| {
        if panel.role != Some(PanelRole::Front) || panel.name != FRONT_ARTWORK_PANEL_NAME {
            return None;
        }
        Some(FrontArtworkFact {
            id: panel.id?,
            bounds_pt: panel.bounds_pt?,
        })
    })
}

/// Map a template item or group name to the role it declares.
pub fn panel_role_from_name(name: &str) -> Option<PanelRole> {
    let normalized = name.trim().to_ascii_lowercase();
    if normalized == "spine" || normalized.starts_with("spine ") {
        Some(PanelRole::Spine)
    } else if normalized == "front" || normalized.starts_with("front ") {
        Some(PanelRole::Front)
    } else if normalized == "back" || normalized.starts_with("back ") {
        Some(PanelRole::Back)
    } else if normalized == "background"
        || normalized == "full-bleed background"
        || normalized == "full bleed background"
    {
        Some(PanelRole::Background)
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TemplatePanelFact {
    pub id: Option<u64>,
    pub name: String,
    pub kind: String,
    /// Neutral grouping fact. The adapter translates the tool's kind spelling here.
    pub is_group: bool,
    /// True for authored/named items. Retained unnamed safety facts are not move targets.
    pub is_authored: bool,
    pub role: Option<PanelRole>,
    pub bounds_pt: Option<[f64; 4]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateField {
    pub name: String,
    pub uses: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TemplateFacts {
    pub page_count: u32,
    pub facing_pages: bool,
    pub page_width_pt: f64,
    pub page_height_pt: f64,
    pub fold_guides_x_pt: Vec<f64>,
    pub panels: Vec<TemplatePanelFact>,
    pub fields: Vec<TemplateField>,
}
