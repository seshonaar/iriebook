//! Neutral template facts and roles.
//!
//! The DesignCraft adapter reports these facts. The print-cover engine owns the
//! conformance decision and the target geometry.

use crate::utilities::print_cover::PanelRole;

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
    pub id: u64,
    pub name: String,
    pub kind: String,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateProblemKind {
    PageCount,
    FacingPages,
    FoldGuides,
    Baseline,
    MissingPanel,
    MissingField,
    FieldPlacement,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateProblem {
    pub kind: TemplateProblemKind,
    pub message: String,
}

impl TemplateProblem {
    pub fn new(kind: TemplateProblemKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}
