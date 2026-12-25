//! Independent acceptance for standard cover bindings and sparse `cover.yaml`.
//!
//! Exercises the public configuration, merge, snapshot, and resource seams:
//! sparse parse/format without duplicating metadata defaults, malformed style
//! and markdown contradictions, reserved names, standard overrides, blank
//! override fallback, independent `SideVolume` defaults/overrides, and
//! formatting deviations participating in export-snapshot freshness.

use iriebook::resource_access::cover_fields;
use iriebook::utilities::cover_field_config::{
    COVER_FIELDS_FILE, CoverFieldConfig, CoverFieldEntry, format_cover_fields, parse_cover_fields,
};
use iriebook::utilities::cover_metadata::CoverMergeFields;
use iriebook::utilities::cover_storage::CoverMetadataSnapshot;
use iriebook::utilities::cover_style::TextTransform;
use iriebook::utilities::types::BookMetadata;

fn metadata() -> BookMetadata {
    BookMetadata {
        title: "Metadata Title".into(),
        author: "Metadata Author".into(),
        belongs_to_collection: Some("Metadata Series".into()),
        group_position: Some(17),
        ..BookMetadata::default()
    }
}

fn temp_book(name: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let book = directory.path().join(format!("{name}.md"));
    std::fs::write(&book, "# Synthetic book\n").unwrap();
    (directory, book)
}

