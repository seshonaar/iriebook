//! Human-readable physical measurements for an exported paperback wrap.
//!
//! The report is a pure formatting engine over the same resolved geometry and
//! snapshot that produce `wrap.pdf`. It performs no I/O and owns no export
//! policy; the manager supplies neutral facts and the resource layer publishes
//! the text beside the PDF.

use crate::utilities::cover_storage::{CoverMetadataSnapshot, CoverPrintSetup};
use crate::utilities::print_cover::{
    PaperbackBinding, PaperbackWrapGeometry, Rect, SpineWidth, TemplateBaseline, mm_to_points,
};
use crate::utilities::printed_edges::{PrintedEdge, PrintedEdgesPlan};
use crate::utilities::types::PdfPageProfile;
use crate::utilities::wrap_pdf_standard::WrapPdfStandard;
use std::fmt::Write;

/// Everything the wrap measurement report may display. Optional values are
/// printed as `(not set)` so the layout stays deterministic.
pub struct CoverMeasurementInput<'a> {
    pub exported_at: &'a str,
    pub export_path: &'a str,
    pub measurements_path: &'a str,
    pub profile: Option<PdfPageProfile>,
    pub design_name: &'a str,
    pub setup: &'a CoverPrintSetup,
    pub page_count: u32,
    pub geometry: &'a PaperbackWrapGeometry,
    pub baseline: &'a TemplateBaseline,
    pub metadata: &'a CoverMetadataSnapshot,
    pub pdf_standard: WrapPdfStandard,
    pub design_sha256: &'a str,
    pub front_artwork_sha256: &'a str,
    pub wrap_artwork_sha256: &'a str,
    /// `Some` only when printed edges are configured; `Err` carries the
    /// geometry refusal so a configured edge job is never silently omitted.
    pub printed_edges: Option<&'a Result<PrintedEdgesPlan, String>>,
}

pub fn render_cover_measurements(input: &CoverMeasurementInput<'_>) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "IrieBook cover wrap measurements");
    let _ = writeln!(out, "================================");
    let _ = writeln!(out);

    write_schematic(&mut out, input);
    write_job(&mut out, input);
    write_setup(&mut out, input);
    write_spine(&mut out, input);
    write_baseline(&mut out, input);
    write_geometry(&mut out, input);
    write_printed_edges(&mut out, input);

    out
}

fn write_schematic(out: &mut String, input: &CoverMeasurementInput<'_>) {
    let geometry = input.geometry;
    let _ = writeln!(out, "Cover schematic (unfolded back - spine - front)");
    let _ = writeln!(out, "---------------------------------------------");
    let _ = writeln!(
        out,
        r#"      <-- 1 --------------------------------------------------------------->
    +-----------------------------------------------------------------------+ ^
    | 2                                                                     | |
    |     <-- 3 ------------------------------------------------------->    | |
    |                          9         10                                 | |
    | ^ +-----------------------+---------+-----------------------------+   | |
    | | |                       |:       :|                             |   | |
    | | |                       |:       :|                             |   | |
    | | | BACK                  |: SPINE :| FRONT                       |   | | 4
    |5| |                       |:       :|                             |   | |
    | | |                       |:  11   :|                             |   | |
    | | |                       |:       :|                             |   | |
    | | |                       |:       :|                             |   | |
    | v +-----------------------+---------+-----------------------------+   | |
    |                                                                       | |
    |   |<------- 6 back ------>|<-- 7 -->|<--------- 8 front --------->|   | |
    |                                                                       | |
    +-----------------------------------------------------------------------+ v"#
    );
    let _ = writeln!(out, "Schematic key");
    let _ = writeln!(out, "-------------");
    line(
        out,
        " 1. Media width (with bleed)",
        mm_pt(geometry.media_width_mm),
    );
    line(
        out,
        " 2. Bleed (top / right / bottom / left)",
        format!(
            "{} / {} / {} / {}",
            mm_pt(geometry.bleed.top_mm),
            mm_pt(geometry.bleed.right_mm),
            mm_pt(geometry.bleed.bottom_mm),
            mm_pt(geometry.bleed.left_mm)
        ),
    );
    line(
        out,
        " 3. Wrap page width (without bleed)",
        mm_pt(geometry.page_width_mm),
    );
    line(
        out,
        " 4. Media height (with bleed)",
        mm_pt(geometry.media_height_mm),
    );
    line(
        out,
        " 5. Wrap page height / trim height (without bleed)",
        mm_pt(geometry.page_height_mm),
    );
    line(
        out,
        " 6. Back panel width",
        mm_pt(geometry.back_panel.width()),
    );
    line(out, " 7. Spine width", mm_pt(geometry.spine_panel.width()));
    line(
        out,
        " 8. Front panel width",
        mm_pt(geometry.front_panel.width()),
    );
    line(
        out,
        " 9. Back/spine fold guide x",
        mm_pt(geometry.fold_guides_x_mm[0]),
    );
    line(
        out,
        "10. Spine/front fold guide x",
        mm_pt(geometry.fold_guides_x_mm[1]),
    );
    line(
        out,
        "11. Spine safe area",
        format!(
            "{}; fold safety {}",
            rect(geometry.spine_safe_area),
            mm_pt(input.setup.fold_safety_mm)
        ),
    );
    let _ = writeln!(out);
}

