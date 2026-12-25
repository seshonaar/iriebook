//! Independent acceptance for config-aware translation metadata validation and
//! refresh compatibility.
//!
//! Exercises the public resource/manager seams: validation uses the edition's
//! effective per-field `cover.yaml` formatting; malformed markup in enabled
//! standard/custom fields fails with the field name and paragraph, disabled
//! fields stay literal, existing default entry points keep Blurb-only rich
//! text, refresh compatibility follows the same effective formatting, and
//! metadata chapter acceptance through `EditorialDraftManager` loads the
//! edition configuration.

use iriebook::managers::edition_manager::{CreateEditionRequest, EditionManager};
use iriebook::managers::editorial_drafts::EditorialDraftManager;
use iriebook::managers::editorial_manager::EditorialManager;
use iriebook::resource_access::translation_metadata::{
    apply, cover_config, source_bundle, validate_translation,
};
use iriebook::utilities::cover_field_config::{format_cover_fields, parse_cover_fields};
use iriebook::utilities::cover_style::TextTransform;
use iriebook::utilities::translation_metadata::{
    MetadataBundle, MetadataField, MetadataFieldKey, MetadataRefreshAction, merge_refresh,
    merge_refresh_with_config, parse, parse_translation, parse_translation_with_config, render,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn write_edition(root: &Path, cover_yaml: Option<&str>) {
    fs::write(
        root.join("metadata.yaml"),
        "title: Edition Title\nauthor: Edition Author\nbelongs-to-collection: Edition Series\nlanguage: ro\n",
    )
    .unwrap();
    fs::write(root.join("blurb.md"), "[left] Edition blurb.\n").unwrap();
    if let Some(cover) = cover_yaml {
        fs::write(root.join("cover.yaml"), cover).unwrap();
    }
}

fn edited_bundle(source: &MetadataBundle, edits: &[(MetadataFieldKey, &str)]) -> MetadataBundle {
    MetadataBundle::new(
        source
            .fields()
            .iter()
            .map(|field| {
                let value = edits
                    .iter()
                    .find(|(key, _)| key == &field.key)
                    .map(|(_, value)| (*value).to_owned())
                    .unwrap_or_else(|| field.value.clone());
                MetadataField {
                    key: field.key.clone(),
                    value,
                }
            })
            .collect(),
    )
    .unwrap()
}

#[test]
fn config_aware_validation_uses_enabled_fields_and_keeps_disabled_fields_literal() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    write_edition(
        root,
        Some(
            "Title:\n  markdown: true\n  style:\n    text-transform: uppercase\n\
             Series:\n  style:\n    text-transform: uppercase\n\
             Tagline:\n  value: Old tagline\n  markdown: true\n  style:\n    text-transform: capitalize\n\
             Blurb:\n  markdown: false\n\
             Motto:\n  value: '**literal Motto**'\n",
        ),
    );

    let config = cover_config(root).unwrap();
    assert!(config.resolved_formatting("Title").uses_markdown());
    assert_eq!(
        config.resolved_formatting("Title").style.text_transform,
        Some(TextTransform::Uppercase)
    );
    assert!(
        config.resolved_formatting("Series").uses_markdown(),
        "a formatting-only field transform enables effective rich text"
    );
    assert!(config.resolved_formatting("Tagline").uses_markdown());
    assert!(!config.resolved_formatting("Blurb").uses_markdown());
    assert!(!config.resolved_formatting("Motto").uses_markdown());

    let source = source_bundle(root).unwrap();
    assert_eq!(source.title(), Some("Edition Title"));
    assert_eq!(source.cover_field("Tagline"), Some("Old tagline"));
    assert_eq!(source.cover_field("Motto"), Some("**literal Motto**"));
    assert_eq!(
        source.cover_field("Title"),
        None,
        "formatting-only standard entries are not offered as cover values"
    );
    assert_eq!(source.cover_field("Series"), None);

    let translated = edited_bundle(
        &source,
        &[
            (MetadataFieldKey::Title, "**Translated** title"),
            (MetadataFieldKey::Author, "Translated Author"),
            (MetadataFieldKey::Series, "Translated Series"),
            (
                MetadataFieldKey::Blurb,
                "[right] **open <span style=\"color: nope\">x",
            ),
            (
                MetadataFieldKey::Cover("Tagline".into()),
                "A new **tagline**",
            ),
            (MetadataFieldKey::Cover("Motto".into()), "**open motto"),
        ],
    );
    let text = render(&translated);

    let accepted = validate_translation(root, &text, &source).unwrap();
    assert_eq!(accepted.title(), Some("**Translated** title"));
    assert_eq!(
        accepted.blurb(),
        Some("[right] **open <span style=\"color: nope\">x"),
        "disabled Blurb markup and markers stay literal"
    );
    assert_eq!(accepted.cover_field("Tagline"), Some("A new **tagline**"));
    assert_eq!(
        accepted.cover_field("Motto"),
        Some("**open motto"),
        "disabled custom fields keep markup-like characters literal"
    );

    // Malformed enabled standard, custom, and formatting-only fields fail with
    // the field name and paragraph number.
    let fields = [
        (
            "**Translated** title",
            "**open title",
            "Title",
            "paragraph 1",
        ),
        (
            "A new **tagline**",
            "<span style=\"color: nope\">tagline</span>",
            "Tagline",
            "paragraph 1",
        ),
        (
            "Translated Series",
            "<span style=\"font-size: huge\">Translated Series</span>",
            "Series",
            "paragraph 1",
        ),
    ];
    for (from, to, field, paragraph) in fields {
        let malformed = text.replace(from, to);
        assert_ne!(
            malformed, text,
            "fixture replacement for {field} must apply"
        );
        let error = validate_translation(root, &malformed, &source)
            .unwrap_err()
            .to_string();
        assert!(error.contains(field), "expected field {field}: {error}");
        assert!(
            error.contains(paragraph),
            "expected {paragraph} for {field}: {error}"
        );
    }

    // Enabled fields also enforce square-bracket marker preservation; disabled
    // fields skip that check entirely.
    for (from, to, field) in [
        (
            "**Translated** title",
            "[left] **Translated** title",
            "Title",
        ),
        ("Translated Series", "[right] Translated Series", "Series"),
    ] {
        let changed = text.replace(from, to);
        let error = validate_translation(root, &changed, &source)
            .unwrap_err()
            .to_string();
        assert!(error.contains(field), "{error}");
        assert!(error.contains("square-bracket markers"), "{error}");
    }

    // Accepting the disabled literal translation writes it back without
    // rewriting the formatting configuration.
    apply(root, &source, &accepted, None).unwrap();
    assert_eq!(
        fs::read_to_string(root.join("blurb.md")).unwrap(),
        "[right] **open <span style=\"color: nope\">x\n"
    );
    let stored = cover_config(root).unwrap();
    assert!(!stored.resolved_formatting("Blurb").uses_markdown());
    assert!(stored.resolved_formatting("Series").uses_markdown());
    assert_eq!(
        stored
            .get("Tagline")
            .and_then(|entry| entry.value.as_deref()),
        Some("A new **tagline**")
    );
    assert_eq!(
        stored.get("Motto").and_then(|entry| entry.value.as_deref()),
        Some("**open motto")
    );
    let reloaded = source_bundle(root).unwrap();
    assert_eq!(
        reloaded.blurb(),
        Some("[right] **open <span style=\"color: nope\">x")
    );
    assert_eq!(reloaded.cover_field("Motto"), Some("**open motto"));

    // A malformed cover.yaml blocks both configuration loading and validation.
    let bad = tempfile::tempdir().unwrap();
    write_edition(
        bad.path(),
        Some("Title:\n  markdown: false\n  style:\n    text-transform: uppercase\n"),
    );
    let error = cover_config(bad.path()).unwrap_err().to_string();
    assert!(
        error.contains("cover.yaml") && error.contains("cannot disable markdown"),
        "{error}"
    );
    let error = source_bundle(bad.path()).unwrap_err().to_string();
    assert!(
        error.contains("cover.yaml") && error.contains("cannot disable markdown"),
        "{error}"
    );
    let error = validate_translation(bad.path(), &text, &source)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("cover.yaml") && error.contains("cannot disable markdown"),
        "{error}"
    );
}

