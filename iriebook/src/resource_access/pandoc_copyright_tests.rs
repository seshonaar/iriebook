use super::*;
use tempfile::TempDir;

#[test]
fn pdf_copyright_disclaimer_declares_paragraph_spacing() {
    let temp_dir = TempDir::new().unwrap();
    let output_pdf = temp_dir.path().join("book.pdf");

    let include_path = write_pdf_latex_header(
        &output_pdf,
        None,
        &PdfConfig::default(),
        &PdfTitlePageMetadata::default(),
    )
    .unwrap();
    let include = fs::read_to_string(include_path).unwrap();

    let start = include
        .find("\\newenvironment{irieCopyrightDisclaimer}")
        .expect("copyright disclaimer environment");
    let block = &include[start..];
    let end = block
        .find("\\makeatletter")
        .expect("end of copyright environment");
    let block = &block[..end];
    assert!(
        block.contains("\\setlength{\\parskip}{0.75em}"),
        "disclaimer must give paragraphs a visible gap:\n{block}"
    );
}
