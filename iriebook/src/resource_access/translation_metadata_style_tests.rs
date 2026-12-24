use super::*;
use tempfile::TempDir;

fn edition_with_style_heading() -> TempDir {
    let edition = TempDir::new().unwrap();
    fs::write(
        edition.path().join(METADATA_FILE),
        "title: Book\nauthor: Author\nprevious-books-enabled: false\nprevious-books-heading: Cărțile anterioare\nscene-break: ✽\ntitle-page-series-star: ★\n",
    )
    .unwrap();
    edition
}

#[test]
fn source_bundle_exposes_custom_previous_books_heading_only() {
    let edition = edition_with_style_heading();

    let bundle = source_bundle(edition.path()).unwrap();

    assert_eq!(bundle.previous_books_heading(), Some("Cărțile anterioare"));
    let rendered = crate::utilities::translation_metadata::render(&bundle);
    assert!(rendered.contains("## Previous books heading\n\nCărțile anterioare"));
    assert!(!rendered.contains("✽"));
    assert!(!rendered.contains("★"));
}

#[test]
fn accepting_heading_translation_preserves_other_style_metadata() {
    let edition = edition_with_style_heading();
    let source = source_bundle(edition.path()).unwrap();
    let translated = MetadataBundle::new(
        source
            .fields()
            .iter()
            .map(|field| MetadataField {
                key: field.key.clone(),
                value: if field.key == MetadataFieldKey::PreviousBooksHeading {
                    "Previous books".into()
                } else {
                    field.value.clone()
                },
            })
            .collect(),
    )
    .unwrap();

    apply(edition.path(), &source, &translated, None).unwrap();

    let bundle = source_bundle(edition.path()).unwrap();
    assert_eq!(bundle.previous_books_heading(), Some("Previous books"));
    let raw = fs::read_to_string(edition.path().join(METADATA_FILE)).unwrap();
    assert!(raw.contains("previous-books-enabled: false"), "{raw}");
    assert!(raw.contains("scene-break: ✽"), "{raw}");
    assert!(raw.contains("title-page-series-star: ★"), "{raw}");
}
