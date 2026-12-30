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

fn assert_in_order(haystack: &str, needles: &[&str]) {
    let mut cursor = 0;
    for needle in needles {
        let Some(offset) = haystack[cursor..].find(needle) else {
            panic!("missing {needle:?} after byte {cursor} in:\n{haystack}");
        };
        cursor += offset + needle.len();
    }
}

const PAGE_BREAK_SETUP: &str =
    r"\makeatletter\let\irieSavedFpsFigure\fps@figure\def\fps@figure{p}\makeatother";
const PAGE_BREAK_RESTORE: &str = r"\makeatletter\let\fps@figure\irieSavedFpsFigure\makeatother";

#[test]
fn page_break_figure_keeps_caption_and_breaks_before_and_after() {
    let latex = render_latex(
        "Before.\n\n![The old city](images/map.png){width=60% .page-break .printable-area}\n\nAfter.\n",
    );

    assert_in_order(
        &latex,
        &[
            "Before.",
            r"\clearpage",
            PAGE_BREAK_SETUP,
            r"\begin{figure}",
            r"\includegraphics[width=0.6\linewidth,height=\textheight,keepaspectratio,alt={The old city}]{images/map.png}",
            r"\caption{The old city}",
            r"\end{figure}",
            PAGE_BREAK_RESTORE,
            r"\clearpage",
            "After.",
        ],
    );
}

#[test]
fn page_break_inline_image_splits_surrounding_text() {
    let latex = render_latex(
        "Before text ![Map](images/map.png){width=50% .page-break .printable-area} after text.\n",
    );

    assert!(!latex.contains(r"\caption"));
    assert_in_order(
        &latex,
        &[
            "Before text",
            r"\clearpage",
            r"\begin{figure}[p]\centering",
            r"\includegraphics[width=0.5\linewidth,height=\textheight,keepaspectratio,alt={Map}]{images/map.png}",
            r"\end{figure}",
            r"\clearpage",
            "after text.",
        ],
    );
}

#[test]
fn page_break_image_without_description_gets_no_caption() {
    let latex = render_latex("![](images/map.png){width=60% .page-break .printable-area}\n");

    assert!(!latex.contains(r"\caption"));
    assert_in_order(
        &latex,
        &[
            r"\clearpage",
            r"\begin{figure}[p]\centering",
            r"\includegraphics[width=0.6\linewidth,height=\textheight,keepaspectratio]{images/map.png}",
            r"\end{figure}",
            r"\clearpage",
        ],
    );
}

#[test]
fn page_break_figure_respects_explicit_dimensions_and_default_bounded_fit() {
    let explicit =
        render_latex("![Map](images/map.png){width=60% height=2in .page-break .printable-area}\n");
    assert!(
        explicit.contains(
            r"\includegraphics[width=0.6\linewidth,height=2in,alt={Map}]{images/map.png}"
        )
    );

    let default_fit = render_latex("![Big map](images/big.png){.page-break .printable-area}\n");
    assert!(
        default_fit.contains(r"\includegraphics[keepaspectratio,alt={Big map}]{images/big.png}")
    );
    assert!(default_fit.contains(r"\pandocbounded{"));
    assert!(default_fit.contains(PAGE_BREAK_SETUP), "{default_fit}");
}

#[test]
fn images_without_page_break_keep_default_figure_layout() {
    let latex = render_latex("Before.\n\n![Normal](images/normal.png){width=40%}\n\nAfter.\n");

    assert!(!latex.contains(r"\clearpage"), "{latex}");
    assert!(!latex.contains("fps@figure"), "{latex}");
    assert!(latex.contains(r"\begin{figure}"), "{latex}");
    assert!(latex.contains(
        r"\includegraphics[width=0.4\linewidth,height=\textheight,keepaspectratio,alt={Normal}]{images/normal.png}"
    ));
    assert!(latex.contains(r"\caption{Normal}"), "{latex}");
}

const ANCHOR_FLOAT_SAVE: &str = r"\let\irieSavedFptop\@fptop\let\irieSavedFpbot\@fpbot";
const ANCHOR_TOP_GLUE: &str = r"\def\@fptop{0pt}\def\@fpbot{0pt plus 1fil}";
const ANCHOR_BOTTOM_GLUE: &str = r"\def\@fptop{0pt plus 1fil}\def\@fpbot{0pt}";
const ANCHOR_FLOAT_RESTORE: &str =
    r"\makeatletter\let\@fptop\irieSavedFptop\let\@fpbot\irieSavedFpbot\makeatother";
