//! Independent real-filesystem acceptance for automatic page-placement
//! metadata on the content-images catalog and sparse `content-images.yaml`
//! manifest.
//!
//! Covers published chapter options/has-dedication state, exact placement YAML,
//! copyable directive isolation, target/conflict validation before writes,
//! satellite-reference allowance, placement retention across replace/import,
//! rename key moves, clear/delete cleanup, and malformed placement manifests
//! aborting catalog reads and mutations.

use image::{Rgb, RgbImage};
use iriebook::utilities::content_image_layout::{
    ContentImageAnchor, ContentImagePageContainer, ContentImagePlacement,
};
use iriebook_ui_common::{
    ContentImageImportDecision, ContentImageImportDecisionKind, ContentImageImportOutcome,
    ContentImageLayoutSettings, ContentImageRow, ContentImagesState, content_images_delete,
    content_images_import, content_images_rename, content_images_replace,
    content_images_save_layout, content_images_state,
};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const MANUSCRIPT: &str = "\
# Synthetic Book

### *For my family*

## Prologue

Prologue prose.

## Chapter 7

Chapter prose.
";

fn write_png(path: &Path, width: u32, height: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    RgbImage::from_pixel(width, height, Rgb([30, 120, 200]))
        .save(path)
        .unwrap();
}

fn book(directory: &TempDir, manuscript: &str) -> PathBuf {
    let book = directory.path().join("book.md");
    fs::write(&book, manuscript).unwrap();
    book
}

fn manifest_path(directory: &TempDir) -> PathBuf {
    directory.path().join("content-images.yaml")
}

fn source_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn settings(
    description: Option<&str>,
    width: Option<&str>,
    height: Option<&str>,
    anchor: Option<ContentImageAnchor>,
    page_break: bool,
    placement: Option<ContentImagePlacement>,
) -> ContentImageLayoutSettings {
    ContentImageLayoutSettings {
        description: description.map(str::to_string),
        width: width.map(str::to_string),
        height: height.map(str::to_string),
        anchor,
        page_break,
        page_container: if page_break {
            ContentImagePageContainer::PrintableArea
        } else {
            ContentImagePageContainer::FullPage
        },
        placement,
        ..ContentImageLayoutSettings::default()
    }
}

fn row<'a>(state: &'a ContentImagesState, relative: &str) -> &'a ContentImageRow {
    state
        .images
        .iter()
        .find(|row| row.relative_path == relative)
        .unwrap_or_else(|| panic!("missing catalog row {relative}"))
}

fn completed(outcome: ContentImageImportOutcome) -> (ContentImagesState, u32, u32, u32) {
    match outcome {
        ContentImageImportOutcome::Completed {
            state,
            imported,
            overwritten,
            skipped,
        } => (state, imported, overwritten, skipped),
        ContentImageImportOutcome::NeedsDecisions { conflicts } => {
            panic!("expected completed import, got conflicts {conflicts:#?}")
        }
    }
}

