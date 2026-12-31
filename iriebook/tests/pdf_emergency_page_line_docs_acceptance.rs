//! Acceptance for the tracked emergency-page-line contract in
//! `docs/pdf-line-breaking.md`.

use std::fs;
use std::path::Path;

fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn pdf_page_breaking_contract_documents_geometry_based_emergency_limit_and_fallback() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let docs = fs::read_to_string(root.join("docs/pdf-line-breaking.md"))
        .expect("read docs/pdf-line-breaking.md");
    let docs = collapsed(&docs);

    for expected in [
        "The PDF header also applies TeX's standard two-line keep rule:",
        "A page may use one emergency line to avoid stranding a short paragraph tail.",
        "Before placing a paragraph, the PDF header measures whether it overflows the remaining page space by at most one line and whether the whole paragraph can fit while staying clear of the page number; if so, the page is extended within that remaining safe room so the paragraph fits.",
        "The extension is limited to one per page, and an already-full page receives it only for the last paragraph before a chapter, scene break, content-image page clear, or the end of the document.",
        "The limit uses the actual vertical space already occupied on the page, so chapter titles, subtitles, scene break ornaments, and other preceding page content reduce or prevent the emergency line when they leave too little room above the page number.",
        "When the emergency line is unavailable for a final one-line paragraph, TeX keeps it with preceding text instead of stranding it alone on the next page.",
    ] {
        assert!(
            docs.contains(expected),
            "docs/pdf-line-breaking.md must document {expected:?}"
        );
    }
    assert!(
        !docs.contains("Chapter-opening and scene-break pages themselves are never extended."),
        "docs/pdf-line-breaking.md must not retain the old blanket page-type prohibition"
    );
}
