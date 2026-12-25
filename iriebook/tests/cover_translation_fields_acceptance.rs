//! Independent acceptance for cover fields in the translation metadata chapter.
//!
//! Exercises the public projection and write-back seam: only cover entries
//! with explicit values are offered as `Cover text: <name>`; formatting-only
//! standard entries are not offered and survive acceptance while translated
//! cover values are written back without copying metadata defaults into
//! `cover.yaml`.

use iriebook::resource_access::translation_metadata::{apply, source_bundle};
use iriebook::utilities::cover_field_config::parse_cover_fields;
use iriebook::utilities::cover_style::TextTransform;
use iriebook::utilities::translation_metadata::{parse_translation, render};
use std::fs;
use std::path::Path;

fn edition() -> tempfile::TempDir {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    fs::write(
        root.join("metadata.yaml"),
        "title: Edition Title\nauthor: Edition Author\nbelongs-to-collection: Edition Series\nlanguage: ro\n",
    )
    .unwrap();
    fs::write(root.join("blurb.md"), "[left] Edition blurb sentence.\n").unwrap();
    fs::write(
        root.join("cover.yaml"),
        "Title:\n  value: Old Cover Title\n  markdown: true\n  style:\n    text-transform: uppercase\n\
         Series:\n  style:\n    text-transform: uppercase\n\
         Blurb:\n  style:\n    text-transform: lowercase\n\
         Tagline:\n  value: Old tagline\n  markdown: true\n  style:\n    text-transform: capitalize\n",
    )
    .unwrap();
    directory
}

#[test]
fn translation_preserves_formatting_only_entries_and_updates_cover_values() {
    let directory = edition();
    let root = directory.path();
    let source = source_bundle(root).unwrap();

    assert_eq!(source.title(), Some("Edition Title"));
    assert_eq!(source.author(), Some("Edition Author"));
    assert_eq!(source.series(), Some("Edition Series"));
    assert!(source.blurb().unwrap().contains("Edition blurb sentence."));
    assert_eq!(source.cover_field("Title"), Some("Old Cover Title"));
    assert_eq!(source.cover_field("Tagline"), Some("Old tagline"));
    assert_eq!(
        source.cover_field("Series"),
        None,
        "formatting-only Series has no value to translate"
    );
    assert_eq!(
        source.cover_field("Blurb"),
        None,
        "formatting-only Blurb has no value to translate"
    );

    let rendered = render(&source);
    assert!(
        rendered.contains("## Cover text: Title"),
        "entries with values are offered: {rendered}"
    );
    assert!(rendered.contains("## Cover text: Tagline"), "{rendered}");
    assert!(
        !rendered.contains("## Cover text: Series"),
        "formatting-only Series must not be offered: {rendered}"
    );
    assert!(
        !rendered.contains("## Cover text: Blurb"),
        "formatting-only Blurb must not be offered: {rendered}"
    );

    let edited = rendered
        .replace("Edition Title", "Translated Title")
        .replace("Edition Author", "Translated Author")
        .replace("Edition Series", "Translated Series")
        .replace(
            "[left] Edition blurb sentence.",
            "[left] Translated blurb sentence.",
        )
        .replace("Old Cover Title", "New Cover Title")
        .replace("Old tagline", "New tagline");
    let translated = parse_translation(&edited, &source).unwrap();
    assert_eq!(translated.cover_field("Title"), Some("New Cover Title"));
    assert_eq!(translated.cover_field("Tagline"), Some("New tagline"));

    apply(root, &source, &translated, None).unwrap();

    let stored_text = fs::read_to_string(root.join("cover.yaml")).unwrap();
    assert!(
        !stored_text.contains("Edition Title")
            && !stored_text.contains("Edition Author")
            && !stored_text.contains("Edition Series")
            && !stored_text.contains("Edition blurb sentence."),
        "accepting metadata must not copy metadata defaults into cover.yaml: {stored_text}"
    );
    let stored = parse_cover_fields(&stored_text).unwrap();

    let title = stored.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("New Cover Title"));
    assert_eq!(title.markdown, Some(true));
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));
    let tagline = stored.get("Tagline").unwrap();
    assert_eq!(tagline.value.as_deref(), Some("New tagline"));
    assert_eq!(tagline.markdown, Some(true));
    assert_eq!(
        tagline.style.text_transform,
        Some(TextTransform::Capitalize)
    );

    let series = stored.get("Series").unwrap();
    assert_eq!(series.value, None, "formatting-only entry stays sparse");
    assert_eq!(series.style.text_transform, Some(TextTransform::Uppercase));
    assert!(
        stored.resolved_formatting("Series").markdown,
        "an active transform requires markdown even for a formatting-only entry"
    );
    let blurb = stored.get("Blurb").unwrap();
    assert_eq!(blurb.value, None, "formatting-only Blurb stays sparse");
    assert_eq!(blurb.style.text_transform, Some(TextTransform::Lowercase));
    assert!(stored.resolved_formatting("Blurb").markdown);

    let reloaded = source_bundle(root).unwrap();
    assert_eq!(reloaded.title(), Some("Translated Title"));
    assert_eq!(reloaded.author(), Some("Translated Author"));
    assert_eq!(reloaded.series(), Some("Translated Series"));
    assert_eq!(reloaded.blurb(), Some("[left] Translated blurb sentence."));
    assert_eq!(reloaded.cover_field("Title"), Some("New Cover Title"));
    assert_eq!(reloaded.cover_field("Tagline"), Some("New tagline"));
    assert_eq!(
        reloaded.cover_field("Series"),
        None,
        "formatting-only entries remain unoffered after acceptance"
    );
    assert_eq!(reloaded.cover_field("Blurb"), None);

    let metadata = fs::read_to_string(root.join("metadata.yaml")).unwrap();
    assert!(metadata.contains("Translated Title"), "{metadata}");
    assert_eq!(
        fs::read_to_string(root.join("blurb.md")).unwrap(),
        "[left] Translated blurb sentence.\n"
    );
}