const ANCHOR_LEFT_SETUP: &str = r"\let\irieSavedCentering\centering\let\centering\raggedright";
const ANCHOR_RIGHT_SETUP: &str = r"\let\irieSavedCentering\centering\let\centering\raggedleft";
const ANCHOR_CENTER_RESTORE: &str = r"\let\centering\irieSavedCentering";
const ANCHOR_CAPTION_SNAPSHOT: &str =
    r"\let\irieSavedCapLeft\cap@left\let\irieSavedCapRight\cap@right";
const ANCHOR_LEFT_CAPTION: &str = r"\let\irieSavedCapLeft\cap@left\let\irieSavedCapRight\cap@right\def\cap@left{}\let\cap@right\hfill\ifdefined\raggedfigurecaption\let\irieSavedRaggedFigureCaption\raggedfigurecaption\else\let\irieSavedRaggedFigureCaption\relax\fi\let\raggedfigurecaption\raggedright";
const ANCHOR_RIGHT_CAPTION: &str = r"\let\irieSavedCapLeft\cap@left\let\irieSavedCapRight\cap@right\let\cap@left\hfill\let\cap@right\relax\ifdefined\raggedfigurecaption\let\irieSavedRaggedFigureCaption\raggedfigurecaption\else\let\irieSavedRaggedFigureCaption\relax\fi\let\raggedfigurecaption\raggedleft";
const ANCHOR_CAPTION_RESTORE: &str = r"\let\cap@left\irieSavedCapLeft\let\cap@right\irieSavedCapRight\let\raggedfigurecaption\irieSavedRaggedFigureCaption";

fn render_anchored_figure(anchor: &str) -> String {
    render_latex(&format!(
        "Before.\n\n![The old city](images/map.png){{width=60% anchor={anchor} .page-break .printable-area}}\n\nAfter.\n"
    ))
}

#[test]
fn page_break_anchor_top_left_aligns_figure_and_restores_float_page_glue_last() {
    let latex = render_anchored_figure("top-left");

    let setup = format!(
        r"\makeatletter\let\irieSavedFpsFigure\fps@figure\def\fps@figure{{p}}{ANCHOR_FLOAT_SAVE}{ANCHOR_TOP_GLUE}{ANCHOR_LEFT_CAPTION}\makeatother{ANCHOR_LEFT_SETUP}"
    );
    let restore = format!(
        r"{ANCHOR_CENTER_RESTORE}\makeatletter{ANCHOR_CAPTION_RESTORE}\let\fps@figure\irieSavedFpsFigure\makeatother"
    );
    assert_in_order(
        &latex,
        &[
            "Before.",
            r"\clearpage",
            &setup,
            r"\begin{figure}",
            r"\includegraphics[width=0.6\linewidth,height=\textheight,keepaspectratio,alt={The old city}]{images/map.png}",
            r"\caption{The old city}",
            r"\end{figure}",
            &restore,
            r"\clearpage",
            ANCHOR_FLOAT_RESTORE,
            "After.",
        ],
    );
}

