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
        "Before.\n\n![The old city](images/map.png){width=60% .page-break}\n\nAfter.\n",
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
    let latex =
        render_latex("Before text ![Map](images/map.png){width=50% .page-break} after text.\n");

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
    let latex = render_latex("![](images/map.png){width=60% .page-break}\n");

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
    let explicit = render_latex("![Map](images/map.png){width=60% height=2in .page-break}\n");
    assert!(
        explicit.contains(
            r"\includegraphics[width=0.6\linewidth,height=2in,alt={Map}]{images/map.png}"
        )
    );

    let default_fit = render_latex("![Big map](images/big.png){.page-break}\n");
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