#[test]
fn legacy_parse_translation_defaults_stay_blurb_only_until_configured() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    write_edition(root, None);
    let source = source_bundle(root).unwrap();

    let literal_title = edited_bundle(
        &source,
        &[
            (MetadataFieldKey::Title, "**literal title"),
            (MetadataFieldKey::Blurb, "[left] Translated **blurb**."),
        ],
    );
    let literal_text = render(&literal_title);
    let accepted = parse_translation(&literal_text, &source).unwrap();
    assert_eq!(
        accepted.title(),
        Some("**literal title"),
        "without configuration Title stays literal"
    );
    assert_eq!(accepted.blurb(), Some("[left] Translated **blurb**."));

    let malformed_blurb =
        literal_text.replace("[left] Translated **blurb**.", "[left] **open literal");
    let error = parse_translation(&malformed_blurb, &source)
        .unwrap_err()
        .to_string();
    assert!(
        error.to_ascii_lowercase().contains("blurb") && error.contains("paragraph 1"),
        "{error}"
    );

    let title_enabled =
        parse_cover_fields("Title:\n  markdown: true\nBlurb:\n  markdown: false\n").unwrap();
    let malformed_title = literal_text.replace("**literal title", "**open title");
    let error = parse_translation_with_config(&malformed_title, &source, &title_enabled)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("Title") && error.contains("paragraph 1"),
        "{error}"
    );

    // Disabling Blurb lets malformed markup through while Title remains literal.
    let blurb_disabled = parse_cover_fields("Blurb:\n  markdown: false\n").unwrap();
    let accepted =
        parse_translation_with_config(&malformed_blurb, &source, &blurb_disabled).unwrap();
    assert_eq!(accepted.blurb(), Some("[left] **open literal"));
    assert_eq!(accepted.title(), Some("**literal title"));
}