#[test]
fn page_break_anchor_grid_selects_horizontal_and_vertical_placement() {
    let cases = [
        ("top-left", Some(ANCHOR_LEFT_SETUP), Some(ANCHOR_TOP_GLUE)),
        ("top-center", None, Some(ANCHOR_TOP_GLUE)),
        ("top-right", Some(ANCHOR_RIGHT_SETUP), Some(ANCHOR_TOP_GLUE)),
        ("middle-left", Some(ANCHOR_LEFT_SETUP), None),
        ("center", None, None),
        ("middle-right", Some(ANCHOR_RIGHT_SETUP), None),
        (
            "bottom-left",
            Some(ANCHOR_LEFT_SETUP),
            Some(ANCHOR_BOTTOM_GLUE),
        ),
        ("bottom-center", None, Some(ANCHOR_BOTTOM_GLUE)),
        (
            "bottom-right",
            Some(ANCHOR_RIGHT_SETUP),
            Some(ANCHOR_BOTTOM_GLUE),
        ),
    ];

    for (anchor, horizontal, vertical) in cases {
        let latex = render_anchored_figure(anchor);
        assert!(
            latex.contains(r"\caption{The old city}"),
            "{anchor}: {latex}"
        );
        assert!(latex.contains(r"\clearpage"), "{anchor}: {latex}");
        assert!(!latex.contains("anchor="), "{anchor}: {latex}");
        match horizontal {
            Some(setup) => {
                assert!(latex.contains(setup), "{anchor}: {latex}");
                assert!(latex.contains(ANCHOR_CENTER_RESTORE), "{anchor}: {latex}");
                assert!(latex.contains(ANCHOR_CAPTION_RESTORE), "{anchor}: {latex}");
                if setup == ANCHOR_LEFT_SETUP {
                    assert!(latex.contains(ANCHOR_LEFT_CAPTION), "{anchor}: {latex}");
                } else {
                    assert!(latex.contains(ANCHOR_RIGHT_CAPTION), "{anchor}: {latex}");
                }
            }
            None => {
                assert!(!latex.contains("raggedright"), "{anchor}: {latex}");
                assert!(!latex.contains("raggedleft"), "{anchor}: {latex}");
                assert!(
                    !latex.contains(ANCHOR_CAPTION_SNAPSHOT),
                    "{anchor}: {latex}"
                );
            }
        }
        match vertical {
            Some(glue) => {
                assert!(latex.contains(ANCHOR_FLOAT_SAVE), "{anchor}: {latex}");
                assert!(latex.contains(glue), "{anchor}: {latex}");
                assert!(
                    latex.rfind(ANCHOR_FLOAT_RESTORE).unwrap()
                        > latex.rfind(r"\clearpage").unwrap(),
                    "{anchor}: {latex}"
                );
            }
            None => {
                assert!(!latex.contains(ANCHOR_FLOAT_SAVE), "{anchor}: {latex}");
                assert!(!latex.contains(ANCHOR_FLOAT_RESTORE), "{anchor}: {latex}");
            }
        }
    }
}

#[test]
fn page_break_inline_image_uses_its_anchor_and_restores_float_page() {
    let latex = render_latex(
        "Before text ![Map](images/map.png){width=50% anchor=bottom-right .page-break .printable-area} after text.\n",
    );

    let setup = format!(r"\makeatletter{ANCHOR_FLOAT_SAVE}{ANCHOR_BOTTOM_GLUE}\makeatother");
    assert_in_order(
        &latex,
        &[
            "Before text",
            r"\clearpage",
            &setup,
            r"\begin{figure}[p]\raggedleft",
            r"\includegraphics[width=0.5\linewidth,height=\textheight,keepaspectratio,alt={Map}]{images/map.png}",
            r"\end{figure}",
            r"\clearpage",
            ANCHOR_FLOAT_RESTORE,
            "after text.",
        ],
    );
    assert!(!latex.contains("anchor="), "{latex}");
}

#[test]
fn slot_page_after_dedication_replaces_the_dedication_blank_page() {
    let latex = render_latex(
        "# {.dedication-page .unnumbered .unlisted}\n\n<div class=\"dedication\"><p><em>For family</em></p></div>\n\n# {.content-image-page .unnumbered .unlisted}\n\n<!-- IRIE_CONTENT_IMAGE_SLOT: after-dedication -->\n\n![After](images/after.png){width=60% .page-break .printable-area}\n\n# Chapter 1\n\nBody.\n",
    );

    assert!(!latex.contains("IRIE_CONTENT_IMAGE_SLOT"), "{latex}");
    assert!(!latex.contains("IRIE_SLOT_AFTER_DEDICATION"), "{latex}");
    assert!(!latex.contains(r"\irieDedicationBlankPage"), "{latex}");
    assert_in_order(
        &latex,
        &[
            r"\end{irieDedication}",
            r"\begingroup\pagestyle{empty}\thispagestyle{empty}",
            r"\caption{After}",
            r"\end{figure}",
            r"\clearpage",
            r"\endgroup",
            r"\section{Chapter 1}",
        ],
    );
    assert!(!latex.contains(r"\irieClearToEvenPage"), "{latex}");
    assert!(!latex.contains("irieForceNextChapterRecto"), "{latex}");
}

