//! Validation for the per-book PDF profile document.
//!
//! The friendly editor writes the same `profile.json` a person could hand-edit,
//! so the document must defend itself: lengths that Pandoc's geometry cannot
//! read, impossible spacing, and empty labels are rejected before the file is
//! overwritten. Measurement strings accept the units the LaTeX geometry package
//! understands; the editor offers a friendlier subset.

use crate::utilities::types::{CopyrightRenderingConfig, PdfProfileDocument};

/// Units accepted in measurement fields, in the spelling Pandoc receives.
const LENGTH_UNITS: [&str; 6] = ["mm", "cm", "in", "pt", "ex", "em"];

/// The smallest and largest line spacing the editor offers.
pub const MIN_LINE_SPACING: f64 = 0.5;
pub const MAX_LINE_SPACING: f64 = 3.0;

/// Every problem that would make this document unsafe to save. An empty list
/// means the document is publishable.
pub fn validate_pdf_profile_document(document: &PdfProfileDocument) -> Vec<String> {
    let mut problems = Vec::new();

    if document.label.trim().is_empty() {
        problems.push("Profile label cannot be empty.".to_string());
    }

    check_length(&mut problems, "Page width", &document.page.width, true);
    check_length(&mut problems, "Page height", &document.page.height, true);
    check_length(
        &mut problems,
        "Font size",
        &document.render.font_size,
        true,
    );
    check_length(
        &mut problems,
        "Inner margin",
        &document.render.inner_margin,
        false,
    );
    check_length(
        &mut problems,
        "Outer margin",
        &document.render.outer_margin,
        false,
    );
    check_length(
        &mut problems,
        "Top margin",
        &document.render.top_margin,
        false,
    );
    check_length(
        &mut problems,
        "Bottom margin",
        &document.render.bottom_margin,
        false,
    );

    if !document.render.line_spacing.is_finite()
        || !(MIN_LINE_SPACING..=MAX_LINE_SPACING).contains(&document.render.line_spacing)
    {
        problems.push(format!(
            "Line spacing must be between {MIN_LINE_SPACING} and {MAX_LINE_SPACING}."
        ));
    }

    if document.render.font_family.trim().is_empty() {
        problems.push("Font family cannot be empty.".to_string());
    }

    if document.render.pdf_engine.trim().is_empty() {
        problems.push("PDF engine cannot be empty.".to_string());
    }

    if let CopyrightRenderingConfig::BibliotecaNationalaRomaniei {
        author_heading,
        title,
        ..
    } = &document.copyright
    {
        if author_heading.trim().is_empty() {
            problems.push("Copyright author heading cannot be empty.".to_string());
        }
        if title.trim().is_empty() {
            problems.push("Copyright title cannot be empty.".to_string());
        }
    }

    problems
}

fn check_length(problems: &mut Vec<String>, field: &str, value: &str, must_be_positive: bool) {
    let Some(number) = parse_length(value) else {
        problems.push(format!(
            "{field} must be a length such as 148mm or 5.83in (got \"{value}\")."
        ));
        return;
    };

    if must_be_positive && number <= 0.0 {
        problems.push(format!("{field} must be greater than zero."));
    } else if !must_be_positive && number < 0.0 {
        problems.push(format!("{field} cannot be negative."));
    }
}

/// Parse a measurement such as `148mm`, `2.2 cm`, or `11pt` into its number.
/// Returns `None` when the unit is unknown or the number is not finite.
pub fn parse_length(value: &str) -> Option<f64> {
    let value = value.trim().to_lowercase();
    let unit = LENGTH_UNITS
        .iter()
        .find(|unit| value.ends_with(*unit))?;
    let number = value[..value.len() - unit.len()].trim();
    let number: f64 = number.parse().ok()?;
    number.is_finite().then_some(number)
}

#[cfg(test)]
#[path = "pdf_profile_tests.rs"]
mod tests;
