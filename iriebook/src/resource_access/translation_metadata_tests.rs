use super::*;
use crate::utilities::translation_metadata::render;
use tempfile::TempDir;

fn edition() -> TempDir {
    let edition = TempDir::new().unwrap();
    fs::write(
        edition.path().join(METADATA_FILE),
        "title: Rebeliunea călărețului\nauthor: Andrei Popescu\nbelongs-to-collection: Cronicile Nordului\nrights: Toate drepturile rezervate.\nlanguage: en\nidentifier:\n  - scheme: ISBN\n    value: '9780000000000'\n",
    )
    .unwrap();
    fs::write(
        edition.path().join(BLURB_FILE),
        "[justify] Când regele dispare, **un călăreț** știe de ce.\n",
    )
    .unwrap();
    fs::write(
        edition.path().join(COPYRIGHT_FILE),
        "Responsabilitatea pentru conținut aparține autorului.\n",
    )
    .unwrap();
    fs::write(
        edition.path().join(COVER_FIELDS_FILE),
        "# Custom cover variables for this book.\nCoverLine: CARTEA I\nTagline: Fiecare jurământ are un preț.\n",
    )
    .unwrap();
    edition
}

fn translated(source: &MetadataBundle) -> MetadataBundle {
    MetadataBundle::new(
        source
            .fields()
            .iter()
            .map(|field| MetadataField {
                key: field.key.clone(),
                value: match &field.key {
                    MetadataFieldKey::Title => "The Rider's Rebellion".into(),
                    MetadataFieldKey::Series => "Chronicles of the North".into(),
                    MetadataFieldKey::Rights => "All rights reserved.".into(),
                    MetadataFieldKey::Blurb => {
                        "[justify] When the king disappears, **one rider** knows why.".into()
                    }
                    MetadataFieldKey::Copyright => {
                        "Responsibility for the content belongs to the author.".into()
                    }
                    MetadataFieldKey::Cover(name) if name == "CoverLine" => "BOOK I".into(),
                    MetadataFieldKey::Cover(name) if name == "Tagline" => {
                        "Every oath has a price.".into()
                    }
                    _ => field.value.clone(),
                },
            })
            .collect(),
    )
    .unwrap()
}

#[test]
fn the_source_bundle_reads_every_user_facing_file() {
    let edition = edition();
    let bundle = source_bundle(edition.path()).unwrap();
    assert_eq!(bundle.title(), Some("Rebeliunea călărețului"));
    assert_eq!(bundle.author(), Some("Andrei Popescu"));
    assert_eq!(bundle.series(), Some("Cronicile Nordului"));
    assert_eq!(bundle.rights(), Some("Toate drepturile rezervate."));
    assert!(bundle.blurb().unwrap().contains("**un călăreț**"));
    assert!(bundle.copyright().unwrap().contains("autorului"));
    assert_eq!(bundle.cover_field("CoverLine"), Some("CARTEA I"));
    assert_eq!(
        bundle.cover_field("Tagline"),
        Some("Fiecare jurământ are un preț.")
    );
}

#[test]
fn accepting_writes_values_back_and_preserves_factual_fields() {
    let edition = edition();
    let source = source_bundle(edition.path()).unwrap();
    let target = translated(&source);
    apply(edition.path(), &source, &target, None).unwrap();

    let bundle = source_bundle(edition.path()).unwrap();
    assert_eq!(bundle.title(), Some("The Rider's Rebellion"));
    assert_eq!(bundle.series(), Some("Chronicles of the North"));
    assert!(bundle.blurb().unwrap().contains("**one rider**"));
    assert_eq!(bundle.cover_field("CoverLine"), Some("BOOK I"));

    let metadata = fs::read_to_string(edition.path().join(METADATA_FILE)).unwrap();
    assert!(metadata.contains("language: en"), "{metadata}");
    assert!(metadata.contains("9780000000000"), "{metadata}");
    assert!(!metadata.contains("Rebeliunea"), "{metadata}");
}

#[test]
fn a_second_acceptance_updates_from_the_previous_projection() {
    let edition = edition();
    let source = source_bundle(edition.path()).unwrap();
    let first = translated(&source);
    apply(edition.path(), &source, &first, None).unwrap();
    let second = MetadataBundle::new(
        first
            .fields()
            .iter()
            .map(|field| MetadataField {
                key: field.key.clone(),
                value: if field.key == MetadataFieldKey::Cover("CoverLine".into()) {
                    "BOOK II".into()
                } else {
                    field.value.clone()
                },
            })
            .collect(),
    )
    .unwrap();
    apply(edition.path(), &source, &second, Some(&first)).unwrap();
    assert_eq!(
        source_bundle(edition.path())
            .unwrap()
            .cover_field("CoverLine"),
        Some("BOOK II")
    );
}

#[test]
fn accepting_refuses_to_overwrite_a_file_changed_outside_the_editor() {
    let edition = edition();
    let source = source_bundle(edition.path()).unwrap();
    let target = translated(&source);
    fs::write(
        edition.path().join(BLURB_FILE),
        "[justify] A completely different blurb.\n",
    )
    .unwrap();
    let error = apply(edition.path(), &source, &target, None)
        .unwrap_err()
        .to_string();
    assert!(error.contains("changed outside the editor"), "{error}");
    assert_eq!(
        fs::read_to_string(edition.path().join(BLURB_FILE)).unwrap(),
        "[justify] A completely different blurb.\n"
    );
}