#[test]
fn slot_page_before_chapter_forces_even_image_and_recto_chapter() {
    let latex = render_latex(
        "# {.content-image-page .unnumbered .unlisted}\n\n<!-- IRIE_CONTENT_IMAGE_SLOT: before-chapter -->\n\n![](images/before.png){width=50% anchor=bottom-right .page-break .printable-area}\n\n# Chapter 1\n\nBody.\n",
    );

    assert!(!latex.contains("IRIE_CONTENT_IMAGE_SLOT"), "{latex}");
    assert!(!latex.contains("% IRIE_SLOT"), "{latex}");
    assert_in_order(
        &latex,
        &[
            r"\irieClearToEvenPage",
            r"\begingroup\pagestyle{empty}\thispagestyle{empty}",
            r"\begin{figure}[p]\raggedleft",
            r"\end{figure}",
            r"\clearpage",
            ANCHOR_FLOAT_RESTORE,
            r"\endgroup",
            r"\global\irieForceNextChapterRectotrue",
            r"\section{Chapter 1}",
        ],
    );
    assert!(!latex.contains("anchor="), "{latex}");
}

#[test]
fn dedication_without_slot_still_emits_the_separate_blank_page() {
    let latex = render_latex(
        "# {.dedication-page .unnumbered .unlisted}\n\n<div class=\"dedication\"><p><em>For family</em></p></div>\n\n# Chapter 1\n\nBody.\n",
    );

    assert_in_order(
        &latex,
        &[
            r"\end{irieDedication}",
            r"\irieDedicationBlankPage",
            r"\section{Chapter 1}",
        ],
    );
}

const FULL_PAGE_SETUP_PREFIX: &str =
    r"\begingroup\setlength{\linewidth}{\paperwidth}\setlength{\textheight}{\paperheight}";
const FULL_PAGE_BOX_FINISH: &str = r"\end{lrbox}";
const FULL_PAGE_BOX_GLOBAL_COPY: &str =
    r"\global\setbox\irieFullPageImageBox\copy\irieFullPageTempBox";
const FULL_PAGE_PAGE_STYLE_SETUP: &str = r"\begingroup\pagestyle{empty}\thispagestyle{empty}";

#[test]
fn page_break_without_container_class_defaults_to_full_page_crop() {
    let latex = render_latex(
        "Before.\n\n![The old city](images/map.png){width=60% .page-break}\n\nAfter.\n",
    );

    assert!(!latex.contains(r"\caption"), "{latex}");
    assert!(!latex.contains("printable-area"), "{latex}");
    assert!(!latex.contains("full-page"), "{latex}");
    assert!(!latex.contains("fps@figure"), "{latex}");
    assert_in_order(
        &latex,
        &[
            "Before.",
            r"\clearpage",
            FULL_PAGE_SETUP_PREFIX,
            r"\irieFullPageFitfalse\let\pandocbounded\irieFullPageBounded",
            r"\begin{lrbox}{\irieFullPageTempBox}",
            r"\includegraphics[width=0.6\linewidth,height=\textheight,keepaspectratio,alt={The old city}]{images/map.png}",
            FULL_PAGE_BOX_FINISH,
            FULL_PAGE_BOX_GLOBAL_COPY,
            r"\endgroup",
            FULL_PAGE_PAGE_STYLE_SETUP,
            r"\irieFullPageOverlay",
            r"\null\clearpage\endgroup",
            "After.",
        ],
    );
}

#[test]
fn full_page_figure_defaults_to_crop_suppresses_caption_and_uses_physical_page() {
    let latex = render_latex(
        "Before.\n\n![The old city](images/map.png){width=60% .page-break .full-page}\n\nAfter.\n",
    );

    assert!(!latex.contains(r"\caption"), "{latex}");
    assert!(!latex.contains("full-page"), "{latex}");
    assert!(!latex.contains("fps@figure"), "{latex}");
    assert_in_order(
        &latex,
        &[
            "Before.",
            r"\clearpage",
            FULL_PAGE_SETUP_PREFIX,
            r"\irieFullPageFitfalse\let\pandocbounded\irieFullPageBounded",
            r"\begin{lrbox}{\irieFullPageTempBox}",
            r"\includegraphics[width=0.6\linewidth,height=\textheight,keepaspectratio,alt={The old city}]{images/map.png}",
            FULL_PAGE_BOX_FINISH,
            FULL_PAGE_BOX_GLOBAL_COPY,
            r"\endgroup",
            FULL_PAGE_PAGE_STYLE_SETUP,
            r"\irieFullPageOverlay",
            r"\null\clearpage\endgroup",
            "After.",
        ],
    );
}