fn bundle(fields: &[(&str, &str)]) -> MetadataBundle {
    MetadataBundle::new(
        fields
            .iter()
            .map(|(key, value)| MetadataField {
                key: match *key {
                    "Title" => MetadataFieldKey::Title,
                    "Author" => MetadataFieldKey::Author,
                    "Series" => MetadataFieldKey::Series,
                    "Blurb" => MetadataFieldKey::Blurb,
                    other => MetadataFieldKey::Cover(other.to_owned()),
                },
                value: (*value).to_owned(),
            })
            .collect(),
    )
    .unwrap()
}

#[test]
fn refresh_compatibility_follows_effective_per_field_formatting() {
    let old_source = bundle(&[
        ("Title", "Old Title"),
        ("Author", "Old Author"),
        ("Series", "Old Series"),
        ("Blurb", "[left] Old blurb."),
        ("Tagline", "[center] Source tagline"),
        ("Motto", "Old motto"),
    ]);
    let old_working = bundle(&[
        ("Title", "**broken title"),
        ("Author", "**literal author"),
        ("Series", "**broken series"),
        ("Blurb", "[right] **literal blurb"),
        ("Tagline", "[center] Old tagline"),
        ("Motto", "**literal motto"),
    ]);
    let new_source = bundle(&[
        ("Title", "New Title"),
        ("Author", "New Author"),
        ("Series", "New Series"),
        ("Blurb", "[left] New blurb."),
        ("Tagline", "[center] New tagline"),
        ("Motto", "New motto"),
    ]);

    let config = parse_cover_fields(
        "Title:\n  markdown: true\n  style:\n    text-transform: uppercase\n\
         Series:\n  style:\n    text-transform: uppercase\n\
         Blurb:\n  markdown: false\n\
         Tagline:\n  style:\n    text-transform: capitalize\n",
    )
    .unwrap();
    let formatted = format_cover_fields(&config).unwrap();
    assert!(formatted.contains("Blurb:"), "{formatted}");
    assert!(formatted.contains("markdown: false"), "{formatted}");
    assert_eq!(parse_cover_fields(&formatted).unwrap(), config);

    let refresh =
        merge_refresh_with_config(&old_source, &old_working, &new_source, &config).unwrap();

    let kept = |key: MetadataFieldKey| {
        refresh
            .fields
            .iter()
            .find(|field| field.key == key)
            .unwrap_or_else(|| panic!("missing refresh change for {key}"))
            .translation_kept
    };
    assert_eq!(refresh.working.title(), Some("New Title"));
    assert!(!kept(MetadataFieldKey::Title));
    assert_eq!(refresh.working.series(), Some("New Series"));
    assert!(!kept(MetadataFieldKey::Series));
    assert_eq!(
        refresh.working.author(),
        Some("**literal author"),
        "Author remains literal by default"
    );
    assert!(kept(MetadataFieldKey::Author));
    assert_eq!(
        refresh.working.blurb(),
        Some("[right] **literal blurb"),
        "disabled Blurb keeps its literal translation even when markers changed"
    );
    assert!(kept(MetadataFieldKey::Blurb));
    assert_eq!(
        refresh.working.cover_field("Tagline"),
        Some("[center] Old tagline")
    );
    assert!(kept(MetadataFieldKey::Cover("Tagline".into())));
    assert_eq!(
        refresh.working.cover_field("Motto"),
        Some("**literal motto")
    );
    assert!(kept(MetadataFieldKey::Cover("Motto".into())));
    assert!(
        refresh
            .fields
            .iter()
            .all(|field| { field.action == MetadataRefreshAction::Changed })
    );

    // The legacy entry point keeps Blurb rich and treats every other field
    // literal: broken Title/Series text is kept, while incompatible Blurb is
    // replaced by the new source.
    let legacy = merge_refresh(&old_source, &old_working, &new_source).unwrap();
    let legacy_kept = |key: MetadataFieldKey| {
        legacy
            .fields
            .iter()
            .find(|field| field.key == key)
            .unwrap()
            .translation_kept
    };
    assert_eq!(legacy.working.title(), Some("**broken title"));
    assert!(legacy_kept(MetadataFieldKey::Title));
    assert_eq!(legacy.working.series(), Some("**broken series"));
    assert!(legacy_kept(MetadataFieldKey::Series));
    assert_eq!(legacy.working.blurb(), Some("[left] New blurb."));
    assert!(!legacy_kept(MetadataFieldKey::Blurb));
    assert!(legacy_kept(MetadataFieldKey::Author));
    assert!(legacy_kept(MetadataFieldKey::Cover("Tagline".into())));
}