fn write_job(out: &mut String, input: &CoverMeasurementInput<'_>) {
    let metadata = input.metadata;
    let _ = writeln!(out, "Job");
    let _ = writeln!(out, "---");
    line(out, "Title", text_or_unset(&metadata.title));
    line(out, "Author", text_or_unset(&metadata.author));
    line(out, "Series", text_or_unset(&metadata.series));
    line(out, "Volume", text_or_unset(&metadata.volume));
    line(out, "ISBN", text_or_unset(&metadata.isbn));
    line(
        out,
        "Profile",
        match input.profile {
            Some(profile) => format!("{} ({})", profile.label(), profile.path_key()),
            None => "Legacy (no PDF profile)".to_string(),
        },
    );
    line(
        out,
        "PDF standard",
        format!(
            "{} ({})",
            input.pdf_standard.reported_label(),
            input.pdf_standard.snapshot_key()
        ),
    );
    line(out, "Binding", binding_name(input.setup.binding));
    line(out, "Printer", text_or_unset(&input.setup.printer));
    line(
        out,
        "Interior paper",
        text_or_unset(&input.setup.interior_paper),
    );
    line(out, "Cover stock", text_or_unset(&input.setup.cover_stock));
    line(
        out,
        "Cover finish",
        text_or_unset(&input.setup.cover_finish),
    );
    line(
        out,
        "Final interior page count",
        input.page_count.to_string(),
    );
    line(out, "Design", text_or_unset(input.design_name));
    line(out, "Design SHA-256", input.design_sha256);
    line(
        out,
        "Use front artwork on wrap",
        yes_no(input.setup.use_front_artwork_on_wrap),
    );
    line(
        out,
        "Front artwork SHA-256",
        hash_or_unused(input.front_artwork_sha256),
    );
    line(
        out,
        "Wrap artwork SHA-256",
        hash_or_unused(input.wrap_artwork_sha256),
    );
    line(out, "Exported at", input.exported_at);
    line(out, "Export PDF", input.export_path);
    line(out, "Measurements file", input.measurements_path);
    let _ = writeln!(out);
}

fn write_setup(out: &mut String, input: &CoverMeasurementInput<'_>) {
    let setup = input.setup;
    let _ = writeln!(out, "Print setup");
    let _ = writeln!(out, "-----------");
    line(
        out,
        "Trim",
        size_mm_pt(setup.trim_mm.width_mm, setup.trim_mm.height_mm),
    );
    line(out, "Bleed top", mm_pt(setup.bleed_mm.top_mm));
    line(out, "Bleed right", mm_pt(setup.bleed_mm.right_mm));
    line(out, "Bleed bottom", mm_pt(setup.bleed_mm.bottom_mm));
    line(out, "Bleed left", mm_pt(setup.bleed_mm.left_mm));
    line(
        out,
        "Bleed uniform",
        yes_no(
            input.geometry.bleed.left_mm == input.geometry.bleed.top_mm
                && input.geometry.bleed.top_mm == input.geometry.bleed.right_mm
                && input.geometry.bleed.right_mm == input.geometry.bleed.bottom_mm,
        ),
    );
    line(out, "Fold safety", mm_pt(setup.fold_safety_mm));
    line(
        out,
        "Minimum spine lettering",
        mm_pt(setup.minimum_spine_lettering_mm),
    );
    line(
        out,
        "Spine lettering allowed",
        yes_no(input.geometry.spine_lettering_allowed),
    );
    let _ = writeln!(out);
}