#[test]
fn crlf_copyright_does_not_look_like_an_external_change() {
    let edition = edition();
    fs::write(
        edition.path().join(COPYRIGHT_FILE),
        "Line one.\r\n\r\nLine two.\r\n",
    )
    .unwrap();
    let source = source_bundle(edition.path()).unwrap();
    let target = translated(&source);
    apply(edition.path(), &source, &target, None).unwrap();
    assert_eq!(
        fs::read_to_string(edition.path().join(COPYRIGHT_FILE)).unwrap(),
        "Responsibility for the content belongs to the author.\n"
    );
}

#[test]
fn re_applying_the_same_bundle_is_idempotent() {
    let edition = edition();
    let source = source_bundle(edition.path()).unwrap();
    let target = translated(&source);
    apply(edition.path(), &source, &target, None).unwrap();
    apply(edition.path(), &source, &target, None).unwrap();
    assert_eq!(
        source_bundle(edition.path()).unwrap().title(),
        Some("The Rider's Rebellion")
    );
}

#[test]
fn missing_optional_files_simply_omit_their_fields() {
    let edition = TempDir::new().unwrap();
    fs::write(
        edition.path().join(METADATA_FILE),
        "title: Only a title\nauthor: Author\n",
    )
    .unwrap();
    let bundle = source_bundle(edition.path()).unwrap();
    assert_eq!(bundle.title(), Some("Only a title"));
    assert_eq!(bundle.blurb(), None);
    assert_eq!(bundle.copyright(), None);
    assert!(bundle.cover_fields().next().is_none());
}

#[test]
fn accepting_cover_text_updates_values_and_preserves_standard_formatting() {
    let edition = edition();
    fs::write(
        edition.path().join(COVER_FIELDS_FILE),
        "# Cover variables for this book.\nTitle:\n  value: Old Cover Title\n  markdown: true\n  style:\n    text-transform: uppercase\nBlurb:\n  style:\n    text-transform: uppercase\nTagline:\n  value: Old tagline\n  markdown: true\n",
    )
    .unwrap();
    let source = source_bundle(edition.path()).unwrap();
    assert_eq!(source.cover_field("Title"), Some("Old Cover Title"));
    assert_eq!(source.cover_field("Blurb"), None);
    assert_eq!(source.cover_field("Tagline"), Some("Old tagline"));

    let target = MetadataBundle::new(
        source
            .fields()
            .iter()
            .map(|field| MetadataField {
                key: field.key.clone(),
                value: match &field.key {
                    MetadataFieldKey::Cover(name) if name == "Title" => "New Cover Title".into(),
                    MetadataFieldKey::Cover(name) if name == "Tagline" => "New tagline".into(),
                    _ => field.value.clone(),
                },
            })
            .collect(),
    )
    .unwrap();
    apply(edition.path(), &source, &target, None).unwrap();

    let stored =
        parse_cover_fields(&fs::read_to_string(edition.path().join(COVER_FIELDS_FILE)).unwrap())
            .unwrap();
    let title = stored.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("New Cover Title"));
    assert_eq!(title.markdown, Some(true));
    assert_eq!(
        title.style.text_transform,
        Some(crate::utilities::cover_style::TextTransform::Uppercase)
    );
    let blurb = stored.get("Blurb").unwrap();
    assert_eq!(
        blurb.value, None,
        "formatting-only entry must stay valueless"
    );
    assert_eq!(
        blurb.style.text_transform,
        Some(crate::utilities::cover_style::TextTransform::Uppercase)
    );
    let tagline = stored.get("Tagline").unwrap();
    assert_eq!(tagline.value.as_deref(), Some("New tagline"));
    assert_eq!(tagline.markdown, Some(true));
}

#[test]
fn translation_validation_uses_the_edition_cover_configuration() {
    let edition = TempDir::new().unwrap();
    fs::write(
        edition.path().join(METADATA_FILE),
        "title: Source Title\nauthor: Source Author\nlanguage: en\n",
    )
    .unwrap();
    fs::write(edition.path().join(BLURB_FILE), "[justify] Source blurb.\n").unwrap();
    fs::write(
        edition.path().join(COVER_FIELDS_FILE),
        "Title:\n  markdown: true\nBlurb:\n  markdown: false\n",
    )
    .unwrap();

    let source = source_bundle(edition.path()).unwrap();
    let config = cover_config(edition.path()).unwrap();
    assert!(config.resolved_formatting("Title").uses_markdown());
    assert!(!config.resolved_formatting("Blurb").uses_markdown());

    let translated = render(&source)
        .replace(
            "Source Title",
            "Translated <span style=\"color: #ff0000\">**Title**</span>",
        )
        .replace("[justify] Source blurb.", "[center] **open literal blurb");
    let parsed = validate_translation(edition.path(), &translated, &source).unwrap();
    assert!(parsed.title().unwrap().contains("<span"));
    assert_eq!(
        parsed.blurb(),
        Some("[center] **open literal blurb"),
        "disabled blurb markdown keeps markup literal during validation"
    );

    let bad_title = translated.replace(
        "<span style=\"color: #ff0000\">**Title**</span>",
        "<span style=\"color: not-a-color\">Title</span>",
    );
    let error = validate_translation(edition.path(), &bad_title, &source)
        .unwrap_err()
        .to_string();
    assert!(error.contains("Title"), "{error}");
    assert!(error.contains("paragraph 1"), "{error}");
}