fn source_fixture() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("book");
    fs::create_dir_all(&folder).unwrap();
    let source = folder.join("novel.md");
    fs::write(&source, "## Chapter one\n\nSynthetic original prose.\n").unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "title: Source Title\nauthor: Source Author\nbelongs-to-collection: Source Series\nlanguage: ro\n",
    )
    .unwrap();
    fs::write(folder.join("blurb.md"), "[left] Source blurb.\n").unwrap();
    fs::write(folder.join("copyright.txt"), "Synthetic rights notice.\n").unwrap();
    let created = EditionManager::create_edition(
        &source,
        CreateEditionRequest {
            folder_name: Some("english".into()),
            name: "English".into(),
            source_language: "ro".into(),
            target_language: "en".into(),
        },
    )
    .unwrap();
    let edition = created.manuscript_path.parent().unwrap().to_path_buf();
    (root, source, edition, created.manuscript_path)
}

#[test]
fn metadata_chapter_acceptance_loads_edition_cover_formatting() {
    let (_root, source_path, edition, _manuscript) = source_fixture();
    fs::write(
        edition.join("cover.yaml"),
        "Title:\n  markdown: true\nBlurb:\n  markdown: false\n\
         Tagline:\n  value: Old tagline\n  markdown: true\n",
    )
    .unwrap();
    let editorial = Arc::new(EditorialManager::default());
    let drafts = EditorialDraftManager::new(editorial.clone());
    let workspace = editorial.initialize(&source_path, &edition).unwrap();
    let metadata_id = workspace.metadata.as_ref().unwrap().id;
    let source_text = workspace.metadata.as_ref().unwrap().source.clone();
    let source = parse(&source_text).unwrap();
    assert_eq!(source.title(), Some("Source Title"));
    assert_eq!(source.cover_field("Tagline"), Some("Old tagline"));

    let malformed = edited_bundle(
        &source,
        &[
            (MetadataFieldKey::Title, "**open title"),
            (
                MetadataFieldKey::Blurb,
                "[right] **literal blurb <span style=\"color: nope\">x",
            ),
            (MetadataFieldKey::Cover("Tagline".into()), "New **tagline**"),
        ],
    );
    let malformed_text = render(&malformed);
    let checkpoint = drafts.start(&edition).unwrap();
    let edited = drafts
        .edit(&edition, &checkpoint, metadata_id, &malformed_text)
        .unwrap();
    let flush_error = drafts.flush(&edition, &edited).unwrap_err().to_string();
    assert!(
        flush_error.contains("Title") && flush_error.contains("paragraph 1"),
        "manager state validation must use the edition cover.yaml formatting: {flush_error}"
    );
    let error = drafts
        .accept(&edition, &edited, metadata_id)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("Title") && error.contains("paragraph 1"),
        "manager acceptance must validate the enabled Title using edition cover.yaml: {error}"
    );
    assert!(
        fs::read_to_string(edition.join("metadata.yaml"))
            .unwrap()
            .contains("Source Title"),
        "a refused acceptance must not write metadata"
    );
    assert_eq!(
        fs::read_to_string(edition.join("blurb.md")).unwrap(),
        "[left] Source blurb.\n",
        "a refused acceptance must not write the blurb"
    );

    let fixed = edited_bundle(
        &source,
        &[
            (MetadataFieldKey::Title, "**bold** title"),
            (
                MetadataFieldKey::Blurb,
                "[right] **literal blurb <span style=\"color: nope\">x",
            ),
            (MetadataFieldKey::Cover("Tagline".into()), "New **tagline**"),
        ],
    );
    let fixed_text = render(&fixed);
    let checkpoint = drafts.start(&edition).unwrap();
    let edited = drafts
        .edit(&edition, &checkpoint, metadata_id, &fixed_text)
        .unwrap();
    drafts.accept(&edition, &edited, metadata_id).unwrap();

    let accepted = source_bundle(&edition).unwrap();
    assert_eq!(accepted.title(), Some("**bold** title"));
    assert_eq!(
        accepted.blurb(),
        Some("[right] **literal blurb <span style=\"color: nope\">x"),
        "disabled Blurb is accepted literally through the manager"
    );
    assert_eq!(accepted.cover_field("Tagline"), Some("New **tagline**"));
    let config = cover_config(&edition).unwrap();
    assert!(config.resolved_formatting("Title").uses_markdown());
    assert!(!config.resolved_formatting("Blurb").uses_markdown());
    assert!(config.resolved_formatting("Tagline").uses_markdown());
    assert_eq!(
        config
            .get("Tagline")
            .and_then(|entry| entry.value.as_deref()),
        Some("New **tagline**")
    );
}

