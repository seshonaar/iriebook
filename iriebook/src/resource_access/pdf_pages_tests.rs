use super::*;
use lopdf::{Document, Object, dictionary};
use tempfile::TempDir;

fn pdf_with_pages(path: &Path, pages: usize) {
    let mut document = Document::with_version("1.5");
    let pages_id = document.new_object_id();
    let mut kids = Vec::new();
    for _ in 0..pages {
        let page_id = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 100.into(), 100.into()],
        });
        kids.push(Object::Reference(page_id));
    }
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => pages as i64,
        }),
    );
    let catalog_id = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    document.trailer.set("Root", catalog_id);
    document.save(path).unwrap();
}

#[test]
fn counts_the_pages_in_a_generated_pdf() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("interior.pdf");
    pdf_with_pages(&path, 3);

    assert_eq!(page_count(&path), Some(3));
}

#[test]
fn an_absent_or_unreadable_pdf_has_no_count() {
    let directory = TempDir::new().unwrap();

    assert_eq!(page_count(&directory.path().join("missing.pdf")), None);
    let broken = directory.path().join("broken.pdf");
    std::fs::write(&broken, b"not a pdf").unwrap();
    assert_eq!(page_count(&broken), None);
}