fn write_spine(out: &mut String, input: &CoverMeasurementInput<'_>) {
    let geometry = input.geometry;
    let _ = writeln!(out, "Resolved spine");
    let _ = writeln!(out, "--------------");
    match input.setup.spine {
        SpineWidth::Direct { width_mm } => {
            line(out, "Spine source", "Printer-given width");
            line(out, "Given width", mm_pt(width_mm));
            line(out, "Resolved spine", mm_pt(geometry.spine_width_mm));
        }
        SpineWidth::PerPage {
            thickness_per_page_mm,
            allowance_mm,
            ..
        } => {
            line(out, "Spine source", "Thickness per page");
            line(out, "Page count", input.page_count.to_string());
            line(out, "Thickness per page", mm_pt(thickness_per_page_mm));
            line(out, "Allowance", mm_pt(allowance_mm));
            let _ = writeln!(
                out,
                "Formula: {} pages × {} + {} = {}",
                input.page_count,
                mm_pt(thickness_per_page_mm),
                mm_pt(allowance_mm),
                mm_pt(geometry.spine_width_mm)
            );
            line(out, "Resolved spine", mm_pt(geometry.spine_width_mm));
        }
        SpineWidth::LeafCaliper {
            leaf_caliper_mm,
            allowance_mm,
            ..
        } => {
            line(out, "Spine source", "Leaf caliper");
            line(out, "Page count", input.page_count.to_string());
            line(out, "Leaf caliper", mm_pt(leaf_caliper_mm));
            line(out, "Allowance", mm_pt(allowance_mm));
            let _ = writeln!(
                out,
                "Formula: {} pages × ({} / 2) + {} = {}",
                input.page_count,
                mm_pt(leaf_caliper_mm),
                mm_pt(allowance_mm),
                mm_pt(geometry.spine_width_mm)
            );
            line(out, "Resolved spine", mm_pt(geometry.spine_width_mm));
        }
    }
    let _ = writeln!(out);
}

fn write_baseline(out: &mut String, input: &CoverMeasurementInput<'_>) {
    let baseline = input.baseline;
    let _ = writeln!(out, "Template baseline");
    let _ = writeln!(out, "-----------------");
    line(
        out,
        "Authored trim",
        size_mm_pt(baseline.trim.width_mm, baseline.trim.height_mm),
    );
    line(
        out,
        "Authored page size",
        size_mm_pt(baseline.page_width_mm, baseline.page_height_mm),
    );
    line(out, "Authored spine width", mm_pt(baseline.spine_width_mm));
    line(
        out,
        "Authored back/spine fold x",
        mm_pt(baseline.fold_guides_x_mm[0]),
    );
    line(
        out,
        "Authored spine/front fold x",
        mm_pt(baseline.fold_guides_x_mm[1]),
    );
    line(
        out,
        "Target spine delta",
        signed_mm_pt(input.geometry.spine_width_mm - baseline.spine_width_mm),
    );
    let _ = writeln!(out);
}

fn write_geometry(out: &mut String, input: &CoverMeasurementInput<'_>) {
    let geometry = input.geometry;
    let _ = writeln!(out, "Wrap geometry");
    let _ = writeln!(out, "-------------");
    line(
        out,
        "Trim",
        size_mm_pt(geometry.trim.width_mm, geometry.trim.height_mm),
    );
    line(out, "Spine", mm_pt(geometry.spine_width_mm));
    line(
        out,
        "Wrap page (no bleed)",
        size_mm_pt(geometry.page_width_mm, geometry.page_height_mm),
    );
    line(
        out,
        "Media (with bleed)",
        size_mm_pt(geometry.media_width_mm, geometry.media_height_mm),
    );
    line(
        out,
        "Back/spine fold x",
        mm_pt(geometry.fold_guides_x_mm[0]),
    );
    line(
        out,
        "Spine/front fold x",
        mm_pt(geometry.fold_guides_x_mm[1]),
    );
    line(out, "Back panel", rect(geometry.back_panel));
    line(out, "Spine panel", rect(geometry.spine_panel));
    line(out, "Front panel", rect(geometry.front_panel));
    line(out, "Bleed bounds", rect(geometry.bleed_bounds));
    line(out, "Spine safe area", rect(geometry.spine_safe_area));
    let media_box = format!(
        "[0.000, 0.000, {}, {}] pt",
        pt_number(mm_to_points(geometry.media_width_mm)),
        pt_number(mm_to_points(geometry.media_height_mm))
    );
    line(out, "Derived MediaBox / BleedBox", media_box);
    let trim_box = format!(
        "[{}, {}, {}, {}] pt",
        pt_number(mm_to_points(geometry.bleed.left_mm)),
        pt_number(mm_to_points(geometry.bleed.top_mm)),
        pt_number(mm_to_points(
            geometry.bleed.left_mm + geometry.page_width_mm
        )),
        pt_number(mm_to_points(
            geometry.bleed.top_mm + geometry.page_height_mm
        ))
    );
    line(out, "Derived TrimBox", trim_box);
    let _ = writeln!(out);
}

