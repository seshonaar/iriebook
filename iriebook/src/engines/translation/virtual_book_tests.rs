use super::*;

fn all_inputs() -> VirtualBookInputs {
    VirtualBookInputs {
        metadata: Some("title: Book\n".to_string()),
        cover: Some("title_page:\n  accent: red\n".to_string()),
        blurb: Some("A blurb.\n".to_string()),
        copyright: Some("All rights reserved.\n".to_string()),
        content_images: Some("version: 1\n".to_string()),
        config: Some("{ \"replace-pairs\": [] }\n".to_string()),
        manuscript: "Chapter one.\n\nChapter two.\n".to_string(),
        book_guidance: Some("Keep names.\n".to_string()),
        edition_guidance: Some("Use formal tone.\n".to_string()),
        asset_changes: vec!["cover.jpg changed".into()],
    }
}

#[test]
fn composes_all_sections_in_display_order() {
    let book = compose_virtual_book(&all_inputs());
    let expected = concat!(
        "# Metadata\n\n",
        "title: Book\n\n",
        "# Cover\n\n",
        "title_page:\n  accent: red\n\n",
        "# Blurb\n\n",
        "A blurb.\n\n",
        "# Copyright\n\n",
        "All rights reserved.\n\n",
        "# Content images\n\n",
        "version: 1\n\n",
        "# Configuration\n\n",
        "{ \"replace-pairs\": [] }\n\n",
        "# Manuscript\n\n",
        "Chapter one.\n\nChapter two.\n\n",
        "# Book guidance\n\n",
        "Keep names.\n\n",
        "# Edition guidance\n\n",
        "Use formal tone.\n\n",
        "# Changed assets\n\n",
        "cover.jpg changed\n",
    );
    assert_eq!(book, expected);
}

#[test]
fn omits_absent_sections_and_keeps_empty_manuscript_heading() {
    let book = compose_virtual_book(&VirtualBookInputs::default());
    assert_eq!(book, "# Manuscript\n");
}

#[test]
fn empty_optional_section_still_reports_its_presence() {
    let book = compose_virtual_book(&VirtualBookInputs {
        blurb: Some("\n".into()),
        manuscript: "Text".into(),
        ..Default::default()
    });
    assert_eq!(book, "# Blurb\n\n# Manuscript\n\nText\n");
}

#[test]
fn discovers_edition_folders_from_manifest_paths() {
    let files = vec![
        "book/translations/en/.iriebook/translation/edition.json".to_string(),
        "translations/fr/.iriebook/translation/edition.json".to_string(),
        "book/translations/en/.iriebook/translation/snapshots/abc.md".to_string(),
        "book/.iriebook/translations/project.json".to_string(),
    ];
    let folders = edition_folders_from_files(&files);
    assert_eq!(
        folders.into_iter().collect::<Vec<_>>(),
        vec![
            "book/translations/en".to_string(),
            "translations/fr".to_string()
        ]
    );
    assert_eq!(
        source_project_folders_from_files(&files)
            .into_iter()
            .collect::<Vec<_>>(),
        vec!["book".to_string()]
    );
}

#[test]
fn discovers_original_manuscripts_with_scanner_exclusions() {
    let files = vec![
        "book/story.md".to_string(),
        "book/blurb.md".to_string(),
        "book/summary.md".to_string(),
        "book/previous-books-template.md".to_string(),
        "book/chapter-fixed.md".to_string(),
        "book/notes.txt".to_string(),
        "book/irie/fixed.md".to_string(),
        "book/yard/output.md".to_string(),
        "book/.hidden/secret.md".to_string(),
        "registered/.iriebook/translations/project.json".to_string(),
        "registered/source.md".to_string(),
        "registered/other.md".to_string(),
        "book/translations/en/manuscript.md".to_string(),
        "book/translations/en/.iriebook/translation/edition.json".to_string(),
        "root.md".to_string(),
    ];
    let editions = edition_folders_from_files(&files);
    let registered = source_project_folders_from_files(&files);
    assert_eq!(
        original_manuscript_candidates(&files, &editions, &registered)
            .into_iter()
            .collect::<Vec<_>>(),
        vec!["book/story.md".to_string()]
    );
}

#[test]
fn resolves_edition_sources_and_shared_guidance() {
    assert_eq!(
        source_folder_for_edition("book/translations/en").as_deref(),
        Some("book")
    );
    assert_eq!(
        source_folder_for_edition("translations/en").as_deref(),
        Some("")
    );
    assert_eq!(source_folder_for_edition("book/other/en"), None);
    assert_eq!(
        book_guidance_source_folder("book/.iriebook/translations/manual-instructions.md")
            .as_deref(),
        Some("book")
    );
    assert_eq!(
        book_guidance_source_folder(".iriebook/translations/manual-instructions.md").as_deref(),
        Some("")
    );
    assert_eq!(
        book_guidance_source_folder("book/.iriebook/translations/project.json"),
        None
    );
}

#[test]
fn identifies_internal_translation_paths_and_diffable_text_files() {
    assert!(is_translation_internal_path(
        "book/translations/en/.iriebook/translation/chapters.json"
    ));
    assert!(is_translation_internal_path(
        "book/.iriebook/translations/manual-instructions.md"
    ));
    assert!(!is_translation_internal_path(
        "book/translations/en/manuscript.md"
    ));
    assert!(!is_translation_internal_path(
        "book/.iriebook/other/file.md"
    ));

    for path in [
        "book/manuscript.md",
        "book/metadata.yaml",
        "book/META.YML",
        "book/config.json",
        "book/copyright.TXT",
    ] {
        assert!(is_diffable_text_path(path), "{path}");
    }
    assert!(!is_diffable_text_path("book/cover.jpg"));
    assert!(!is_diffable_text_path("book/no-extension"));
}

#[test]
fn finds_editions_affected_by_edition_files_and_shared_guidance() {
    let folders = edition_folders_from_files(&[
        "book/translations/en/.iriebook/translation/edition.json".into(),
        "book/translations/fr/.iriebook/translation/edition.json".into(),
        "other/translations/en/.iriebook/translation/edition.json".into(),
    ]);
    let affected = affected_edition_folders(
        &[
            "book/translations/en/.iriebook/translation/snapshots/a.md".into(),
            "book/translations/en/metadata.yaml".into(),
        ],
        &folders,
    );
    assert_eq!(
        affected.into_iter().collect::<Vec<_>>(),
        vec!["book/translations/en".to_string()]
    );

    let affected = affected_edition_folders(
        &["book/.iriebook/translations/manual-instructions.md".into()],
        &folders,
    );
    assert_eq!(
        affected.into_iter().collect::<Vec<_>>(),
        vec![
            "book/translations/en".to_string(),
            "book/translations/fr".to_string(),
        ]
    );

    let affected =
        affected_edition_folders(&["book/translations/fr/manuscript.md".into()], &folders);
    assert_eq!(
        affected.into_iter().collect::<Vec<_>>(),
        vec!["book/translations/fr".to_string()]
    );
}