#[test]
fn full_page_fit_image_uses_fit_bounded_scaling_without_caption() {
    let latex = render_latex(
        "Before.\n\n![The old city](images/map.png){.page-break .full-page .full-page-fit}\n\nAfter.\n",
    );

    assert!(!latex.contains(r"\caption"), "{latex}");
    assert!(!latex.contains("full-page"), "{latex}");
    assert_in_order(
        &latex,
        &[
            r"\clearpage",
            FULL_PAGE_SETUP_PREFIX,
            r"\irieFullPageFittrue\let\pandocbounded\irieFullPageBounded",
            r"\begin{lrbox}{\irieFullPageTempBox}",
            r"\pandocbounded{\includegraphics[keepaspectratio,alt={The old city}]{images/map.png}}",
            FULL_PAGE_BOX_FINISH,
            FULL_PAGE_BOX_GLOBAL_COPY,
            r"\endgroup",
            FULL_PAGE_PAGE_STYLE_SETUP,
            r"\irieFullPageOverlay",
            r"\null\clearpage\endgroup",
            "After.",
        ],
    );
}

#[test]
fn full_page_inline_image_splits_text_and_ignores_anchor() {
    let latex = render_latex(
        "Before text ![Map](images/map.png){width=50% anchor=bottom-right .page-break .full-page} after text.\n",
    );

    assert!(!latex.contains(r"\caption"), "{latex}");
    assert!(!latex.contains("anchor"), "{latex}");
    assert!(!latex.contains("anchor="), "{latex}");
    assert!(!latex.contains("raggedleft"), "{latex}");
    assert!(!latex.contains("irieSavedFptop"), "{latex}");
    assert_in_order(
        &latex,
        &[
            "Before text",
            r"\clearpage",
            FULL_PAGE_SETUP_PREFIX,
            r"\irieFullPageFitfalse\let\pandocbounded\irieFullPageBounded",
            r"\begin{lrbox}{\irieFullPageTempBox}",
            r"\includegraphics[width=0.5\linewidth,height=\textheight,keepaspectratio,alt={Map}]{images/map.png}",
            FULL_PAGE_BOX_FINISH,
            FULL_PAGE_BOX_GLOBAL_COPY,
            r"\endgroup",
            FULL_PAGE_PAGE_STYLE_SETUP,
            r"\irieFullPageOverlay",
            r"\null\clearpage\endgroup",
            r"\clearpage",
            "after text.",
        ],
    );
}

#[test]
fn full_page_slot_before_chapter_keeps_parity_behavior() {
    let latex = render_latex(
        "# {.content-image-page .unnumbered .unlisted}\n\n<!-- IRIE_CONTENT_IMAGE_SLOT: before-chapter -->\n\n![](images/before.png){width=50% anchor=bottom-right .page-break .full-page}\n\n# Chapter 1\n\nBody.\n",
    );

    assert!(!latex.contains(r"\caption"), "{latex}");
    assert!(!latex.contains("anchor="), "{latex}");
    assert!(!latex.contains("raggedleft"), "{latex}");
    assert_in_order(
        &latex,
        &[
            r"\irieClearToEvenPage",
            FULL_PAGE_PAGE_STYLE_SETUP,
            FULL_PAGE_SETUP_PREFIX,
            r"\irieFullPageFitfalse\let\pandocbounded\irieFullPageBounded",
            FULL_PAGE_BOX_GLOBAL_COPY,
            r"\endgroup",
            FULL_PAGE_PAGE_STYLE_SETUP,
            r"\irieFullPageOverlay",
            r"\null\clearpage\endgroup",
            r"\endgroup",
            r"\global\irieForceNextChapterRectotrue",
            r"\section{Chapter 1}",
        ],
    );
}

#[test]
fn unknown_page_break_anchor_falls_back_to_centered_figure() {
    let latex = render_anchored_figure("diagonal");

    assert!(!latex.contains("raggedright"), "{latex}");
    assert!(!latex.contains("raggedleft"), "{latex}");
    assert!(!latex.contains(ANCHOR_FLOAT_SAVE), "{latex}");
    assert_in_order(
        &latex,
        &[
            "Before.",
            r"\clearpage",
            PAGE_BREAK_SETUP,
            r"\begin{figure}",
            r"\caption{The old city}",
            r"\end{figure}",
            PAGE_BREAK_RESTORE,
            r"\clearpage",
            "After.",
        ],
    );
}