fn write_printed_edges(out: &mut String, input: &CoverMeasurementInput<'_>) {
    let Some(printed_edges) = input.printed_edges else {
        return;
    };
    let _ = writeln!(out, "Printed edges");
    let _ = writeln!(out, "-------------");
    match printed_edges {
        Ok(plan) => {
            line(out, "Page order", "top, side, bottom");
            line(out, "Bleed uniformly", mm_pt(plan.bleed_mm()));
            for edge in PrintedEdge::ALL {
                let page = plan.page(edge);
                let header = format!("{} edge", edge_title(edge));
                let _ = writeln!(out, "{header}:");
                line(
                    out,
                    "  Face (trim)",
                    size_mm_pt(page.width_mm, page.height_mm),
                );
                line(
                    out,
                    "  Page with bleed",
                    size_mm_pt(page.media_width_mm(), page.media_height_mm()),
                );
                line(
                    out,
                    "  Derived MediaBox / BleedBox",
                    points_box(page.media_box_points()),
                );
                line(out, "  Derived TrimBox", points_box(page.trim_box_points()));
            }
        }
        Err(message) => {
            line(out, "Unavailable", message);
        }
    }
    let _ = writeln!(out);
}

fn line(out: &mut String, label: &str, value: impl AsRef<str>) {
    let _ = writeln!(out, "{label}: {}", value.as_ref());
}

fn binding_name(binding: PaperbackBinding) -> &'static str {
    match binding {
        PaperbackBinding::PerfectBound => "perfect_bound",
        PaperbackBinding::Hinged => "hinged",
        PaperbackBinding::TurnIn => "turn_in",
        PaperbackBinding::Flap => "flap",
    }
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn text_or_unset(value: &str) -> &str {
    if value.trim().is_empty() {
        "(not set)"
    } else {
        value
    }
}

fn hash_or_unused(value: &str) -> &str {
    if value.trim().is_empty() {
        "(not used)"
    } else {
        value
    }
}

fn edge_title(edge: PrintedEdge) -> &'static str {
    match edge {
        PrintedEdge::Top => "Top",
        PrintedEdge::Side => "Side",
        PrintedEdge::Bottom => "Bottom",
    }
}

fn rect(rect: Rect) -> String {
    format!(
        "left {}, top {}, right {}, bottom {}; width {}, height {}",
        mm_pt(rect.left),
        mm_pt(rect.top),
        mm_pt(rect.right),
        mm_pt(rect.bottom),
        mm_pt(rect.width()),
        mm_pt(rect.height())
    )
}

fn size_mm_pt(width_mm: f64, height_mm: f64) -> String {
    format!(
        "{} × {} mm ({} × {} pt)",
        mm_number(width_mm),
        mm_number(height_mm),
        pt_number(mm_to_points(width_mm)),
        pt_number(mm_to_points(height_mm))
    )
}

fn mm_pt(millimetres: f64) -> String {
    format!(
        "{} mm ({} pt)",
        mm_number(millimetres),
        pt_number(mm_to_points(millimetres))
    )
}

fn signed_mm_pt(millimetres: f64) -> String {
    let sign = if clean(millimetres) < 0.0 { "-" } else { "+" };
    let magnitude = millimetres.abs();
    format!(
        "{sign}{} mm ({sign}{} pt)",
        mm_number(magnitude),
        pt_number(mm_to_points(magnitude))
    )
}

fn mm_number(millimetres: f64) -> String {
    format!("{:.3}", clean(millimetres))
}

fn pt_number(points: f64) -> String {
    format!("{:.3}", clean(points))
}

fn points_box(points: [f64; 4]) -> String {
    format!(
        "[{}, {}, {}, {}] pt",
        pt_number(points[0]),
        pt_number(points[1]),
        pt_number(points[2]),
        pt_number(points[3])
    )
}

fn clean(value: f64) -> f64 {
    if value.abs() < 0.0005 { 0.0 } else { value }
}

#[cfg(test)]
#[path = "cover_measurements_tests.rs"]
mod tests;
