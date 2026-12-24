use super::*;
use tempfile::TempDir;
use zip::ZipWriter;
use zip::write::FileOptions;

fn epub_with_title_page() -> (TempDir, PathBuf) {
    let temp_dir = TempDir::new().unwrap();
    let epub_path = temp_dir.path().join("book.epub");
    let file = std::fs::File::create(&epub_path).unwrap();
    let mut zip = ZipWriter::new(file);
    let options = FileOptions::<()>::default();
    let title_page = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<body epub:type="frontmatter">
<section epub:type="titlepage" class="titlepage">
  <h1 class="title">Book</h1>
  <p class="author">Author</p>
</section>
</body>
</html>
"#;
    zip.start_file("EPUB/text/title_page.xhtml", options)
        .unwrap();
    zip.write_all(title_page.as_bytes()).unwrap();
    zip.finish().unwrap();
    (temp_dir, epub_path)
}

fn read_title_page(epub_path: &Path) -> String {
    let file = std::fs::File::open(epub_path).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let mut title_page = String::new();
    archive
        .by_name("EPUB/text/title_page.xhtml")
        .unwrap()
        .read_to_string(&mut title_page)
        .unwrap();
    title_page
}

#[test]
fn reads_configured_series_star_from_metadata() {
    let temp_dir = TempDir::new().unwrap();
    let metadata_path = temp_dir.path().join("metadata.yaml");
    std::fs::write(
        &metadata_path,
        "---\ntitle: Test\nauthor: Jane\ntitle-page-series-star: ★\n---\n",
    )
    .unwrap();

    let metadata = read_pdf_title_page_metadata(&metadata_path).unwrap();
    assert_eq!(metadata.series_star.as_deref(), Some("★"));
}

#[test]
fn pdf_title_page_uses_configured_series_star() {
    let temp_dir = TempDir::new().unwrap();
    let output_pdf = temp_dir.path().join("book.pdf");

    let include_path = write_pdf_latex_header(
        &output_pdf,
        None,
        &PdfConfig::default(),
        &PdfTitlePageMetadata {
            style: None,
            series_name: Some("Saga".to_string()),
            series_position: Some(2),
            series_star: Some("★".to_string()),
        },
    )
    .unwrap();
    let include = std::fs::read_to_string(include_path).unwrap();

    assert!(include.contains("★ ★"));
    assert!(!include.contains("✦ ✦"));
}

#[test]
fn pdf_title_page_escapes_configured_series_star_once_for_latex() {
    let temp_dir = TempDir::new().unwrap();
    let output_pdf = temp_dir.path().join("book.pdf");

    let include_path = write_pdf_latex_header(
        &output_pdf,
        None,
        &PdfConfig::default(),
        &PdfTitlePageMetadata {
            style: None,
            series_name: Some("Saga".to_string()),
            series_position: Some(2),
            series_star: Some("&".to_string()),
        },
    )
    .unwrap();
    let include = std::fs::read_to_string(include_path).unwrap();

    assert!(include.contains("\\& \\&"), "{include}");
    assert!(!include.contains("amp;"), "{include}");
}

#[test]
fn epub_title_page_uses_configured_series_star_and_escapes_xml() {
    let (_temp_dir, epub_path) = epub_with_title_page();

    let changed = apply_title_page_series_to_epub(&epub_path, "Saga", Some(3), Some("<")).unwrap();
    assert!(changed);
    let title_page = read_title_page(&epub_path);
    assert!(title_page.contains("<p class=\"titlepage-top-stars\">&lt; &lt; &lt;</p>"));
    assert!(title_page.contains("<p class=\"titlepage-series\">Saga</p>"));
}