#[test]
fn sparse_cover_yaml_round_trips_and_never_duplicates_metadata_defaults() {
    let config = parse_cover_fields(
        "Title:\n  value: Cover Title\n  markdown: true\n  style:\n    text-transform: UPPERCASE\n\
         Volume: CARTEA I\nSideVolume: 17 Spine\n\
         Blurb:\n  value: |\n    First line\n    Second line\n  markdown: false\n\
         Tagline:\n  value: |-\n    A night\n    that never ends\n  markdown: true\n  style:\n    text-transform: capitalize\n",
    )
    .unwrap();

    let title = config.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("Cover Title"));
    assert_eq!(title.markdown, Some(true));
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));
    assert_eq!(
        config
            .get("Volume")
            .and_then(|entry| entry.value.as_deref()),
        Some("CARTEA I")
    );
    assert_eq!(
        config
            .get("SideVolume")
            .and_then(|entry| entry.value.as_deref()),
        Some("17 Spine")
    );
    let blurb = config.get("Blurb").unwrap();
    assert_eq!(blurb.value.as_deref(), Some("First line\nSecond line\n"));
    assert_eq!(blurb.markdown, Some(false));
    let tagline = config.get("Tagline").unwrap();
    assert_eq!(tagline.value.as_deref(), Some("A night\nthat never ends"));
    assert_eq!(tagline.markdown, Some(true));
    assert_eq!(
        tagline.style.text_transform,
        Some(TextTransform::Capitalize)
    );

    let formatted = format_cover_fields(&config).unwrap();
    assert!(
        formatted.starts_with("# Cover variables for this book.\n"),
        "{formatted}"
    );
    assert!(formatted.contains("Title:"), "{formatted}");
    assert!(formatted.contains("value: Cover Title"), "{formatted}");
    assert!(formatted.contains("markdown: true"), "{formatted}");
    assert!(
        formatted.contains("text-transform: uppercase"),
        "{formatted}"
    );
    assert!(formatted.contains("Volume: CARTEA I"), "{formatted}");
    assert!(formatted.contains("SideVolume: 17 Spine"), "{formatted}");
    assert!(formatted.contains("Blurb:"), "{formatted}");
    assert!(formatted.contains("markdown: false"), "{formatted}");
    assert!(formatted.contains("Tagline:"), "{formatted}");
    assert!(
        formatted.contains("text-transform: capitalize"),
        "{formatted}"
    );
    let reparsed = parse_cover_fields(&formatted).unwrap();
    assert_eq!(reparsed, config, "serializer output must round-trip");
    assert!(
        !formatted.contains("Metadata Title")
            && !formatted.contains("Metadata Author")
            && !formatted.contains("Metadata Series"),
        "a config must not acquire metadata defaults: {formatted}"
    );

    // Default flags and blank standard values are sparse: formatting-only
    // standard entries stay, default values/flags disappear, custom values stay.
    let sparse = parse_cover_fields(
        "Title:\n  value: '   '\n  style:\n    text-transform: uppercase\n\
         Series: ''\nAuthor:\n  value: '  '\n  markdown: false\n\
         Blurb:\n  markdown: true\n\
         SideVolume: ' '\nTagline: Night\n",
    )
    .unwrap();
    let text = format_cover_fields(&sparse).unwrap();
    assert!(text.contains("Title:"), "{text}");
    assert!(text.contains("text-transform: uppercase"), "{text}");
    assert!(text.contains("Tagline: Night"), "{text}");
    assert!(!text.contains("Series"), "{text}");
    assert!(!text.contains("Author"), "{text}");
    assert!(!text.contains("Blurb"), "{text}");
    assert!(!text.contains("SideVolume"), "{text}");
    assert!(
        !text.contains("Metadata Title")
            && !text.contains("Metadata Author")
            && !text.contains("Metadata Series")
            && !text.contains("Metadata blurb"),
        "no default text may be copied into sparse YAML: {text}"
    );
    let sparse_reparsed = parse_cover_fields(&text).unwrap();
    assert_eq!(
        sparse_reparsed
            .get("Title")
            .and_then(|entry| entry.value.as_deref()),
        None,
        "a blank standard override is omitted and reverts to the default"
    );
    assert_eq!(
        sparse_reparsed.get("Title").unwrap().style.text_transform,
        Some(TextTransform::Uppercase)
    );
    assert_eq!(
        sparse_reparsed
            .get("Tagline")
            .and_then(|entry| entry.value.as_deref()),
        Some("Night")
    );

    // The resource save path uses the same sparse document beside metadata.
    let (_directory, book) = temp_book("sparse-save");
    let saved_config = parse_cover_fields(
        "Title:\n  style:\n    text-transform: uppercase\nTagline: Night\nSeries:\n  style:\n    text-transform: lowercase\n",
    )
    .unwrap();
    cover_fields::save(&book, &saved_config).unwrap();
    let saved_text = std::fs::read_to_string(cover_fields::path(&book)).unwrap();
    assert!(saved_text.contains("Title:"), "{saved_text}");
    assert!(
        saved_text.contains("text-transform: uppercase"),
        "{saved_text}"
    );
    assert!(saved_text.contains("Tagline: Night"), "{saved_text}");
    assert!(!saved_text.contains("Metadata Title"), "{saved_text}");
    assert!(!saved_text.contains("Metadata Author"), "{saved_text}");
    assert!(!saved_text.contains("Metadata Series"), "{saved_text}");
    assert!(!saved_text.contains("value: Metadata"), "{saved_text}");
    assert_eq!(cover_fields::load(&book).unwrap(), saved_config);
    assert_eq!(COVER_FIELDS_FILE, "cover.yaml");
}

