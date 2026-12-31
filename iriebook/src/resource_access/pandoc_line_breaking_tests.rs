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
fn pdf_header_uses_bounded_emergency_page_line_extension() {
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

    assert!(include.contains("\\newcommand{\\irieEmergencyPageLine}[1]{%"));
    assert!(include.contains("\\newdimen\\iriePreviousDepth"));
    assert!(include.contains("\\iriePreviousDepth=\\prevdepth"));
    assert!(include.contains(
        "\\setbox\\irieMeasureParagraphBox\\vbox{\\hsize=\\linewidth \\prevdepth=\\iriePreviousDepth #1\\par}%"
    ));
    assert!(!include.contains("\\irieMeasureInterlineGlue"));
    assert!(!include.contains("\\ht\\strutbox"));
    assert!(include.contains("\\newdimen\\irieMeasureProjectedTotal"));
    assert!(include.contains("\\newdimen\\irieMaxPageTotal"));
    assert!(include.contains(
        "\\irieMeasureProjectedTotal=\\dimexpr\\pagetotal+\\irieMeasureParagraphHeight\\relax"
    ));
    assert!(include.contains(
        "\\irieMaxPageTotal=\\dimexpr\\textheight+\\footskip-\\baselineskip+0.5pt\\relax"
    ));
    assert!(include.contains("\\ifdim\\irieMeasureShortage<\\dimexpr\\baselineskip+0.5pt\\relax"));
    assert!(include.contains("\\ifdim\\pagegoal<\\dimexpr\\vsize+0.05pt\\relax"));
    assert!(!include.contains("\\irieNoEmergencyPage"));
    assert!(include.contains("\\ifdim\\irieMeasureProjectedTotal>\\irieMaxPageTotal\\relax"));
    assert!(include.contains("\\ifdim\\irieMeasureRemaining>\\dimexpr\\baselineskip\\relax"));
    assert_eq!(
        include
            .matches("\\enlargethispage{\\dimexpr\\irieMaxPageTotal-\\pagegoal\\relax}%")
            .count(),
        2
    );
    assert!(include.contains(
        "\\ifirieAllowFullPageExtension\n              \\enlargethispage{\\dimexpr\\irieMaxPageTotal-\\pagegoal\\relax}%"
    ));
    assert!(include.contains("\\newif\\ifirieEmergencyPageExtended"));
    assert!(include.contains("\\irieEmergencyPageExtendedtrue"));
    assert!(include.contains(
        "\\ifirieEmergencyPageExtended\\else\n    \\ifirieAllowFullPageExtension\n      \\sbox{\\irieSingleLineMeasureBox}{#1}%"
    ));
    assert!(include.contains(
        "\\ifdim\\wd\\irieSingleLineMeasureBox>\\dimexpr\\linewidth-\\parindent\\relax\n      \\else\n        \\nopagebreak"
    ));
    assert!(include.contains("\\global\\irieAllowFullPageExtensionfalse"));
    assert!(!include.contains("\\irieKeepSingleLineWithPrevious"));
}

#[test]
fn pdf_header_uses_page_geometry_not_page_type_for_emergency_lines() {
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

    assert!(!include.contains("\\irieNoEmergencyPage"));
    assert!(
        include.contains("\\renewcommand{\\chapterheadstartvskip}{\\vspace{0.15\\textheight}}")
    );
    assert!(include.contains(
        "\\newcommand{\\irieSceneBreak}[1]{%\n  \\par\\Needspace*{\\dimexpr 5\\baselineskip + 2em\\relax}%\n  \\vspace{1em}%"
    ));
}

#[test]
fn pdf_filter_emits_emergency_page_line_measurement_for_body_paragraphs() {
    let latex = render_latex("Short paragraph.\n\nA longer paragraph with several words.\n");

    assert!(
        latex.contains("\\irieEmergencyPageLine{Short paragraph.}"),
        "{latex}"
    );
    assert!(
        latex.contains("\\irieEmergencyPageLine{A longer paragraph with several words.}"),
        "{latex}"
    );
    assert_eq!(
        latex.matches("\\irieEmergencyPageLine{").count(),
        2,
        "{latex}"
    );
    assert!(
        !latex.contains("\\irieKeepSingleLineWithPrevious"),
        "{latex}"
    );
}

