use super::*;
use crate::utilities::types::{PdfPageProfile, PdfProfileDocument};

fn document() -> PdfProfileDocument {
    PdfProfileDocument::from(PdfPageProfile::Bookbite.output_profile())
}

#[test]
fn default_documents_are_valid() {
    assert!(validate_pdf_profile_document(&document()).is_empty());
    assert!(
        validate_pdf_profile_document(&PdfProfileDocument::from(
            PdfPageProfile::Draft2Digital.output_profile()
        ))
        .is_empty()
    );
}

#[test]
fn parse_length_reads_supported_units_and_spacing() {
    assert_eq!(parse_length("148mm"), Some(148.0));
    assert_eq!(parse_length("2.2 cm"), Some(2.2));
    assert_eq!(parse_length(" 5.83in "), Some(5.83));
    assert_eq!(parse_length("11pt"), Some(11.0));
    assert_eq!(parse_length("2.2cm"), Some(2.2));
}

#[test]
fn parse_length_rejects_unitless_and_unknown_units() {
    assert_eq!(parse_length("148"), None);
    assert_eq!(parse_length("148furlongs"), None);
    assert_eq!(parse_length("cm"), None);
    assert_eq!(parse_length(""), None);
}

#[test]
fn page_width_must_be_a_length() {
    let mut document = document();
    document.page.width = "wide".to_string();

    let problems = validate_pdf_profile_document(&document);

    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("Page width"));
    assert!(problems[0].contains("\"wide\""));
}

#[test]
fn positive_fields_reject_zero_and_negative_values() {
    let mut document = document();
    document.page.height = "0mm".to_string();
    document.render.font_size = "-11pt".to_string();

    let problems = validate_pdf_profile_document(&document);

    assert_eq!(problems.len(), 2);
    assert!(problems.iter().any(|p| p.contains("Page height")));
    assert!(problems.iter().any(|p| p.contains("Font size")));
}

#[test]
fn margins_accept_zero_but_reject_negative_values() {
    let mut document = document();
    document.render.inner_margin = "0cm".to_string();
    assert!(validate_pdf_profile_document(&document).is_empty());

    document.render.inner_margin = "-1cm".to_string();
    let problems = validate_pdf_profile_document(&document);
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("Inner margin"));
}

#[test]
fn line_spacing_must_stay_within_the_editor_range() {
    let mut document = document();
    document.render.line_spacing = 0.1;
    assert_eq!(
        validate_pdf_profile_document(&document),
        vec!["Line spacing must be between 0.5 and 3.".to_string()]
    );

    document.render.line_spacing = 3.5;
    assert_eq!(validate_pdf_profile_document(&document).len(), 1);

    document.render.line_spacing = 1.35;
    assert!(validate_pdf_profile_document(&document).is_empty());
}

#[test]
fn empty_identity_fields_are_rejected() {
    let mut document = document();
    document.label = "  ".to_string();
    document.render.font_family = String::new();
    document.render.pdf_engine = String::new();

    let problems = validate_pdf_profile_document(&document);

    assert_eq!(problems.len(), 3);
    assert!(problems.iter().any(|p| p.contains("Profile label")));
    assert!(problems.iter().any(|p| p.contains("Font family")));
    assert!(problems.iter().any(|p| p.contains("PDF engine")));
}

#[test]
fn bibliographic_copyright_requires_author_heading_and_title() {
    let mut document = document();
    document.copyright = CopyrightRenderingConfig::BibliotecaNationalaRomaniei {
        author_heading: " ".to_string(),
        title: String::new(),
        title_suffix: "volumul I".to_string(),
        isbn: String::new(),
        catalog_number: String::new(),
    };

    let problems = validate_pdf_profile_document(&document);

    assert_eq!(problems.len(), 2);
    assert!(problems.iter().any(|p| p.contains("author heading")));
    assert!(problems.iter().any(|p| p.contains("Copyright title")));
}

#[test]
fn standard_copyright_needs_no_bibliographic_fields() {
    let mut document = document();
    document.copyright = CopyrightRenderingConfig::Standard;

    assert!(validate_pdf_profile_document(&document).is_empty());
}