#[test]
fn malformed_style_markdown_conflicts_and_reserved_names_are_refused() {
    let cases: &[(&str, &str)] = &[
        (
            "Title:\n  markdown: false\n  style:\n    text-transform: uppercase\n",
            "cannot disable markdown",
        ),
        (
            "Tagline:\n  markdown: false\n  style:\n    text-transform: lowercase\n",
            "cannot disable markdown",
        ),
        (
            "Title:\n  style:\n    color: red\n",
            "unsupported style property",
        ),
        (
            "Title:\n  style:\n    text-transform: shout\n",
            "text-transform",
        ),
        (
            "Title:\n  style:\n    text-transform: ''\n",
            "text-transform",
        ),
        (
            "Title:\n  style:\n    text-transform: 3\n",
            "text-transform",
        ),
        (
            "Title:\n  style:\n    - uppercase\n",
            "style must be a mapping",
        ),
        (
            "Title:\n  markdown: sometimes\n",
            "markdown must be true or false",
        ),
        (
            "Title:\n  value:\n    - nested\n",
            "value must be a scalar value",
        ),
        ("Tagline:\n  nested: value\n", "unknown entry key"),
        (
            "Series:\n  style:\n    text-transform: uppercase\n  extra: x\n",
            "unknown entry key",
        ),
        ("FrontArtwork: Shadow\n", "reserved"),
        ("WrapArtwork: Shadow\n", "reserved"),
        ("ISBNBarcode: Shadow\n", "reserved"),
        ("Title: [not, a, scalar]\n", "scalar value or a mapping"),
        ("Bad Key!: x\n", "letters"),
        ("1Bad: x\n", "start with a letter"),
        (&format!("{}: x\n", "A".repeat(65)), "1 to 64 characters"),
        ("- a\n- b\n", "mapping"),
    ];
    for (yaml, needle) in cases {
        let error = parse_cover_fields(yaml).unwrap_err();
        assert!(
            error.contains(needle),
            "expected {needle:?} for {yaml:?}, got {error:?}"
        );
    }
    assert!(
        parse_cover_fields("Title: One\nTitle: Two\n").is_err(),
        "duplicate YAML keys must be refused"
    );

    // Serialization refuses the same contradictory or reserved entries.
    for (name, entry, needle) in [
        (
            "Title",
            CoverFieldEntry {
                value: None,
                markdown: Some(false),
                style: parse_cover_fields("Title:\n  style:\n    text-transform: uppercase\n")
                    .unwrap()
                    .get("Title")
                    .unwrap()
                    .style
                    .clone(),
            },
            "cannot disable markdown",
        ),
        (
            "FrontArtwork",
            CoverFieldEntry {
                value: Some("Shadow".into()),
                ..CoverFieldEntry::default()
            },
            "reserved",
        ),
        (
            "ISBNBarcode",
            CoverFieldEntry {
                value: Some("Shadow".into()),
                ..CoverFieldEntry::default()
            },
            "reserved",
        ),
        (
            "1Bad",
            CoverFieldEntry {
                value: Some("x".into()),
                ..CoverFieldEntry::default()
            },
            "start with a letter",
        ),
    ] {
        let mut config = CoverFieldConfig::new();
        config.insert(name, entry);
        let error = format_cover_fields(&config).unwrap_err();
        assert!(
            error.contains(needle),
            "formatting {name} should mention {needle:?}, got {error:?}"
        );
    }

    // The resource loader refuses a symlinked cover.yaml before reading it.
    #[cfg(unix)]
    {
        let (directory, book) = temp_book("symlink-cover");
        let outside = directory.path().join("outside.yaml");
        std::fs::write(&outside, "Title: Shadow\n").unwrap();
        std::os::unix::fs::symlink(&outside, cover_fields::path(&book)).unwrap();
        let error = cover_fields::load(&book).unwrap_err().to_string();
        assert!(error.contains("symlink"), "{error}");
    }
}

