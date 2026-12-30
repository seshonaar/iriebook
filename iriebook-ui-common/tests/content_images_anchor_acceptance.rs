//! Independent acceptance for content-image page-break anchor persistence and
//! layout retention over real temporary book folders.
//!
//! Covers all nine grid anchors in the sparse v1 manifest and core directive
//! order, center omission, non-center anchor refusal without page break and in
//! malformed manifests before writes, and anchor retention across replace,
//! import overwrite/skip/new, rename key moves, and delete key removal.

use image::{Rgb, RgbImage};
use iriebook::utilities::content_image_layout::{ContentImageAnchor, ContentImagePageContainer};
use iriebook_ui_common::{
    ContentImageImportDecision, ContentImageImportDecisionKind, ContentImageImportOutcome,
    ContentImageLayoutSettings, ContentImageRow, ContentImagesState, content_images_delete,
    content_images_import, content_images_rename, content_images_replace,
    content_images_save_layout, content_images_state,
};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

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
        placement: None,
        ..ContentImageLayoutSettings::default()
    }
}

fn default_settings() -> ContentImageLayoutSettings {
    settings(None, None, None, None, false)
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

const ANCHORS: [(ContentImageAnchor, &str); 9] = [
    (ContentImageAnchor::TopLeft, "top-left"),
    (ContentImageAnchor::TopCenter, "top-center"),
    (ContentImageAnchor::TopRight, "top-right"),
    (ContentImageAnchor::MiddleLeft, "middle-left"),
    (ContentImageAnchor::Center, "center"),
    (ContentImageAnchor::MiddleRight, "middle-right"),
    (ContentImageAnchor::BottomLeft, "bottom-left"),
    (ContentImageAnchor::BottomCenter, "bottom-center"),
    (ContentImageAnchor::BottomRight, "bottom-right"),
];

#[test]
fn anchor_manifest_disk_truth_covers_grid_and_omits_default_center() {
    let directory = TempDir::new().unwrap();
    let folder = directory.path();
    let manuscript = "![Map](images/map.png)\n";
    let book_path = book(&directory, manuscript);
    let blurb = "![Other](images/other.png)\n";
    let copyright = "Copyright\n";
    fs::write(folder.join("blurb.md"), blurb).unwrap();
    fs::write(folder.join("copyright.txt"), copyright).unwrap();
    let images = folder.join("images");
    write_png(&images.join("map.png"), 400, 200);
    write_png(&images.join("other.png"), 200, 400);
    let manifest = manifest_path(&directory);

    let state = content_images_save_layout(
        &book_path,
        "images/map.png",
        &settings(
            Some("  The old city  "),
            Some(" 60% "),
            Some("2IN"),
            Some(ContentImageAnchor::TopLeft),
            true,
        ),
    )
    .unwrap();
    let map = row(&state, "images/map.png");
    assert_eq!(
        map.layout,
        settings(
            Some("The old city"),
            Some("60%"),
            Some("2in"),
            Some(ContentImageAnchor::TopLeft),
            true
        )
    );
    assert_eq!(
        map.syntax,
        "[IMAGE: images/map.png | The old city]{width=60% height=2in anchor=top-left .page-break .printable-area}"
    );
    assert_eq!(
        fs::read_to_string(&manifest).unwrap(),
        concat!(
            "# Content image layout settings for this book.\n",
            "version: 1\n",
            "images:\n",
            "  images/map.png:\n",
            "    description: The old city\n",
            "    width: 60%\n",
            "    height: 2in\n",
            "    anchor: top-left\n",
            "    page_break: true\n",
            "    page_container: printable-area\n",
        ),
        "non-center anchor is persisted sparsely between height and page_break"
    );

    for (anchor, token) in ANCHORS {
        let state = content_images_save_layout(
            &book_path,
            "images/map.png",
            &settings(Some("Map"), Some("60%"), None, Some(anchor), true),
        )
        .unwrap();
        let map = row(&state, "images/map.png");
        let manifest_text = fs::read_to_string(&manifest).unwrap();
        if anchor == ContentImageAnchor::Center {
            assert_eq!(map.layout.anchor, None);
            assert_eq!(
                map.syntax,
                "[IMAGE: images/map.png | Map]{width=60% .page-break .printable-area}"
            );
            assert!(
                !manifest_text.contains("anchor:"),
                "center anchor must be omitted from the manifest: {manifest_text}"
            );
        } else {
            assert_eq!(map.layout.anchor, Some(anchor));
            assert_eq!(
                map.syntax,
                format!(
                    "[IMAGE: images/map.png | Map]{{width=60% anchor={token} .page-break .printable-area}}"
                )
            );
            assert!(
                manifest_text.contains(&format!("anchor: {token}")),
                "manifest must store anchor {token}: {manifest_text}"
            );
            assert!(
                !manifest_text.contains("anchor: center"),
                "center anchor must never be written: {manifest_text}"
            );
        }
        let reloaded = content_images_state(&book_path).unwrap();
        assert_eq!(row(&reloaded, "images/map.png").layout, map.layout);
        assert_eq!(row(&reloaded, "images/map.png").syntax, map.syntax);
    }

    let state = content_images_save_layout(
        &book_path,
        "images/map.png",
        &settings(
            Some("Map"),
            Some("60%"),
            None,
            Some(ContentImageAnchor::Center),
            true,
        ),
    )
    .unwrap();
    assert_eq!(row(&state, "images/map.png").layout.anchor, None);
    let state = content_images_save_layout(
        &book_path,
        "images/other.png",
        &settings(
            Some("Other"),
            None,
            Some("2in"),
            Some(ContentImageAnchor::Center),
            true,
        ),
    )
    .unwrap();
    let other = row(&state, "images/other.png");
    assert_eq!(
        other.layout,
        settings(Some("Other"), None, Some("2in"), None, true)
    );
    assert_eq!(
        other.syntax,
        "[IMAGE: images/other.png | Other]{height=2in .page-break .printable-area}"
    );
    let manifest_text = fs::read_to_string(&manifest).unwrap();
    assert!(!manifest_text.contains("anchor:"), "{manifest_text}");
    assert!(manifest_text.contains("images/other.png:"));
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(fs::read_to_string(folder.join("blurb.md")).unwrap(), blurb);
    assert_eq!(
        fs::read_to_string(folder.join("copyright.txt")).unwrap(),
        copyright
    );
    assert!(
        snapshot(folder)
            .iter()
            .all(|(path, _, _)| !path.starts_with('.')),
        "no hidden temporary files remain"
    );
}

#[test]
fn anchor_without_page_break_and_malformed_anchor_manifests_are_refused_before_writes() {
    let directory = TempDir::new().unwrap();
    let folder = directory.path();
    let manuscript = "![Map](images/map.png)\n";
    let book_path = book(&directory, manuscript);
    let images = folder.join("images");
    write_png(&images.join("map.png"), 400, 200);
    write_png(&images.join("other.png"), 200, 400);
    let manifest = manifest_path(&directory);
    content_images_save_layout(
        &book_path,
        "images/map.png",
        &settings(
            Some("Map"),
            Some("60%"),
            None,
            Some(ContentImageAnchor::TopLeft),
            true,
        ),
    )
    .unwrap();
    let before = fs::read_to_string(&manifest).unwrap();

    for anchor in [
        ContentImageAnchor::TopLeft,
        ContentImageAnchor::MiddleRight,
        ContentImageAnchor::BottomCenter,
    ] {
        let error = content_images_save_layout(
            &book_path,
            "images/other.png",
            &settings(None, None, None, Some(anchor), false),
        )
        .unwrap_err();
        assert!(
            error.to_ascii_lowercase().contains("anchor"),
            "{anchor:?}: {error}"
        );
        assert_eq!(fs::read_to_string(&manifest).unwrap(), before);
        assert_eq!(
            row(
                &content_images_state(&book_path).unwrap(),
                "images/other.png"
            )
            .layout,
            default_settings()
        );
    }

    let state = content_images_save_layout(
        &book_path,
        "images/other.png",
        &settings(None, None, None, Some(ContentImageAnchor::Center), false),
    )
    .unwrap();
    assert_eq!(row(&state, "images/other.png").layout, default_settings());
    assert_eq!(
        fs::read_to_string(&manifest).unwrap(),
        before,
        "empty center-without-page-break save is a no-op"
    );

    let sources = TempDir::new().unwrap();
    let new_source = sources.path().join("new.png");
    write_png(&new_source, 12, 12);
    let overwrite_source = sources.path().join("map.png");
    write_png(&overwrite_source, 16, 16);
    let replacement = sources.path().join("replacement.png");
    write_png(&replacement, 18, 18);

    let malformed_documents = [
        "version: 1\nimages:\n  images/map.png:\n    description: Map\n    anchor: top-left\n",
        "version: 1\nimages:\n  images/map.png:\n    anchor: top-left\n",
        "version: 1\nimages:\n  images/map.png:\n    anchor: top-left\n    page_break: false\n",
        "version: 1\nimages:\n  images/map.png:\n    anchor: top-left\n    page_break: true\n",
        "version: 1\nimages:\n  images/map.png:\n    anchor: diagonal\n    page_break: true\n    page_container: printable-area\n",
        "version: 1\nimages:\n  images/map.png:\n    anchor: TOP-LEFT\n    page_break: true\n    page_container: printable-area\n",
        "version: 1\nimages:\n  images/map.png:\n    anchor: center\n    page_break: false\n",
    ];
    for malformed in malformed_documents {
        fs::write(&manifest, malformed).unwrap();
        let snapshot_before = snapshot(folder);

        let error = content_images_state(&book_path).err().unwrap();
        assert!(
            error.to_ascii_lowercase().contains("anchor")
                || error.to_ascii_lowercase().contains("content-images.yaml"),
            "{malformed:?}: {error}"
        );
        assert_eq!(snapshot(folder), snapshot_before);

        let error = content_images_save_layout(
            &book_path,
            "images/map.png",
            &settings(
                Some("Map"),
                None,
                None,
                Some(ContentImageAnchor::BottomRight),
                true,
            ),
        )
        .unwrap_err();
        assert!(!error.is_empty());
        assert_eq!(snapshot(folder), snapshot_before);

        let error =
            content_images_replace(&book_path, "images/map.png", &source_path(&replacement))
                .unwrap_err();
        assert!(!error.is_empty());
        assert_eq!(snapshot(folder), snapshot_before);

        let error = content_images_rename(&book_path, "images/map.png", "atlas.png").unwrap_err();
        assert!(!error.is_empty());
        assert_eq!(snapshot(folder), snapshot_before);

        let error = content_images_delete(&book_path, "images/map.png").unwrap_err();
        assert!(!error.is_empty());
        assert_eq!(snapshot(folder), snapshot_before);

        let error = content_images_import(&book_path, &[source_path(&new_source)], &[])
            .err()
            .unwrap();
        assert!(!error.is_empty());
        assert_eq!(snapshot(folder), snapshot_before);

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
        assert!(!error.is_empty());
        assert_eq!(snapshot(folder), snapshot_before);
    }

    let center_manifest = "version: 1\nimages:\n  images/map.png:\n    description: Map\n    anchor: center\n    page_break: true\n    page_container: printable-area\n";
    fs::write(&manifest, center_manifest).unwrap();
    let state = content_images_state(&book_path).unwrap();
    let map = row(&state, "images/map.png");
    assert_eq!(map.layout, settings(Some("Map"), None, None, None, true));
    assert_eq!(
        map.syntax,
        "[IMAGE: images/map.png | Map]{.page-break .printable-area}"
    );
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
}

#[test]
fn replace_import_rename_and_delete_preserve_anchored_layout_entries() {
    let directory = TempDir::new().unwrap();
    let folder = directory.path();
    let manuscript = "![Map](images/map.png)\n";
    let book_path = book(&directory, manuscript);
    let blurb = "![Other](images/other.png)\n";
    let copyright = "Copyright\n";
    fs::write(folder.join("blurb.md"), blurb).unwrap();
    fs::write(folder.join("copyright.txt"), copyright).unwrap();
    let images = folder.join("images");
    write_png(&images.join("map.png"), 400, 200);
    write_png(&images.join("other.png"), 200, 400);
    write_png(&images.join("plain.png"), 100, 100);
    let manifest = manifest_path(&directory);
    content_images_save_layout(
        &book_path,
        "images/map.png",
        &settings(
            Some("Map"),
            Some("60%"),
            None,
            Some(ContentImageAnchor::BottomRight),
            true,
        ),
    )
    .unwrap();
    content_images_save_layout(
        &book_path,
        "images/other.png",
        &settings(
            Some("Other"),
            None,
            None,
            Some(ContentImageAnchor::TopCenter),
            true,
        ),
    )
    .unwrap();
    let manifest_before = fs::read_to_string(&manifest).unwrap();
    let map_syntax =
        "[IMAGE: images/map.png | Map]{width=60% anchor=bottom-right .page-break .printable-area}";
    let other_syntax =
        "[IMAGE: images/other.png | Other]{anchor=top-center .page-break .printable-area}";

    let sources = TempDir::new().unwrap();
    let replacement = sources.path().join("replacement.png");
    write_png(&replacement, 40, 20);
    let state =
        content_images_replace(&book_path, "images/map.png", &source_path(&replacement)).unwrap();
    assert_eq!(row(&state, "images/map.png").syntax, map_syntax);
    assert_eq!(
        row(&state, "images/map.png").layout.anchor,
        Some(ContentImageAnchor::BottomRight)
    );
    assert_eq!(fs::read_to_string(&manifest).unwrap(), manifest_before);

    let overwrite = sources.path().join("map.png");
    write_png(&overwrite, 30, 15);
    let (state, imported, overwritten, skipped) = completed(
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
    assert_eq!((imported, overwritten, skipped), (0, 1, 0));
    assert_eq!(row(&state, "images/map.png").syntax, map_syntax);
    assert_eq!(
        row(&state, "images/map.png").layout.anchor,
        Some(ContentImageAnchor::BottomRight)
    );
    assert_eq!(fs::read_to_string(&manifest).unwrap(), manifest_before);

    let (state, imported, overwritten, skipped) = completed(
        content_images_import(
            &book_path,
            &[source_path(&overwrite)],
            &[ContentImageImportDecision {
                source_path: source_path(&overwrite),
                decision: ContentImageImportDecisionKind::Skip,
            }],
        )
        .unwrap(),
    );
    assert_eq!((imported, overwritten, skipped), (0, 0, 1));
    assert_eq!(row(&state, "images/map.png").syntax, map_syntax);
    assert_eq!(fs::read_to_string(&manifest).unwrap(), manifest_before);

    let photo = sources.path().join("photo.png");
    write_png(&photo, 12, 12);
    let (state, imported, overwritten, skipped) =
        completed(content_images_import(&book_path, &[source_path(&photo)], &[]).unwrap());
    assert_eq!((imported, overwritten, skipped), (1, 0, 0));
    assert_eq!(
        row(&state, "images/map.png").layout.anchor,
        Some(ContentImageAnchor::BottomRight)
    );
    assert_eq!(row(&state, "images/other.png").syntax, other_syntax);
    assert_eq!(fs::read_to_string(&manifest).unwrap(), manifest_before);

    let state = content_images_rename(&book_path, "images/map.png", "atlas.png").unwrap();
    assert_eq!(
        row(&state, "images/atlas.png").layout,
        settings(
            Some("Map"),
            Some("60%"),
            None,
            Some(ContentImageAnchor::BottomRight),
            true
        )
    );
    assert_eq!(
        row(&state, "images/atlas.png").syntax,
        "[IMAGE: images/atlas.png | Map]{width=60% anchor=bottom-right .page-break .printable-area}"
    );
    assert!(
        state
            .images
            .iter()
            .all(|row| row.relative_path != "images/map.png")
    );
    let manifest_after_rename = fs::read_to_string(&manifest).unwrap();
    assert!(!manifest_after_rename.contains("images/map.png"));
    assert!(manifest_after_rename.contains("images/atlas.png:"));
    assert!(manifest_after_rename.contains("anchor: bottom-right"));
    assert!(manifest_after_rename.contains("anchor: top-center"));

    let state = content_images_rename(&book_path, "images/plain.png", "plain-renamed.png").unwrap();
    assert_eq!(
        row(&state, "images/plain-renamed.png").layout,
        default_settings()
    );
    assert_eq!(
        fs::read_to_string(&manifest).unwrap(),
        manifest_after_rename,
        "unconfigured rename leaves anchored manifest unchanged"
    );

    let state = content_images_delete(&book_path, "images/atlas.png").unwrap();
    assert!(
        state
            .images
            .iter()
            .all(|row| row.relative_path != "images/atlas.png")
    );
    let manifest_after_delete = fs::read_to_string(&manifest).unwrap();
    assert!(!manifest_after_delete.contains("images/atlas.png"));
    assert!(manifest_after_delete.contains("images/other.png:"));
    assert!(manifest_after_delete.contains("anchor: top-center"));
    assert_eq!(
        row(&state, "images/other.png").layout.anchor,
        Some(ContentImageAnchor::TopCenter)
    );

    content_images_delete(&book_path, "images/other.png").unwrap();
    assert!(
        !manifest.exists(),
        "deleting the last anchored entry removes the manifest"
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
            .all(|(path, _, _)| !path.starts_with('.')),
        "no hidden temporary files remain"
    );
}
