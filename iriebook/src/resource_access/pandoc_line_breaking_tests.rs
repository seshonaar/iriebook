use super::*;
use std::fs;
use std::process::Command;
use tempfile::TempDir;

fn render_latex(markdown: &str) -> String {
    let temp_dir = TempDir::new().unwrap();
    let output_pdf = temp_dir.path().join("book.pdf");
    let filter_path = write_pdf_lua_filter(&output_pdf).unwrap();
    let markdown_path = temp_dir.path().join("book.md");
    fs::write(&markdown_path, markdown).unwrap();
    let output = Command::new(resolve_pandoc_path())
        .arg(&markdown_path)
        .arg("-t")
        .arg("latex")
        .arg("--lua-filter")
        .arg(&filter_path)
        .output()
        .expect("pandoc must be available for PDF filter tests");
    assert!(
        output.status.success(),
        "pandoc failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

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

#[test]
fn pdf_scene_break_keeps_ornament_with_following_text() {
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

    assert!(include.contains("\\usepackage{needspace}"));
    assert!(include.contains("\\par\\Needspace*{\\dimexpr 5\\baselineskip + 2em\\relax}%"));
    assert!(include.contains("\\vspace{1em}\\nopagebreak\\par%"));
}

#[test]
fn pdf_header_keeps_single_line_paragraphs_with_preceding_text() {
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

    assert!(include.contains("\\newsavebox{\\irieSingleLineMeasureBox}"));
    assert!(include.contains("\\newcommand{\\irieKeepSingleLineWithPrevious}[1]{%"));
    assert!(include.contains("\\sbox{\\irieSingleLineMeasureBox}{#1}%"));
    assert!(
        include.contains(
            "\\ifdim\\wd\\irieSingleLineMeasureBox>\\dimexpr\\linewidth-\\parindent\\relax"
        )
    );
    assert!(include.contains("\\nopagebreak"));
}

#[test]
fn pdf_filter_guards_paragraphs_with_single_line_measure() {
    let latex = render_latex("Short paragraph.\n\nA longer paragraph with several words.\n");

    assert!(
        latex.contains("\\irieKeepSingleLineWithPrevious{Short paragraph.}"),
        "{latex}"
    );
    assert!(
        latex.contains("\\irieKeepSingleLineWithPrevious{A longer paragraph with several words.}"),
        "{latex}"
    );
}

#[test]
fn pdf_filter_escapes_single_line_measure_text() {
    let latex = render_latex("Costs 100% & more_#1.\n");

    assert!(
        latex.contains("\\irieKeepSingleLineWithPrevious{Costs 100\\% \\& more\\_\\#1.}"),
        "{latex}"
    );
}

#[test]
fn pdf_filter_does_not_guard_page_break_figure_paragraph() {
    let latex = render_latex("![Map](images/map.png){.page-break}\n");

    assert!(
        !latex.contains("\\irieKeepSingleLineWithPrevious"),
        "{latex}"
    );
}