#[test]
fn standard_overrides_blank_fallback_and_independent_side_volume() {
    let config = parse_cover_fields(
        "Title: Cover Title\nSeries: Cover Series\nVolume: CARTEA I\n\
         SideVolume: XVII Spine\nAuthor: Cover Author\nBlurb: Cover blurb\nTagline: Night\n",
    )
    .unwrap();
    let merge = CoverMergeFields::from_metadata_with_config(
        &metadata(),
        Some("File blurb".into()),
        &config,
    );
    assert_eq!(merge.title, "Cover Title");
    assert_eq!(merge.series.as_deref(), Some("Cover Series"));
    assert_eq!(merge.volume.as_deref(), Some("CARTEA I"));
    assert_eq!(merge.side_volume.as_deref(), Some("XVII Spine"));
    assert_eq!(merge.author, "Cover Author");
    assert_eq!(merge.blurb.as_deref(), Some("Cover blurb"));
    assert_eq!(
        merge.extras.keys().collect::<Vec<_>>(),
        vec!["Tagline"],
        "standard overrides never become custom extras"
    );
    assert_eq!(
        merge.extras.get("Tagline").map(String::as_str),
        Some("Night")
    );

    // Volume override does not derive SideVolume; SideVolume keeps the
    // metadata Roman numeral default until overridden itself.
    let volume_only = parse_cover_fields("Volume: CARTEA I\n").unwrap();
    let merge = CoverMergeFields::from_metadata_with_config(
        &metadata(),
        Some("File blurb".into()),
        &volume_only,
    );
    assert_eq!(merge.volume.as_deref(), Some("CARTEA I"));
    assert_eq!(
        merge.side_volume.as_deref(),
        Some("XVII"),
        "SideVolume default comes from metadata group-position, not the Volume override"
    );
    assert_eq!(
        merge.extras.len(),
        0,
        "Volume is a standard binding, not a custom extra"
    );

    let explicit_side = parse_cover_fields("Volume: CARTEA I\nSideVolume: XVII Bis\n").unwrap();
    let merge = CoverMergeFields::from_metadata_with_config(
        &metadata(),
        Some("File blurb".into()),
        &explicit_side,
    );
    assert_eq!(merge.side_volume.as_deref(), Some("XVII Bis"));

    // Without metadata volume, SideVolume stays empty unless explicitly set.
    let mut no_volume = metadata();
    no_volume.group_position = None;
    let merge = CoverMergeFields::from_metadata_with_config(&no_volume, None, &volume_only);
    assert_eq!(merge.volume.as_deref(), Some("CARTEA I"));
    assert_eq!(merge.side_volume, None);
    assert_eq!(merge.side_volume(), "");
    let sole_side = parse_cover_fields("SideVolume: Soleil\n").unwrap();
    let merge = CoverMergeFields::from_metadata_with_config(&no_volume, None, &sole_side);
    assert_eq!(merge.side_volume.as_deref(), Some("Soleil"));

    // Blank or cleared standard overrides revert to metadata/blurb defaults,
    // while an explicit formatting-only deviation survives on the merge.
    let blank = parse_cover_fields(
        "Title: '   '\nSeries: ''\nVolume:\nSideVolume: '  '\nAuthor: ' \n'\nBlurb: '   '\n\
         Title2: x\n",
    )
    .unwrap();
    let merge =
        CoverMergeFields::from_metadata_with_config(&metadata(), Some("File blurb".into()), &blank);
    assert_eq!(merge.title, "Metadata Title");
    assert_eq!(merge.series.as_deref(), Some("Metadata Series"));
    assert_eq!(merge.volume.as_deref(), Some("17"));
    assert_eq!(merge.side_volume.as_deref(), Some("XVII"));
    assert_eq!(merge.author, "Metadata Author");
    assert_eq!(merge.blurb.as_deref(), Some("File blurb"));
    assert_eq!(merge.extras.get("Title2").map(String::as_str), Some("x"));
    assert_eq!(
        merge.extras.len(),
        1,
        "blank standard entries are not extras: {:?}",
        merge.extras
    );

    let formatting_only = parse_cover_fields(
        "Title:\n  value: '   '\n  markdown: true\n  style:\n    text-transform: uppercase\n",
    )
    .unwrap();
    let merge = CoverMergeFields::from_metadata_with_config(
        &metadata(),
        Some("File blurb".into()),
        &formatting_only,
    );
    assert_eq!(merge.title, "Metadata Title");
    let title_formatting = merge.field_formatting("Title");
    assert!(title_formatting.markdown);
    assert_eq!(
        title_formatting.style.text_transform,
        Some(TextTransform::Uppercase)
    );
    assert_eq!(
        merge.field_formatting("Blurb").markdown,
        true,
        "Blurb markdown is on by default"
    );
    assert!(!merge.field_formatting("Author").markdown);
}