#[test]
fn editorial_manager_state_validation_and_reopen_use_edition_cover_formatting() {
    let (_root, source_path, edition, _manuscript) = source_fixture();
    fs::write(
        edition.join("cover.yaml"),
        "Tagline:\n  value: '**open'\n  markdown: true\nBlurb:\n  markdown: false\n",
    )
    .unwrap();
    let editorial = EditorialManager::default();
    let error = editorial
        .initialize(&source_path, &edition)
        .err()
        .expect("malformed enabled custom cover field must fail initialization")
        .to_string();
    assert!(
        error.contains("Tagline") && error.contains("paragraph 1"),
        "initialize must validate enabled cover fields with edition formatting: {error}"
    );

    // A disabled Blurb containing markup-like literal text is valid, while the
    // enabled custom Tagline must parse under its configured formatting.
    fs::write(
        edition.join("cover.yaml"),
        "Tagline:\n  value: 'Old **tag**'\n  markdown: true\nBlurb:\n  markdown: false\n",
    )
    .unwrap();
    fs::write(
        edition.join("blurb.md"),
        "[right] **open literal <span style=\"color: nope\">x\n",
    )
    .unwrap();
    let workspace = editorial.initialize(&source_path, &edition).unwrap();
    assert!(workspace.state.metadata.is_some());
    assert!(editorial.open(&edition).is_ok());
    assert!(editorial.open_readonly(&edition).is_ok());

    let editorial = Arc::new(editorial);
    let drafts = EditorialDraftManager::new(editorial.clone());
    let started = drafts.start(&edition).unwrap();
    let metadata_id = started.baseline.metadata.as_ref().unwrap().id;
    let metadata = drafts.metadata_text(&edition, &started).unwrap().unwrap();
    assert!(metadata.text.contains("Cover text: Tagline"));
    assert!(
        metadata.text.contains("[right] **open literal"),
        "disabled literal Blurb must survive in the metadata chapter: {}",
        metadata.text
    );
    let malformed = metadata.text.replace("Old **tag**", "New **tag");
    let edited = drafts
        .edit(&edition, &started, metadata_id, &malformed)
        .unwrap();
    let flush_error = drafts.flush(&edition, &edited).unwrap_err().to_string();
    assert!(
        flush_error.contains("Tagline") && flush_error.contains("paragraph 1"),
        "draft flush state validation must use edition cover formatting: {flush_error}"
    );
    let before = fs::read_to_string(edition.join("cover.yaml")).unwrap();
    let accept_error = drafts
        .accept(&edition, &edited, metadata_id)
        .unwrap_err()
        .to_string();
    assert!(
        accept_error.contains("Tagline"),
        "acceptance must reject the malformed enabled custom field: {accept_error}"
    );
    assert_eq!(
        fs::read_to_string(edition.join("cover.yaml")).unwrap(),
        before,
        "refused validation leaves cover.yaml untouched"
    );
    assert!(editorial.open(&edition).is_ok());
}