fn snapshot(root: &Path) -> Vec<(String, bool, Vec<u8>)> {
    fn walk(root: &Path, directory: &Path, out: &mut Vec<(String, bool, Vec<u8>)>) {
        let mut entries: Vec<_> = fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap())
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let metadata = fs::symlink_metadata(&path).unwrap();
            if metadata.file_type().is_dir() {
                out.push((format!("{relative}/"), true, Vec::new()));
                walk(root, &path, out);
            } else {
                out.push((relative, false, fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}

fn assert_manifest_error(error: &str) {
    let lowered = error.to_ascii_lowercase();
    assert!(
        lowered.contains("content-images.yaml") || lowered.contains("manifest"),
        "expected a manifest validation error, got: {error}"
    );
}

#[test]
fn catalog_reports_published_chapters_and_placement_manifest_is_exact_sparse_yaml() {
    let directory = TempDir::new().unwrap();
    let folder = directory.path();
    let book_path = book(&directory, MANUSCRIPT);
    let images = folder.join("images");
    write_png(&images.join("after.png"), 20, 10);
    write_png(&images.join("before.png"), 24, 12);
    write_png(&images.join("plain.png"), 12, 12);
    let manifest = manifest_path(&directory);

    let initial = content_images_state(&book_path).unwrap();
    assert!(initial.has_dedication);
    assert_eq!(
        initial
            .chapters
            .iter()
            .map(|chapter| (chapter.ordinal, chapter.title.as_str()))
            .collect::<Vec<_>>(),
        vec![(1, "Prologue"), (2, "Chapter 1")]
    );
    assert_eq!(initial.images.len(), 3);
    for item in &initial.images {
        assert!(!item.used);
        assert_eq!(item.layout, ContentImageLayoutSettings::default());
        assert!(!item.syntax.contains("placement"));
    }

    let after_layout = settings(
        Some("  After dedication  "),
        Some(" 60% "),
        None,
        Some(ContentImageAnchor::TopLeft),
        true,
        Some(ContentImagePlacement::AfterDedication),
    );
    let state = content_images_save_layout(&book_path, "images/after.png", &after_layout).unwrap();
    assert!(state.has_dedication);
    assert_eq!(state.chapters.len(), 2);
    let after = row(&state, "images/after.png");
    assert_eq!(
        after.layout,
        settings(
            Some("After dedication"),
            Some("60%"),
            None,
            Some(ContentImageAnchor::TopLeft),
            true,
            Some(ContentImagePlacement::AfterDedication),
        )
    );
    assert_eq!(
        after.syntax,
        "[IMAGE: images/after.png | After dedication]{width=60% anchor=top-left .page-break .printable-area}"
    );
    assert!(!after.syntax.contains("placement"));
    assert!(!after.syntax.contains("after-dedication"));
    assert!(!after.used);
    assert_eq!(
        fs::read_to_string(&manifest).unwrap(),
        concat!(
            "# Content image layout settings for this book.\n",
            "version: 1\n",
            "images:\n",
            "  images/after.png:\n",
            "    description: After dedication\n",
            "    width: 60%\n",
            "    anchor: top-left\n",
            "    page_break: true\n",
            "    page_container: printable-area\n",
            "    placement:\n",
            "      slot: after-dedication\n",
        )
    );

    let before_layout = settings(
        Some("Before chapter"),
        None,
        Some("2in"),
        Some(ContentImageAnchor::BottomRight),
        true,
        Some(ContentImagePlacement::BeforeChapter {
            chapter: 2,
            title: "Chapter 1".to_string(),
        }),
    );
    let state =
        content_images_save_layout(&book_path, "images/before.png", &before_layout).unwrap();
    let before = row(&state, "images/before.png");
    assert_eq!(before.layout, before_layout);
    assert_eq!(
        before.syntax,
        "[IMAGE: images/before.png | Before chapter]{height=2in anchor=bottom-right .page-break .printable-area}"
    );
    assert!(!before.syntax.contains("before-chapter"));
    assert!(!before.syntax.contains("Chapter 1"));
    assert_eq!(
        fs::read_to_string(&manifest).unwrap(),
        concat!(
            "# Content image layout settings for this book.\n",
            "version: 1\n",
            "images:\n",
            "  images/after.png:\n",
            "    description: After dedication\n",
            "    width: 60%\n",
            "    anchor: top-left\n",
            "    page_break: true\n",
            "    page_container: printable-area\n",
            "    placement:\n",
            "      slot: after-dedication\n",
            "  images/before.png:\n",
            "    description: Before chapter\n",
            "    height: 2in\n",
            "    anchor: bottom-right\n",
            "    page_break: true\n",
            "    page_container: printable-area\n",
            "    placement:\n",
            "      slot: before-chapter\n",
            "      chapter: 2\n",
            "      title: Chapter 1\n",
        )
    );
    assert_eq!(
        row(&state, "images/plain.png").layout,
        ContentImageLayoutSettings::default()
    );

    let reloaded = content_images_state(&book_path).unwrap();
    assert_eq!(row(&reloaded, "images/after.png").layout, after.layout);
    assert_eq!(row(&reloaded, "images/before.png").layout, before.layout);
    assert_eq!(reloaded.chapters, initial.chapters);
    assert!(reloaded.has_dedication);

    // Clearing the placement with page break removes the sparse entry.
    let cleared = content_images_save_layout(
        &book_path,
        "images/after.png",
        &settings(None, None, None, None, false, None),
    )
    .unwrap();
    assert_eq!(
        row(&cleared, "images/after.png").layout,
        ContentImageLayoutSettings::default()
    );
    let disk = fs::read_to_string(&manifest).unwrap();
    assert!(!disk.contains("images/after.png"), "{disk}");
    assert!(disk.contains("images/before.png"), "{disk}");

    let cleared =
        content_images_save_layout(&book_path, "images/before.png", &Default::default()).unwrap();
    assert!(
        row(&cleared, "images/before.png")
            .layout
            .placement
            .is_none()
    );
    assert!(
        !manifest.exists(),
        "clearing the last placement entry removes the manifest"
    );
    assert_eq!(fs::read_to_string(&book_path).unwrap(), MANUSCRIPT);
    assert!(
        snapshot(folder)
            .iter()
            .all(|(path, _, _)| !path.starts_with('.'))
    );
}

#[test]
fn save_placement_rejects_invalid_targets_and_manuscript_conflicts_without_writes() {
    let before_settings = settings(
        None,
        None,
        None,
        None,
        true,
        Some(ContentImagePlacement::BeforeChapter {
            chapter: 1,
            title: "Prologue".to_string(),
        }),
    );
    let cases: Vec<(&str, ContentImageLayoutSettings, &str)> = vec![
        (
            "## Prologue\n\nText.\n",
            settings(
                None,
                None,
                None,
                None,
                true,
                Some(ContentImagePlacement::AfterDedication),
            ),
            "no dedication page",
        ),
        (
            "## Prologue\n\nText.\n",
            settings(
                None,
                None,
                None,
                None,
                true,
                Some(ContentImagePlacement::BeforeChapter {
                    chapter: 2,
                    title: "Chapter 2".to_string(),
                }),
            ),
            "1 chapters",
        ),
        (
            "## Prologue\n\nText.\n",
            settings(
                None,
                None,
                None,
                None,
                true,
                Some(ContentImagePlacement::BeforeChapter {
                    chapter: 1,
                    title: "Old Title".to_string(),
                }),
            ),
            "Old Title",
        ),
        (
            "## Prologue\n\nText.\n",
            settings(
                None,
                None,
                None,
                None,
                true,
                Some(ContentImagePlacement::BeforeChapter {
                    chapter: 0,
                    title: "Prologue".to_string(),
                }),
            ),
            "chapter must be at least 1",
        ),
        (
            "## Prologue\n\nText.\n",
            settings(
                None,
                None,
                None,
                None,
                false,
                Some(ContentImagePlacement::AfterDedication),
            ),
            "page placement can only be set when page break is selected",
        ),
    ];

    for (index, (manuscript, layout, expected)) in cases.into_iter().enumerate() {
        let directory = TempDir::new().unwrap();
        let folder = directory.path();
        let book_path = book(&directory, manuscript);
        write_png(&folder.join("images/map.png"), 20, 10);
        let before = snapshot(folder);
        let error = content_images_save_layout(&book_path, "images/map.png", &layout)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(expected),
            "case {index}: expected {expected:?} in {error}"
        );
        assert_eq!(snapshot(folder), before, "case {index} must not write");
    }

    let conflicts = [
        "## Prologue\n\n[IMAGE: images/map.png]\n",
        "## Prologue\n\n\\[IMAGE: images/map.png\\]\n",
        "## Prologue\n\n![Map](images/map.png)\n",
        "## Prologue\n\n![Map][map]\n\n[map]: images/map.png\n",
    ];
    for (index, manuscript) in conflicts.into_iter().enumerate() {
        let directory = TempDir::new().unwrap();
        let folder = directory.path();
        let book_path = book(&directory, manuscript);
        write_png(&folder.join("images/map.png"), 20, 10);
        write_png(&folder.join("images/other.png"), 10, 10);
        content_images_save_layout(
            &book_path,
            "images/other.png",
            &settings(Some("Other"), None, None, None, false, None),
        )
        .unwrap();
        let before = snapshot(folder);
        let error =
            content_images_save_layout(&book_path, "images/map.png", &before_settings).unwrap_err();
        assert!(
            error.contains("cannot also be referenced"),
            "conflict case {index}: {error}"
        );
        assert_eq!(
            snapshot(folder),
            before,
            "conflict case {index} must not write"
        );
    }
}

#[test]
fn satellite_references_do_not_block_placement_or_rewrite_satellites() {
    let directory = TempDir::new().unwrap();
    let folder = directory.path();
    let manuscript = "## Prologue\n\nPrologue prose.\n";
    let book_path = book(&directory, manuscript);
    let blurb = "![Blurb](images/map.png)\n";
    let copyright = "Copyright\n[IMAGE: images/map.png]\n";
    fs::write(folder.join("blurb.md"), blurb).unwrap();
    fs::write(folder.join("copyright.txt"), copyright).unwrap();
    write_png(&folder.join("images/map.png"), 20, 10);
    let manifest = manifest_path(&directory);

    let layout = settings(
        Some("Placed map"),
        Some("50%"),
        None,
        Some(ContentImageAnchor::MiddleRight),
        true,
        Some(ContentImagePlacement::BeforeChapter {
            chapter: 1,
            title: "Prologue".to_string(),
        }),
    );
    let state = content_images_save_layout(&book_path, "images/map.png", &layout).unwrap();
    let map = row(&state, "images/map.png");
    assert_eq!(map.layout, layout);
    assert!(map.used, "satellite reference still marks the row as used");
    assert_eq!(
        map.syntax,
        "[IMAGE: images/map.png | Placed map]{width=50% anchor=middle-right .page-break .printable-area}"
    );
    assert_eq!(
        fs::read_to_string(&manifest).unwrap(),
        concat!(
            "# Content image layout settings for this book.\n",
            "version: 1\n",
            "images:\n",
            "  images/map.png:\n",
            "    description: Placed map\n",
            "    width: 50%\n",
            "    anchor: middle-right\n",
            "    page_break: true\n",
            "    page_container: printable-area\n",
            "    placement:\n",
            "      slot: before-chapter\n",
            "      chapter: 1\n",
            "      title: Prologue\n",
        )
    );
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(fs::read_to_string(folder.join("blurb.md")).unwrap(), blurb);
    assert_eq!(
        fs::read_to_string(folder.join("copyright.txt")).unwrap(),
        copyright
    );

    content_images_save_layout(&book_path, "images/map.png", &Default::default()).unwrap();
    assert!(!manifest.exists());
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(fs::read_to_string(folder.join("blurb.md")).unwrap(), blurb);
    assert_eq!(
        fs::read_to_string(folder.join("copyright.txt")).unwrap(),
        copyright
    );
}

#[test]
fn placement_survives_replace_and_import_moves_on_rename_and_removes_on_delete() {
    let directory = TempDir::new().unwrap();
    let folder = directory.path();
    let manuscript = MANUSCRIPT;
    let book_path = book(&directory, manuscript);
    let blurb = "Blurb\n";
    let copyright = "Copyright\n";
    fs::write(folder.join("blurb.md"), blurb).unwrap();
    fs::write(folder.join("copyright.txt"), copyright).unwrap();
    let images = folder.join("images");
    write_png(&images.join("map.png"), 20, 10);
    write_png(&images.join("other.png"), 20, 10);
    let manifest = manifest_path(&directory);

    let map_layout = settings(
        Some("Map"),
        Some("60%"),
        None,
        Some(ContentImageAnchor::BottomLeft),
        true,
        Some(ContentImagePlacement::AfterDedication),
    );
    let other_layout = settings(
        None,
        Some("30%"),
        None,
        None,
        true,
        Some(ContentImagePlacement::BeforeChapter {
            chapter: 1,
            title: "Prologue".to_string(),
        }),
    );
    content_images_save_layout(&book_path, "images/map.png", &map_layout).unwrap();
    content_images_save_layout(&book_path, "images/other.png", &other_layout).unwrap();
    let manifest_before = fs::read_to_string(&manifest).unwrap();

    let sources = TempDir::new().unwrap();
    let replacement = sources.path().join("replacement.png");
    write_png(&replacement, 40, 30);
    let state =
        content_images_replace(&book_path, "images/map.png", &source_path(&replacement)).unwrap();
    assert_eq!(row(&state, "images/map.png").layout, map_layout);
    assert_eq!(
        row(&state, "images/map.png").syntax,
        "[IMAGE: images/map.png | Map]{width=60% anchor=bottom-left .page-break .printable-area}"
    );
    assert_eq!(fs::read_to_string(&manifest).unwrap(), manifest_before);

    let overwrite = sources.path().join("map.png");
    write_png(&overwrite, 50, 25);
    let (state, _, overwritten, _) = completed(
        content_images_import(
            &book_path,
            &[source_path(&overwrite)],
            &[ContentImageImportDecision {
                source_path: source_path(&overwrite),
                decision: ContentImageImportDecisionKind::Overwrite,
            }],
        )
        .unwrap(),
    );
    assert_eq!(overwritten, 1);
    assert_eq!(row(&state, "images/map.png").layout, map_layout);
    assert_eq!(fs::read_to_string(&manifest).unwrap(), manifest_before);

    let new_source = sources.path().join("new.png");
    write_png(&new_source, 12, 12);
    let (state, imported, _, _) =
        completed(content_images_import(&book_path, &[source_path(&new_source)], &[]).unwrap());
    assert_eq!(imported, 1);
    assert_eq!(
        row(&state, "images/new.png").layout,
        ContentImageLayoutSettings::default()
    );
    assert_eq!(fs::read_to_string(&manifest).unwrap(), manifest_before);

    let state = content_images_rename(&book_path, "images/map.png", "atlas.png").unwrap();
    let atlas = row(&state, "images/atlas.png");
    assert_eq!(atlas.layout, map_layout);
    assert_eq!(
        atlas.syntax,
        "[IMAGE: images/atlas.png | Map]{width=60% anchor=bottom-left .page-break .printable-area}"
    );
    let disk = fs::read_to_string(&manifest).unwrap();
    assert!(!disk.contains("images/map.png"), "{disk}");
    assert!(disk.contains("images/atlas.png"), "{disk}");
    assert!(
        disk.contains("placement:\n      slot: after-dedication"),
        "{disk}"
    );
    assert!(disk.contains("images/other.png"), "{disk}");
    assert!(disk.contains("slot: before-chapter"), "{disk}");
    assert_eq!(row(&state, "images/other.png").layout, other_layout);

    let state = content_images_delete(&book_path, "images/atlas.png").unwrap();
    assert!(
        state
            .images
            .iter()
            .all(|row| row.relative_path != "images/atlas.png")
    );
    let disk = fs::read_to_string(&manifest).unwrap();
    assert!(!disk.contains("images/atlas.png"), "{disk}");
    assert!(disk.contains("images/other.png"), "{disk}");

    content_images_delete(&book_path, "images/other.png").unwrap();
    assert!(
        !manifest.exists(),
        "deleting the last placed image removes the manifest"
    );
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(fs::read_to_string(folder.join("blurb.md")).unwrap(), blurb);
    assert_eq!(
        fs::read_to_string(folder.join("copyright.txt")).unwrap(),
        copyright
    );
    assert!(
        snapshot(folder)
            .iter()
            .all(|(path, _, _)| !path.starts_with('.'))
    );
}

#[test]
fn malformed_placement_manifest_aborts_catalog_and_mutations_before_writes() {
    let directory = TempDir::new().unwrap();
    let folder = directory.path();
    let manuscript = "## Prologue\n\nText.\n";
    let book_path = book(&directory, manuscript);
    let images = folder.join("images");
    write_png(&images.join("map.png"), 20, 10);
    write_png(&images.join("other.png"), 10, 10);
    let manifest = manifest_path(&directory);
    let sources = TempDir::new().unwrap();
    let new_source = sources.path().join("new.png");
    write_png(&new_source, 12, 12);
    let overwrite_source = sources.path().join("map.png");
    write_png(&overwrite_source, 16, 16);
    let replacement = sources.path().join("replacement.png");
    write_png(&replacement, 18, 18);

    let malformed_documents = [
        "version: 1\nimages:\n  images/map.png:\n    placement:\n      slot: after-dedication\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: false\n    placement:\n      slot: after-dedication\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    placement:\n      slot: before-chapter\n      chapter: 0\n      title: Prologue\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    placement:\n      slot: before-chapter\n      chapter: 1\n      title: ''\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    placement:\n      slot: before-chapter\n      chapter: 1\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    placement:\n      slot: before-cover\n",
        "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    placement:\n      slot: after-dedication\n      extra: true\n",
    ];

    for malformed in malformed_documents {
        fs::write(&manifest, malformed).unwrap();
        let before = snapshot(folder);

        let error = content_images_state(&book_path).err().unwrap();
        assert_manifest_error(&error);
        assert_eq!(snapshot(folder), before);

        let error = content_images_save_layout(
            &book_path,
            "images/map.png",
            &settings(
                None,
                None,
                None,
                None,
                true,
                Some(ContentImagePlacement::AfterDedication),
            ),
        )
        .unwrap_err();
        assert_manifest_error(&error);
        assert_eq!(snapshot(folder), before);

        let error =
            content_images_replace(&book_path, "images/map.png", &source_path(&replacement))
                .unwrap_err();
        assert_manifest_error(&error);
        assert_eq!(snapshot(folder), before);

        let error = content_images_rename(&book_path, "images/map.png", "atlas.png").unwrap_err();
        assert_manifest_error(&error);
        assert_eq!(snapshot(folder), before);

        let error = content_images_delete(&book_path, "images/map.png").unwrap_err();
        assert_manifest_error(&error);
        assert_eq!(snapshot(folder), before);

        let error = content_images_import(&book_path, &[source_path(&new_source)], &[])
            .err()
            .unwrap();
        assert_manifest_error(&error);
        assert_eq!(snapshot(folder), before);

        let error = content_images_import(
            &book_path,
            &[source_path(&overwrite_source)],
            &[ContentImageImportDecision {
                source_path: source_path(&overwrite_source),
                decision: ContentImageImportDecisionKind::Overwrite,
            }],
        )
        .err()
        .unwrap();
        assert_manifest_error(&error);
        assert_eq!(snapshot(folder), before);
    }
}

#[test]
fn save_rejects_duplicate_targets_before_manifest_write_for_both_slots() {
    let directory = TempDir::new().unwrap();
    let folder = directory.path();
    let manuscript = "### *For my family*\n\n## Prologue\n\nText.\n\n## Chapter 1\n\nMore.\n";
    let book_path = book(&directory, manuscript);
    write_png(&folder.join("images/after.png"), 20, 10);
    write_png(&folder.join("images/before.png"), 20, 10);
    let manifest = manifest_path(&directory);
    let after_layout = settings(
        Some("After"),
        None,
        None,
        None,
        true,
        Some(ContentImagePlacement::AfterDedication),
    );
    content_images_save_layout(&book_path, "images/after.png", &after_layout).unwrap();
    let before = snapshot(folder);
    let error = content_images_save_layout(
        &book_path,
        "images/before.png",
        &settings(
            Some("Duplicate after"),
            None,
            None,
            None,
            true,
            Some(ContentImagePlacement::AfterDedication),
        ),
    )
    .unwrap_err();
    assert!(
        error.contains("images/before.png")
            && error.contains("conflicts with")
            && error.contains("images/after.png"),
        "duplicate after-dedication error: {error}"
    );
    assert_eq!(snapshot(folder), before);

    // Different slots are independent; same-slot identity ignores the title snapshot.
    let chapter_two = settings(
        Some("One"),
        None,
        None,
        None,
        true,
        Some(ContentImagePlacement::BeforeChapter {
            chapter: 2,
            title: "Chapter 1".to_string(),
        }),
    );
    content_images_save_layout(&book_path, "images/after.png", &chapter_two).unwrap();
    let before = snapshot(folder);
    let error = content_images_save_layout(
        &book_path,
        "images/before.png",
        &settings(
            None,
            None,
            None,
            None,
            true,
            Some(ContentImagePlacement::BeforeChapter {
                chapter: 2,
                title: "Stale title".to_string(),
            }),
        ),
    )
    .unwrap_err();
    assert!(
        error.contains("images/before.png")
            && error.contains("conflicts with")
            && error.contains("images/after.png"),
        "duplicate before-chapter error: {error}"
    );
    assert_eq!(snapshot(folder), before);

    let before_manifest = fs::read_to_string(&manifest).unwrap();
    content_images_save_layout(
        &book_path,
        "images/after.png",
        &settings(
            Some("Updated after same slot"),
            Some("50%"),
            None,
            None,
            true,
            Some(ContentImagePlacement::BeforeChapter {
                chapter: 2,
                title: "Chapter 1".to_string(),
            }),
        ),
    )
    .unwrap();
    let disk = fs::read_to_string(&manifest).unwrap();
    assert!(disk.contains("Updated after same slot"), "{disk}");
    assert!(disk.contains("slot: before-chapter"), "{disk}");
    assert_ne!(disk, before_manifest);

    let before = snapshot(folder);
    content_images_save_layout(
        &book_path,
        "images/before.png",
        &settings(
            None,
            None,
            None,
            None,
            true,
            Some(ContentImagePlacement::BeforeChapter {
                chapter: 1,
                title: "Prologue".to_string(),
            }),
        ),
    )
    .unwrap();
    assert!(snapshot(folder) != before);
    let disk = fs::read_to_string(&manifest).unwrap();
    assert!(disk.contains("images/after.png"), "{disk}");
    assert!(disk.contains("images/before.png"), "{disk}");
    assert_eq!(disk.matches("slot: before-chapter").count(), 2, "{disk}");
}