#[test]
fn formatting_deviations_change_the_metadata_snapshot_digest() {
    let default_merge = CoverMergeFields::from_metadata_with_config(
        &metadata(),
        Some("File blurb".into()),
        &CoverFieldConfig::new(),
    );
    let default_snapshot = CoverMetadataSnapshot::from(&default_merge);
    assert_eq!(default_snapshot.side_volume, "XVII");
    assert!(
        default_snapshot.field_formatting.is_empty(),
        "defaults are derived, never stored as deviations"
    );

    let config = parse_cover_fields(
        "Title:\n  markdown: true\n  style:\n    text-transform: uppercase\n\
         Blurb:\n  markdown: true\nAuthor:\n  markdown: false\n\
         Tagline:\n  value: Night\n  markdown: true\n",
    )
    .unwrap();
    let deviations = config.formatting_deviations();
    assert!(deviations.contains_key("Title"), "{deviations:?}");
    assert!(deviations.contains_key("Tagline"), "{deviations:?}");
    assert!(
        !deviations.contains_key("Blurb"),
        "Blurb markdown true is its default: {deviations:?}"
    );
    assert!(
        !deviations.contains_key("Author"),
        "Author markdown false is its default: {deviations:?}"
    );
    let title = config.resolved_formatting("Title");
    assert!(title.markdown);
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));

    let merge = CoverMergeFields::from_metadata_with_config(
        &metadata(),
        Some("File blurb".into()),
        &config,
    );
    let snapshot = CoverMetadataSnapshot::from(&merge);
    assert_eq!(snapshot.title, "Metadata Title");
    assert_eq!(snapshot.side_volume, "XVII");
    assert_eq!(
        snapshot.extras.get("Tagline").map(String::as_str),
        Some("Night")
    );
    assert_eq!(
        snapshot.field_formatting.get("Title"),
        Some(&title),
        "formatting deviations travel in the snapshot"
    );
    assert_ne!(
        snapshot.digest(),
        default_snapshot.digest(),
        "a formatting deviation must change the freshness digest"
    );

    // Changing only the transform (or only markdown) changes the digest again.
    let changed = parse_cover_fields(
        "Title:\n  markdown: true\n  style:\n    text-transform: lowercase\n\
         Tagline:\n  value: Night\n  markdown: true\n",
    )
    .unwrap();
    let changed_merge = CoverMergeFields::from_metadata_with_config(
        &metadata(),
        Some("File blurb".into()),
        &changed,
    );
    let changed_snapshot = CoverMetadataSnapshot::from(&changed_merge);
    assert_ne!(changed_snapshot.digest(), snapshot.digest());
    let markdown_only = parse_cover_fields(
        "Title:\n  markdown: true\n  style:\n    text-transform: lowercase\n\
         Tagline:\n  value: Night\n",
    )
    .unwrap();
    let markdown_merge = CoverMergeFields::from_metadata_with_config(
        &metadata(),
        Some("File blurb".into()),
        &markdown_only,
    );
    assert_ne!(
        CoverMetadataSnapshot::from(&markdown_merge).digest(),
        changed_snapshot.digest(),
        "toggling custom markdown without changing text must change the digest"
    );

    // Older snapshots without side_volume/field_formatting remain readable.
    let legacy: CoverMetadataSnapshot = serde_json::from_value(serde_json::json!({
        "title": "T",
        "series": "",
        "volume": "",
        "author": "A",
        "blurb": "",
        "isbn": "",
        "extras": {}
    }))
    .unwrap();
    assert_eq!(legacy.side_volume, "");
    assert!(legacy.field_formatting.is_empty());
}
