use super::*;
use std::fs;
use tempfile::TempDir;

#[test]
fn pdf_header_scales_default_images_to_fit_in_both_directions() {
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

    assert!(
        include.contains("\\providecommand*\\pandocbounded"),
        "header must define a fallback because Pandoc omits \\pandocbounded when a document has no images"
    );
    assert!(include.contains("\\renewcommand*\\pandocbounded"));
    assert!(include.contains("\\Gscale@div\\@tempa{\\textheight}"));
    assert!(include.contains("\\Gscale@div\\@tempb{\\linewidth}"));
    assert!(include.contains("\\scalebox{\\@tempa}{\\usebox\\iriePandocImageBox}"));
    assert!(
        !include.contains("\\ifdim\\@tempa\\p@<\\p@"),
        "default image fit must scale up smaller images as well as shrink larger ones"
    );

    assert!(include.contains("\\newsavebox\\irieFullPageImageBox"));
    assert!(include.contains("\\newsavebox\\irieFullPageTempBox"));
    assert!(include.contains("\\newif\\ifirieFullPageFit"));
    assert!(include.contains("\\newcommand*\\irieFullPageBounded[1]"));
    assert!(include.contains("\\newcommand*\\irieFullPageOverlay"));
    assert!(include.contains("\\Gscale@div\\@tempa{\\textheight}"));
    assert!(include.contains("\\Gscale@div\\@tempb{\\linewidth}"));
    assert!(
        include.contains(
            "\\ifirieFullPageFit\n    \\ifdim\\@tempb\\p@<\\@tempa\\p@\\let\\@tempa\\@tempb\\fi\n  \\else\n    \\ifdim\\@tempb\\p@>\\@tempa\\p@\\let\\@tempa\\@tempb\\fi\n  \\fi"
        ),
        "full-page bounded scaling must fit for fit mode and cover/crop by default"
    );
    assert!(include.contains("\\AddToShipoutPictureBG*"));
    assert!(include.contains("\\AtPageLowerLeft"));
    assert!(include.contains("\\makebox[\\paperwidth][c]"));
    assert!(include.contains("\\raisebox{\\dimexpr.5\\paperheight-.5\\ht\\irieFullPageImageBox+.5\\dp\\irieFullPageImageBox\\relax}"));
}