#[test]
fn pdf_filter_escapes_emergency_measure_text() {
    let latex = render_latex("Costs 100% & more_#1.\n");

    assert!(
        latex.contains("\\irieEmergencyPageLine{Costs 100\\% \\& more\\_\\#1.}"),
        "{latex}"
    );
}

#[test]
fn pdf_filter_measures_inline_formatting_as_plain_text() {
    let latex = render_latex("A *short* **rich** paragraph.\n");

    assert!(
        latex.contains("\\irieEmergencyPageLine{A short rich paragraph.}"),
        "{latex}"
    );
}

#[test]
fn pdf_filter_does_not_guard_page_break_figure_paragraph() {
    let latex = render_latex("![Map](images/map.png){.page-break}\n");

    assert!(!latex.contains("\\irieEmergencyPageLine"), "{latex}");
}

#[test]
fn pdf_filter_allows_full_page_emergency_line_before_document_end() {
    let latex = render_latex("Final line.\n");

    assert!(
        latex.contains(
            "\\global\\irieAllowFullPageExtensiontrue\\irieEmergencyPageLine{Final line.}"
        ),
        "{latex}"
    );
}

#[test]
fn pdf_filter_allows_full_page_emergency_line_before_chapter_heading() {
    let latex = render_latex("Final line.\n\n# Next Chapter\n\nBody line.\n\nAnother line.\n");

    assert!(
        latex.contains(
            "\\global\\irieAllowFullPageExtensiontrue\\irieEmergencyPageLine{Final line.}"
        ),
        "{latex}"
    );
    assert!(
        !latex.contains(
            "\\global\\irieAllowFullPageExtensiontrue\\irieEmergencyPageLine{Body line.}"
        ),
        "{latex}"
    );
    assert!(
        latex.contains(
            "\\global\\irieAllowFullPageExtensiontrue\\irieEmergencyPageLine{Another line.}"
        ),
        "{latex}"
    );
}

#[test]
fn pdf_filter_allows_full_page_emergency_line_before_content_image_clear() {
    let latex = render_latex(
        "Final line.\n\n```{=latex}\n\\irieClearToEvenPage\n```\n\nBody line.\n\nAnother line.\n",
    );

    assert!(
        latex.contains(
            "\\global\\irieAllowFullPageExtensiontrue\\irieEmergencyPageLine{Final line.}"
        ),
        "{latex}"
    );
    assert!(
        !latex.contains(
            "\\global\\irieAllowFullPageExtensiontrue\\irieEmergencyPageLine{Body line.}"
        ),
        "{latex}"
    );
}

#[test]
fn pdf_filter_allows_full_page_emergency_line_before_scene_break() {
    let latex = render_latex(
        "Final line.\n\n<div class='scene-break'></div>\n\nBody line.\n\nAnother line.\n",
    );

    assert!(
        latex.contains(
            "\\global\\irieAllowFullPageExtensiontrue\\irieEmergencyPageLine{Final line.}"
        ),
        "{latex}"
    );
    assert!(
        !latex.contains(
            "\\global\\irieAllowFullPageExtensiontrue\\irieEmergencyPageLine{Body line.}"
        ),
        "{latex}"
    );
}

#[test]
fn pdf_filter_does_not_allow_full_page_emergency_line_between_consecutive_paragraphs() {
    let latex = render_latex("First line.\n\nSecond line.\n\nThird line.\n");

    assert!(
        !latex.contains(
            "\\global\\irieAllowFullPageExtensiontrue\\irieEmergencyPageLine{First line.}"
        ),
        "{latex}"
    );
    assert!(
        !latex.contains(
            "\\global\\irieAllowFullPageExtensiontrue\\irieEmergencyPageLine{Second line.}"
        ),
        "{latex}"
    );
    assert!(
        latex.contains(
            "\\global\\irieAllowFullPageExtensiontrue\\irieEmergencyPageLine{Third line.}"
        ),
        "{latex}"
    );
}
