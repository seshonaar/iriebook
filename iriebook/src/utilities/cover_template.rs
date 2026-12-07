//! Neutral template facts and roles.
//!
//! The DesignCraft adapter reports these facts. The print-cover engine owns the
//! conformance decision and the target geometry.

use crate::utilities::print_cover::PanelRole;

/// An authored front frame with this name may be cropped to fill print bleed.
pub const FRONT_ARTWORK_PANEL_NAME: &str = "Replace this picture";

/// Reserved image merge fields the design must bind.
pub const FRONT_ARTWORK_FIELD: &str = "FrontArtwork";
pub const WRAP_ARTWORK_FIELD: &str = "WrapArtwork";

/// Optional ISBN barcode image slot. Present only when the book has a valid
/// ISBN, so designs without the slot keep working.
pub const ISBN_BARCODE_FIELD: &str = "ISBNBarcode";
pub const ISBN_BARCODE_PANEL_NAME: &str = "ISBN Barcode";

/// The blurb text frame and the translucent support panel behind it.
///
/// The design owns the support's fill, opacity, feather, and the gap around the
/// text, so IrieBook only has to keep the panel fitted to the merged text.
pub const BLURB_PANEL_NAME: &str = "Back Blurb";
pub const BLURB_SUPPORT_PANEL_NAME: &str = "Back Blurb Support";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlurbSupportFact {
    pub text_id: u64,
    pub support_id: u64,
    /// Authored gaps `[left, top, right, bottom]` in points.
    pub padding_pt: [f64; 4],
}

/// Find the authored blurb/support pair and the gap the design gives the text.
///
/// The gap is read from the template so changing the look stays a DesignCraft
/// edit. A design without a support panel has no fact and keeps the plain
/// blurb behaviour.
pub fn blurb_support(panels: &[TemplatePanelFact]) -> Option<BlurbSupportFact> {
    let find = |name: &str| {
        panels
            .iter()
            .find(|panel| panel.is_authored && panel.name.trim() == name)
    };
    let text = find(BLURB_PANEL_NAME)?;
    let support = find(BLURB_SUPPORT_PANEL_NAME)?;
    let text_bounds = text.bounds_pt?;
    let support_bounds = support.bounds_pt?;
    let padding = [
        text_bounds[0] - support_bounds[0],
        text_bounds[1] - support_bounds[1],
        support_bounds[2] - text_bounds[2],
        support_bounds[3] - text_bounds[3],
    ];
    if padding.iter().any(|value| !value.is_finite()) {
        return None;
    }
    Some(BlurbSupportFact {
        text_id: text.id?,
        support_id: support.id?,
        padding_pt: padding,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrontArtworkFact {
    pub id: u64,
    pub bounds_pt: [f64; 4],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarcodeSlotFact {
    pub id: u64,
    pub bounds_pt: [f64; 4],
}

/// The optional absolute barcode frame. It sits outside the back group so the
/// panel fit does not scale it; the print plan moves it to the final trim.
pub fn barcode_slot(panels: &[TemplatePanelFact]) -> Option<BarcodeSlotFact> {
    panels.iter().find_map(|panel| {
        if !panel.is_authored || panel.name.trim() != ISBN_BARCODE_PANEL_NAME {
            return None;
        }
        Some(BarcodeSlotFact {
            id: panel.id?,
            bounds_pt: panel.bounds_pt?,
        })
    })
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplatePlaceholderRole {
    Text,
    Image,
    Qr,
    Hyperlink,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TemplatePlaceholderAnchor {
    Text {
        story: u64,
        start: usize,
        end: usize,
    },
    Item {
        id: u64,
        bounds_pt: Option<[f64; 4]>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct TemplatePlaceholderFact {
    pub field: String,
    pub role: TemplatePlaceholderRole,
    pub anchor: TemplatePlaceholderAnchor,
}

impl TemplateFacts {
    /// The single image binding for a reserved field, if the design has one.
    pub fn image_slot(&self, field: &str) -> Option<&TemplatePlaceholderFact> {
        let mut slots = self.placeholders.iter().filter(|placeholder| {
            placeholder.field == field && placeholder.role == TemplatePlaceholderRole::Image
        });
        let first = slots.next()?;
        slots.next().is_none().then_some(first)
    }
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
    pub placeholders: Vec<TemplatePlaceholderFact>,
}

#[cfg(test)]
#[path = "cover_template_tests.rs"]
mod tests;
