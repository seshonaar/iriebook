use super::*;
use tempfile::TempDir;

#[test]
fn pdf_header_uses_normal_first_pass_line_breaking_without_pretolerance_override() {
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

    assert!(!include.contains("\\pretolerance"));
    assert!(include.contains("\\hyphenpenalty=10000"));
    assert!(include.contains("\\exhyphenpenalty=10000"));
    assert!(include.contains("\\tolerance=2000"));
    assert!(include.contains("\\emergencystretch=2em"));
}

#[test]
fn pdf_header_suppresses_single_line_widows_and_orphans() {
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

    assert!(include.contains("\\clubpenalty=10000"));
    assert!(include.contains("\\widowpenalty=10000"));
    assert!(include.contains("\\displaywidowpenalty=10000"));
    assert!(include.contains("\\raggedbottom"));
}
