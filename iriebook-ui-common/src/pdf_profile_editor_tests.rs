use super::*;
use iriebook::utilities::types::{CopyrightRenderingConfig, PdfProfileTitlePageLine};
use tempfile::TempDir;

fn book() -> (TempDir, std::path::PathBuf) {
    let directory = TempDir::new().unwrap();
    let book_path = directory.path().join("book.md");
    std::fs::write(&book_path, "# Book").unwrap();
    (directory, book_path)
}

#[test]
fn document_loads_with_materialised_defaults() {
    let (_directory, book_path) = book();

    let document = get_pdf_profile_document(&book_path, PdfPageProfile::Draft2Digital).unwrap();

    assert_eq!(document.id, PdfPageProfile::Draft2Digital);
    assert_eq!(document.label, "Draft2Digital");
    assert_eq!(document.page.width, "5.5in");
    assert!(document.render.enabled);
    assert!(
        book_path
            .parent()
            .unwrap()
            .join("profiles/pdf/draft_2_digital/profile.json")
            .exists()
    );
}

#[test]
fn defaults_are_the_pristine_profile_document() {
    let defaults = pdf_profile_defaults(PdfPageProfile::Bookbite);

    assert_eq!(defaults.id, PdfPageProfile::Bookbite);
    assert_eq!(defaults.page.height, "210mm");
    assert_eq!(
        defaults.copyright,
        CopyrightRenderingConfig::default(),
        "defaults never carry a previous book's bibliographic record"
    );
    assert_eq!(
        defaults.title_page.bottom_lines[0].text,
        "Editura Celestium"
    );
}

#[test]
fn save_round_trips_the_edited_document() {
    let (_directory, book_path) = book();
    let mut document = get_pdf_profile_document(&book_path, PdfPageProfile::Bookbite).unwrap();
    document.render.font_family = "EB Garamond".to_string();
    document.render.outer_margin = "2.4cm".to_string();
    document.render.justified = false;
    document
        .title_page
        .bottom_lines
        .push(PdfProfileTitlePageLine {
            text: "A doua linie".to_string(),
            style: Some("italic".to_string()),
        });
    document.copyright = CopyrightRenderingConfig::BibliotecaNationalaRomaniei {
        author_heading: "DOE, JANE".to_string(),
        title: "Example Book".to_string(),
        title_suffix: " / Jane Doe".to_string(),
        isbn: "978-0-00-000000-0".to_string(),
        catalog_number: "821.0".to_string(),
    };

    save_pdf_profile_document(&book_path, PdfPageProfile::Bookbite, &document).unwrap();

    let reloaded = get_pdf_profile_document(&book_path, PdfPageProfile::Bookbite).unwrap();
    assert_eq!(reloaded, document);
}

#[test]
fn save_rejects_a_document_for_another_profile() {
    let (_directory, book_path) = book();
    let document = pdf_profile_defaults(PdfPageProfile::Draft2Digital);

    let error = save_pdf_profile_document(&book_path, PdfPageProfile::Bookbite, &document)
        .expect_err("a bookbite slot must not accept a draft2digital document");

    assert!(error.contains("Draft2Digital"));
    assert!(error.contains("Bookbite"));
    assert!(
        !book_path
            .parent()
            .unwrap()
            .join("profiles/pdf/bookbite/profile.json")
            .exists()
    );
}

#[test]
fn save_rejects_unpublishable_fields_before_writing() {
    let (_directory, book_path) = book();
    let mut document = pdf_profile_defaults(PdfPageProfile::Bookbite);
    document.page.width = "as wide as a door".to_string();
    document.render.line_spacing = 4.0;

    let error = save_pdf_profile_document(&book_path, PdfPageProfile::Bookbite, &document)
        .expect_err("invalid measurements must not reach profile.json");

    assert!(error.contains("Page width"));
    assert!(error.contains("Line spacing"));

    let materialised = get_pdf_profile_document(&book_path, PdfPageProfile::Bookbite).unwrap();
    assert_eq!(
        materialised.render.line_spacing, 1.2,
        "the on-disk defaults are untouched"
    );
}
