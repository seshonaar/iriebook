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

#[test]
fn pdf_copyright_generated_lines_use_page_paragraph_spacing() {
    let temp_dir = TempDir::new().unwrap();
    let output_pdf = temp_dir.path().join("book.pdf");

    let filter_path = write_pdf_lua_filter(&output_pdf).unwrap();
    let filter = fs::read_to_string(filter_path).unwrap();
    let start = filter
        .find("if has_class(el, 'copyright') then")
        .expect("copyright div handler");
    let block = &filter[start..];
    let end = block
        .find("if has_class(el, 'copyright-disclaimer') then")
        .expect("end of copyright div handler");
    let block = &block[..end];

    let begin = block.find("\\\\begin{irieCopyright}").unwrap();
    let group_start = block
        .find("\\\\begingroup\\\\setlength{\\\\parskip}{0.75em}")
        .expect("copyright generated lines should open a paragraph-spacing group");
    let group_end = block
        .find("\\\\endgroup")
        .expect("paragraph-spacing group close");
    let end_env = block.find("\\\\end{irieCopyright}").unwrap();
    assert!(
        begin < group_start && group_start < group_end && group_end < end_env,
        "copyright paragraphs (owner, rights, disclaimer, ISBN and revision) must share page paragraph spacing:\n{block}"
    );
}