fn write_edition_minimal(root: &Path, cover_yaml: &str) {
    fs::write(
        root.join("metadata.yaml"),
        "title: Edition Title\nauthor: Edition Author\nlanguage: ro\n",
    )
    .unwrap();
    fs::write(root.join("cover.yaml"), cover_yaml).unwrap();
}

#[test]
fn malformed_cover_config_and_reserved_translation_headings_are_refused() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    write_edition_minimal(
        root,
        "Title:\n  markdown: false\n  style:\n    text-transform: uppercase\n",
    );
    let error = source_bundle(root).unwrap_err().to_string();
    assert!(
        error.contains("cover.yaml") && error.contains("cannot disable markdown"),
        "{error}"
    );
    write_edition_minimal(root, "Title: Old Cover Title\nTagline: Night\n");
    let source = source_bundle(root).unwrap();
    let rendered = render(&source);
    assert_eq!(
        fs::read_to_string(root.join("cover.yaml")).unwrap(),
        "Title: Old Cover Title\nTagline: Night\n",
        "reading the translation bundle must not rewrite cover.yaml"
    );
    let reserved = rendered.replace(
        "## Cover text: Tagline\n\nNight",
        "## Cover text: Tagline\n\nNight\n\n## Cover text: FrontArtwork\n\nShadow",
    );
    let error = parse_translation(&reserved, &source)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("FrontArtwork") && error.contains("reserved"),
        "{error}"
    );
    assert!(
        rendered.contains("## Cover text: Tagline\n\nNight"),
        "expected cover field heading in rendered chapter: {rendered}"
    );
    // A formatting-only entry is still preserved if acceptance writes no
    // values at all (all cover entries are formatting-only).
    fs::write(
        root.join("cover.yaml"),
        "Title:\n  style:\n    text-transform: uppercase\nTagline:\n  markdown: true\n",
    )
    .unwrap();
    let source_only_formatting = source_bundle(root).unwrap();
    assert!(source_only_formatting.cover_fields().next().is_none());
    let before = fs::read_to_string(root.join("cover.yaml")).unwrap();
    let translated =
        parse_translation(&render(&source_only_formatting), &source_only_formatting).unwrap();
    apply(root, &source_only_formatting, &translated, None).unwrap();
    assert_eq!(
        fs::read_to_string(root.join("cover.yaml")).unwrap(),
        before,
        "accepting a chapter with no cover values leaves formatting-only config intact"
    );
}
