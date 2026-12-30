//! Independent acceptance for content-image layout attributes and the sparse
//! `content-images.yaml` manifest over real temporary book folders.
//!
//! Drives the public manager operations through disk truth: structured settings
//! are normalized and persisted sparsely (v1), directives are core-generated in
//! the documented order, clearing removes entries and the manifest, catalog
//! reads stay read-only, replace/import keep layout, rename moves the key,
//! delete removes it, and malformed or non-regular manifests abort catalog reads
//! and every mutation before any writes.

use image::{Rgb, RgbImage};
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

fn write_jpeg(path: &Path, width: u32, height: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    RgbImage::from_pixel(width, height, Rgb([200, 110, 40]))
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
    page_break: bool,
) -> ContentImageLayoutSettings {
    ContentImageLayoutSettings {
        description: description.map(str::to_string),
        width: width.map(str::to_string),
        height: height.map(str::to_string),
        anchor: None,
        page_break,
        placement: None,
        ..ContentImageLayoutSettings::default()
    }
}

fn default_settings() -> ContentImageLayoutSettings {
    settings(None, None, None, false)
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
            } else if metadata.file_type().is_symlink() {
                out.push((
                    relative,
                    false,
                    fs::read_link(&path)
                        .unwrap()
                        .to_string_lossy()
                        .as_bytes()
                        .to_vec(),
                ));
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
fn manifest_disk_truth_is_sparse_v1_and_core_generates_ordered_directives() {
    let directory = TempDir::new().unwrap();
    let folder = directory.path();
    let manuscript =
        "# Synthetic Book\n\n![Map](images/map.png)\n[IMAGE: images/nested/photo.jpg]\n";
    let book_path = book(&directory, manuscript);
    let blurb = "![Old](images/map.png)\n";
    let copyright = "[IMAGE: images/nested/photo.jpg]\n";
    fs::write(folder.join("blurb.md"), blurb).unwrap();
    fs::write(folder.join("copyright.txt"), copyright).unwrap();
    let images = folder.join("images");
    write_png(&images.join("map.png"), 30, 20);
    write_jpeg(&images.join("nested/photo.jpg"), 24, 18);
    fs::write(
        images.join("ornament.svg"),
        "<svg xmlns='http://www.w3.org/2000/svg'/>",
    )
    .unwrap();
    let manifest = manifest_path(&directory);

    let state = content_images_state(&book_path).unwrap();
    for relative in [
        "images/map.png",
        "images/nested/photo.jpg",
        "images/ornament.svg",
    ] {
        let image = row(&state, relative);
        assert_eq!(image.layout, default_settings());
        assert_eq!(image.syntax, format!("[IMAGE: {relative}]"));
    }
    assert!(
        !manifest.exists(),
        "reading an absent manifest writes nothing"
    );

    let state = content_images_save_layout(
        &book_path,
        "images/map.png",
        &settings(Some("  The old city  "), Some(" 60% "), Some(" 2IN"), true),
    )
    .unwrap();
    let map = row(&state, "images/map.png");
    assert_eq!(
        map.layout,
        settings(Some("The old city"), Some("60%"), Some("2in"), true)
    );
    assert_eq!(
        map.syntax,
        "[IMAGE: images/map.png | The old city]{width=60% height=2in .page-break .full-page}"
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
            "    page_break: true\n",
        )
    );

    let state = content_images_save_layout(
        &book_path,
        "images/nested/photo.jpg",
        &settings(None, Some(" 50PX "), None, false),
    )
    .unwrap();
    let photo = row(&state, "images/nested/photo.jpg");
    assert_eq!(photo.layout, settings(None, Some("50px"), None, false));
    assert_eq!(photo.syntax, "[IMAGE: images/nested/photo.jpg]{width=50px}");
    let disk = fs::read_to_string(&manifest).unwrap();
    assert_eq!(
        disk,
        concat!(
            "# Content image layout settings for this book.\n",
            "version: 1\n",
            "images:\n",
            "  images/map.png:\n",
            "    description: The old city\n",
            "    width: 60%\n",
            "    height: 2in\n",
            "    page_break: true\n",
            "  images/nested/photo.jpg:\n",
            "    width: 50px\n",
        ),
        "saving one image writes only its explicitly set fields and preserves other entries"
    );

    let state = content_images_save_layout(
        &book_path,
        "images/ornament.svg",
        &settings(Some("  Ornament  "), None, None, false),
    )
    .unwrap();
    assert_eq!(
        row(&state, "images/ornament.svg").syntax,
        "[IMAGE: images/ornament.svg | Ornament]"
    );

    let state = content_images_save_layout(
        &book_path,
        "images/nested/photo.jpg",
        &settings(Some("Portrait"), None, Some(".3CM"), true),
    )
    .unwrap();
    assert_eq!(
        row(&state, "images/nested/photo.jpg").syntax,
        "[IMAGE: images/nested/photo.jpg | Portrait]{height=.3cm .page-break .full-page}"
    );

    let state = content_images_save_layout(
        &book_path,
        "images/map.png",
        &settings(Some("Renamed map"), None, None, false),
    )
    .unwrap();
    let map = row(&state, "images/map.png");
    assert_eq!(map.layout, settings(Some("Renamed map"), None, None, false));
    assert_eq!(map.syntax, "[IMAGE: images/map.png | Renamed map]");
    let disk = fs::read_to_string(&manifest).unwrap();
    assert_eq!(
        disk,
        concat!(
            "# Content image layout settings for this book.\n",
            "version: 1\n",
            "images:\n",
            "  images/map.png:\n",
            "    description: Renamed map\n",
            "  images/nested/photo.jpg:\n",
            "    description: Portrait\n",
            "    height: .3cm\n",
            "    page_break: true\n",
            "  images/ornament.svg:\n",
            "    description: Ornament\n",
        ),
        "cleared fields are removed from the entry while other entries stay sparse"
    );

    let before_read = snapshot(folder);
    let _ = content_images_state(&book_path).unwrap();
    assert_eq!(
        snapshot(folder),
        before_read,
        "catalog reads with a manifest do not write"
    );

    let state = content_images_save_layout(
        &book_path,
        "images/map.png",
        &settings(Some("   "), Some(" "), Some(""), false),
    )
    .unwrap();
    let map = row(&state, "images/map.png");
    assert_eq!(map.layout, default_settings());
    assert_eq!(map.syntax, "[IMAGE: images/map.png]");
    let disk = fs::read_to_string(&manifest).unwrap();
    assert_eq!(
        disk,
        concat!(
            "# Content image layout settings for this book.\n",
            "version: 1\n",
            "images:\n",
            "  images/nested/photo.jpg:\n",
            "    description: Portrait\n",
            "    height: .3cm\n",
            "    page_break: true\n",
            "  images/ornament.svg:\n",
            "    description: Ornament\n",
        ),
        "clearing every field removes only that image's entry"
    );
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(fs::read_to_string(folder.join("blurb.md")).unwrap(), blurb);
    assert_eq!(
        fs::read_to_string(folder.join("copyright.txt")).unwrap(),
        copyright
    );

    let state = content_images_save_layout(
        &book_path,
        "images/nested/photo.jpg",
        &settings(None, None, None, false),
    )
    .unwrap();
    assert_eq!(
        row(&state, "images/nested/photo.jpg").syntax,
        "[IMAGE: images/nested/photo.jpg]"
    );
    assert!(manifest.exists());
    let state = content_images_save_layout(
        &book_path,
        "images/ornament.svg",
        &settings(None, None, None, false),
    )
    .unwrap();
    assert_eq!(
        row(&state, "images/ornament.svg").syntax,
        "[IMAGE: images/ornament.svg]"
    );
    assert!(
        !manifest.exists(),
        "clearing the last entry removes the manifest"
    );
    assert!(
        snapshot(folder)
            .iter()
            .all(|(path, _, _)| !path.starts_with('.')),
        "no hidden temporary files remain"
    );
}

#[test]
fn directive_attributes_are_ordered_and_omit_blank_fields() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory, "# Book\n");
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 10, 10);

    let cases: [(&str, &str, &str, bool, &str); 7] = [
        ("Desc", "", "", false, "[IMAGE: images/map.png | Desc]"),
        ("", "60%", "", false, "[IMAGE: images/map.png]{width=60%}"),
        ("", "", "2in", false, "[IMAGE: images/map.png]{height=2in}"),
        (
            "",
            "",
            "",
            true,
            "[IMAGE: images/map.png]{.page-break .full-page}",
        ),
        (
            "",
            "60%",
            "2in",
            false,
            "[IMAGE: images/map.png]{width=60% height=2in}",
        ),
        (
            "Desc",
            "60%",
            "",
            true,
            "[IMAGE: images/map.png | Desc]{width=60% .page-break .full-page}",
        ),
        (
            "Desc",
            "60%",
            "2in",
            true,
            "[IMAGE: images/map.png | Desc]{width=60% height=2in .page-break .full-page}",
        ),
    ];
    for (description, width, height, page_break, expected) in cases {
        let state = content_images_save_layout(
            &book_path,
            "images/map.png",
            &settings(
                (!description.is_empty()).then_some(description),
                (!width.is_empty()).then_some(width),
                (!height.is_empty()).then_some(height),
                page_break,
            ),
        )
        .unwrap();
        assert_eq!(row(&state, "images/map.png").syntax, expected);
    }

    let state = content_images_save_layout(
        &book_path,
        "images/map.png",
        &settings(
            Some("  Mixed Case  "),
            Some(" .5EM "),
            Some(" 12.5PT "),
            true,
        ),
    )
    .unwrap();
    let map = row(&state, "images/map.png");
    assert_eq!(
        map.layout,
        settings(Some("Mixed Case"), Some(".5em"), Some("12.5pt"), true)
    );
    assert_eq!(
        map.syntax,
        "[IMAGE: images/map.png | Mixed Case]{width=.5em height=12.5pt .page-break .full-page}"
    );
}

#[test]
fn save_layout_rejects_invalid_values_and_targets_without_touching_manifest() {
    let directory = TempDir::new().unwrap();
    let folder = directory.path();
    let manuscript = "![Map](images/map.png)\n";
    let book_path = book(&directory, manuscript);
    let images = folder.join("images");
    write_png(&images.join("map.png"), 20, 10);
    write_png(&images.join("chart.jpg"), 8, 8);
    fs::create_dir(images.join("folder.png")).unwrap();
    let manifest = manifest_path(&directory);
    content_images_save_layout(
        &book_path,
        "images/map.png",
        &settings(Some("Map"), Some("50%"), None, false),
    )
    .unwrap();
    let before = fs::read_to_string(&manifest).unwrap();

    for (invalid, field) in [
        (
            settings(Some("Bad]description"), None, None, false),
            "description",
        ),
        (
            settings(Some("line\nbreak"), None, None, false),
            "description",
        ),
        (
            settings(Some("line\rbreak"), None, None, false),
            "description",
        ),
        (
            settings(Some("tab\there"), None, None, false),
            "description",
        ),
        (
            settings(Some("bell\u{0007}"), None, None, false),
            "description",
        ),
        (settings(None, Some("wide"), None, false), "width"),
        (settings(None, Some("0%"), None, false), "width"),
        (settings(None, Some("0.0in"), None, false), "width"),
        (settings(None, Some("-5%"), None, false), "width"),
        (settings(None, Some("60"), None, false), "width"),
        (settings(None, Some("60 %"), None, false), "width"),
        (settings(None, Some("60pct"), None, false), "width"),
        (settings(None, Some("60in extra"), None, false), "width"),
        (settings(None, Some("NaN%"), None, false), "width"),
        (settings(None, None, Some("infpx"), false), "height"),
        (settings(None, None, Some("0pt"), false), "height"),
        (settings(None, None, Some("-2in"), false), "height"),
    ] {
        let error = content_images_save_layout(&book_path, "images/chart.jpg", &invalid)
            .unwrap_err()
            .to_ascii_lowercase();
        assert!(
            error.contains(field),
            "expected {field} error, got: {error}"
        );
        assert_eq!(
            fs::read_to_string(&manifest).unwrap(),
            before,
            "invalid {field} must not modify the manifest"
        );
        let state = content_images_state(&book_path).unwrap();
        assert_eq!(row(&state, "images/chart.jpg").layout, default_settings());
    }

    for (relative, expected) in [
        ("images/missing.png", "not found"),
        ("images/../book.md", "invalid image file name"),
        ("images/folder.png", "not a regular file"),
        ("images/.hidden.png", "invalid image file name"),
        ("images/", "path is empty"),
        ("book.md", "must be under images/"),
    ] {
        let error = content_images_save_layout(
            &book_path,
            relative,
            &settings(Some("Map"), None, None, false),
        )
        .unwrap_err()
        .to_ascii_lowercase();
        assert!(
            error.contains(expected),
            "{relative}: expected {expected:?}, got: {error}"
        );
        assert_eq!(fs::read_to_string(&manifest).unwrap(), before);
    }

    let state = content_images_save_layout(
        &book_path,
        "images/chart.jpg",
        &settings(Some("   "), Some(" "), Some(""), false),
    )
    .unwrap();
    assert_eq!(row(&state, "images/chart.jpg").layout, default_settings());
    assert_eq!(
        fs::read_to_string(&manifest).unwrap(),
        before,
        "clearing an unconfigured image is a no-op"
    );
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert!(images.join("folder.png").is_dir());
    assert!(
        snapshot(folder)
            .iter()
            .all(|(path, _, _)| !path.starts_with('.'))
    );
}

#[test]
fn malformed_manifest_rejects_catalog_and_every_mutation_before_writes() {
    let directory = TempDir::new().unwrap();
    let folder = directory.path();
    let manuscript = "![Map](images/map.png)\n";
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
        "not: [valid\n",
        "images: {}\n",
        "version: 2\nimages:\n  images/map.png:\n    description: Map\n",
        "version: 1\nextra: true\nimages: {}\n",
        "version: 1\nimages:\n  images/map.png:\n    unknown: true\n",
        "version: 1\nimages:\n  images/map.png: {}\n",
        "version: 1\nimages:\n  images/map.png:\n    width: 0%\n",
        "version: 1\nimages:\n  images/map.png:\n    description: 'Bad]value'\n",
        "version: 1\nimages:\n  ../book.md:\n    description: Map\n",
        "version: 1\nimages:\n  images/../map.png:\n    description: Map\n",
        "version: 1\nimages:\n  images/.hidden.png:\n    description: Map\n",
        "version: 1\nimages: []\n",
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
            &settings(Some("Map"), None, None, false),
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
        assert_eq!(
            snapshot(folder),
            before,
            "malformed manifest must abort a new import before it copies files: {malformed:?}"
        );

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
        assert_eq!(
            snapshot(folder),
            before,
            "malformed manifest must abort an overwrite import before it writes: {malformed:?}"
        );
    }
}

#[test]
fn replace_and_import_preserve_layout_entries_and_leave_unconfigured_manifest_alone() {
    let directory = TempDir::new().unwrap();
    let folder = directory.path();
    let manuscript = "![Map](images/map.png)\n";
    let book_path = book(&directory, manuscript);
    let blurb = "![Blurb](images/map.png)\n";
    let copyright = "Copyright\n";
    fs::write(folder.join("blurb.md"), blurb).unwrap();
    fs::write(folder.join("copyright.txt"), copyright).unwrap();
    let images = folder.join("images");
    write_png(&images.join("map.png"), 20, 10);
    write_png(&images.join("plain.png"), 10, 10);
    let manifest = manifest_path(&directory);
    let layout = settings(Some("Map"), Some("60%"), Some("2in"), true);
    content_images_save_layout(&book_path, "images/map.png", &layout).unwrap();
    let manifest_before = fs::read_to_string(&manifest).unwrap();

    let sources = TempDir::new().unwrap();
    let replacement = sources.path().join("replacement.png");
    write_png(&replacement, 40, 30);
    let replacement_bytes = fs::read(&replacement).unwrap();
    let state =
        content_images_replace(&book_path, "images/map.png", &source_path(&replacement)).unwrap();
    let map = row(&state, "images/map.png");
    assert_eq!(map.layout, layout);
    assert_eq!(
        map.syntax,
        "[IMAGE: images/map.png | Map]{width=60% height=2in .page-break .full-page}"
    );
    assert_eq!(([map.width_px, map.height_px]), [40, 30]);
    assert_eq!(fs::read(images.join("map.png")).unwrap(), replacement_bytes);
    assert_eq!(fs::read_to_string(&manifest).unwrap(), manifest_before);

    let overwrite = sources.path().join("map.png");
    write_png(&overwrite, 50, 25);
    let overwrite_bytes = fs::read(&overwrite).unwrap();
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
    let map = row(&state, "images/map.png");
    assert_eq!(map.layout, layout);
    assert_eq!(
        map.syntax,
        "[IMAGE: images/map.png | Map]{width=60% height=2in .page-break .full-page}"
    );
    assert_eq!(fs::read(images.join("map.png")).unwrap(), overwrite_bytes);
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
    assert_eq!(
        row(&state, "images/map.png").layout,
        layout,
        "skipped conflict keeps the existing layout"
    );
    assert_eq!(fs::read(images.join("map.png")).unwrap(), overwrite_bytes);
    assert_eq!(fs::read_to_string(&manifest).unwrap(), manifest_before);

    let photo = sources.path().join("photo.jpg");
    write_jpeg(&photo, 12, 12);
    let (state, imported, overwritten, skipped) =
        completed(content_images_import(&book_path, &[source_path(&photo)], &[]).unwrap());
    assert_eq!((imported, overwritten, skipped), (1, 0, 0));
    assert_eq!(row(&state, "images/photo.jpg").layout, default_settings());
    assert_eq!(row(&state, "images/map.png").layout, layout);
    assert_eq!(fs::read_to_string(&manifest).unwrap(), manifest_before);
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
fn rename_moves_the_layout_key_preserves_folder_and_refuses_without_manifest_changes() {
    let directory = TempDir::new().unwrap();
    let folder = directory.path();
    let manuscript = "![Photo](images/nested/photo.png)\n";
    let book_path = book(&directory, manuscript);
    let blurb = "[IMAGE: images/nested/photo.png]\n";
    fs::write(folder.join("blurb.md"), blurb).unwrap();
    let images = folder.join("images");
    write_png(&images.join("nested/photo.png"), 20, 10);
    write_png(&images.join("other.png"), 10, 10);
    write_png(&images.join("plain.png"), 10, 10);
    let manifest = manifest_path(&directory);
    content_images_save_layout(
        &book_path,
        "images/nested/photo.png",
        &settings(Some("Photo"), Some("50%"), None, true),
    )
    .unwrap();
    content_images_save_layout(
        &book_path,
        "images/other.png",
        &settings(None, None, Some("2in"), false),
    )
    .unwrap();

    let state =
        content_images_rename(&book_path, "images/nested/photo.png", "portrait.png").unwrap();
    assert!(
        state
            .images
            .iter()
            .all(|row| row.relative_path != "images/nested/photo.png")
    );
    let portrait = row(&state, "images/nested/portrait.png");
    assert_eq!(
        portrait.layout,
        settings(Some("Photo"), Some("50%"), None, true)
    );
    assert_eq!(
        portrait.syntax,
        "[IMAGE: images/nested/portrait.png | Photo]{width=50% .page-break .full-page}"
    );
    assert!(images.join("nested/portrait.png").is_file());
    assert!(!images.join("nested/photo.png").exists());
    let disk = fs::read_to_string(&manifest).unwrap();
    assert!(!disk.contains("images/nested/photo.png"));
    assert!(disk.contains("images/nested/portrait.png"));
    assert!(disk.contains("images/other.png"));
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(fs::read_to_string(folder.join("blurb.md")).unwrap(), blurb);

    let before_refusals = fs::read_to_string(&manifest).unwrap();
    let error = content_images_rename(&book_path, "images/plain.png", "other.png").unwrap_err();
    assert!(error.contains("already exists"), "{error}");
    assert_eq!(fs::read_to_string(&manifest).unwrap(), before_refusals);
    assert!(images.join("plain.png").is_file());
    assert!(images.join("other.png").is_file());

    let state = content_images_rename(&book_path, "images/plain.png", "plain-renamed.png").unwrap();
    assert!(
        state
            .images
            .iter()
            .any(|row| row.relative_path == "images/plain-renamed.png")
    );
    assert_eq!(state.images.len(), 3);
    assert_eq!(
        fs::read_to_string(&manifest).unwrap(),
        before_refusals,
        "renaming an unconfigured image leaves the manifest unchanged"
    );

    let before_invalid = fs::read_to_string(&manifest).unwrap();
    for invalid in [
        "",
        "   ",
        ".",
        "..",
        ".hidden.png",
        "sub/portrait.png",
        "back\\slash.png",
        "tab\tname.png",
    ] {
        let error = content_images_rename(&book_path, "images/other.png", invalid).unwrap_err();
        assert!(!error.is_empty());
        assert_eq!(
            fs::read_to_string(&manifest).unwrap(),
            before_invalid,
            "invalid target {invalid:?} must not change the manifest"
        );
        assert!(images.join("other.png").is_file());
    }

    let state = content_images_rename(&book_path, "images/other.png", "other.png").unwrap();
    assert_eq!(
        row(&state, "images/other.png").layout,
        settings(None, None, Some("2in"), false)
    );
    assert_eq!(
        fs::read_to_string(&manifest).unwrap(),
        before_invalid,
        "same-name rename is a no-op for the manifest"
    );
}

#[test]
fn delete_removes_the_layout_key_and_manifest_when_no_entries_remain() {
    let directory = TempDir::new().unwrap();
    let folder = directory.path();
    let manuscript = "![Map](images/map.png)\n";
    let book_path = book(&directory, manuscript);
    let blurb = "![Other](images/other.png)\n";
    let copyright = "[IMAGE: images/nested/photo.jpg]\n";
    fs::write(folder.join("blurb.md"), blurb).unwrap();
    fs::write(folder.join("copyright.txt"), copyright).unwrap();
    let images = folder.join("images");
    write_png(&images.join("map.png"), 20, 10);
    write_png(&images.join("other.png"), 10, 10);
    write_png(&images.join("plain.png"), 10, 10);
    write_jpeg(&images.join("nested/photo.jpg"), 12, 12);
    let manifest = manifest_path(&directory);
    content_images_save_layout(
        &book_path,
        "images/map.png",
        &settings(Some("Map"), Some("60%"), None, true),
    )
    .unwrap();
    content_images_save_layout(
        &book_path,
        "images/other.png",
        &settings(Some("Other"), None, None, false),
    )
    .unwrap();
    content_images_save_layout(
        &book_path,
        "images/nested/photo.jpg",
        &settings(None, Some("40%"), None, false),
    )
    .unwrap();

    let state = content_images_delete(&book_path, "images/map.png").unwrap();
    assert!(
        state
            .images
            .iter()
            .all(|row| row.relative_path != "images/map.png")
    );
    assert!(!images.join("map.png").exists());
    let disk = fs::read_to_string(&manifest).unwrap();
    assert!(!disk.contains("images/map.png"));
    assert!(disk.contains("images/other.png"));
    assert!(disk.contains("images/nested/photo.jpg"));

    let state = content_images_delete(&book_path, "images/nested/photo.jpg").unwrap();
    assert!(
        state
            .images
            .iter()
            .all(|row| row.relative_path != "images/nested/photo.jpg")
    );
    assert!(!images.join("nested/photo.jpg").exists());
    assert!(images.join("nested").is_dir());
    let disk = fs::read_to_string(&manifest).unwrap();
    assert!(!disk.contains("images/nested/photo.jpg"));
    assert!(disk.contains("images/other.png"));

    let before_plain = fs::read_to_string(&manifest).unwrap();
    let state = content_images_delete(&book_path, "images/plain.png").unwrap();
    assert!(
        state
            .images
            .iter()
            .all(|row| row.relative_path != "images/plain.png")
    );
    assert_eq!(
        fs::read_to_string(&manifest).unwrap(),
        before_plain,
        "deleting an unconfigured image leaves an existing manifest unchanged"
    );

    for relative in ["images/missing.png", "images/../book.md", "images/nested"] {
        let error = content_images_delete(&book_path, relative).unwrap_err();
        assert!(!error.is_empty());
        assert_eq!(fs::read_to_string(&manifest).unwrap(), before_plain);
        assert!(images.join("other.png").is_file());
        assert!(images.join("nested").is_dir());
    }

    content_images_delete(&book_path, "images/other.png").unwrap();
    assert!(
        !manifest.exists(),
        "deleting the last configured image removes the manifest"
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

#[test]
fn non_regular_manifest_is_reported_and_never_replaced_or_bypassed() {
    let directory = TempDir::new().unwrap();
    let folder = directory.path();
    let manuscript = "![Map](images/map.png)\n";
    let book_path = book(&directory, manuscript);
    let images = folder.join("images");
    write_png(&images.join("map.png"), 20, 10);
    let manifest = manifest_path(&directory);
    let sources = TempDir::new().unwrap();
    let replacement = sources.path().join("replacement.png");
    write_png(&replacement, 12, 12);
    let new_source = sources.path().join("new.png");
    write_png(&new_source, 14, 14);
    let overwrite_source = sources.path().join("map.png");
    write_png(&overwrite_source, 16, 16);

    fs::create_dir(&manifest).unwrap();
    let before = snapshot(folder);
    let mut results = vec![
        content_images_state(&book_path).map(|_| ()),
        content_images_save_layout(
            &book_path,
            "images/map.png",
            &settings(Some("Map"), None, None, false),
        )
        .map(|_| ()),
        content_images_replace(&book_path, "images/map.png", &source_path(&replacement))
            .map(|_| ()),
        content_images_rename(&book_path, "images/map.png", "atlas.png").map(|_| ()),
        content_images_delete(&book_path, "images/map.png").map(|_| ()),
        content_images_import(&book_path, &[source_path(&new_source)], &[]).map(|_| ()),
        content_images_import(
            &book_path,
            &[source_path(&overwrite_source)],
            &[ContentImageImportDecision {
                source_path: source_path(&overwrite_source),
                decision: ContentImageImportDecisionKind::Overwrite,
            }],
        )
        .map(|_| ()),
    ];
    for result in results.drain(..) {
        let error = result.unwrap_err();
        assert!(error.contains("not a regular file"), "{error}");
        assert_eq!(snapshot(folder), before);
    }

    fs::remove_dir(&manifest).unwrap();

    #[cfg(unix)]
    {
        let outside = folder.join("outside-manifest.yaml");
        let outside_text = "version: 1\nimages:\n  images/map.png:\n    description: Outside\n";
        fs::write(&outside, outside_text).unwrap();
        std::os::unix::fs::symlink(&outside, &manifest).unwrap();
        let before = snapshot(folder);
        let mut results = vec![
            content_images_state(&book_path).map(|_| ()),
            content_images_save_layout(
                &book_path,
                "images/map.png",
                &settings(Some("Map"), None, None, false),
            )
            .map(|_| ()),
            content_images_replace(&book_path, "images/map.png", &source_path(&replacement))
                .map(|_| ()),
            content_images_rename(&book_path, "images/map.png", "atlas.png").map(|_| ()),
            content_images_delete(&book_path, "images/map.png").map(|_| ()),
            content_images_import(&book_path, &[source_path(&new_source)], &[]).map(|_| ()),
            content_images_import(
                &book_path,
                &[source_path(&overwrite_source)],
                &[ContentImageImportDecision {
                    source_path: source_path(&overwrite_source),
                    decision: ContentImageImportDecisionKind::Overwrite,
                }],
            )
            .map(|_| ()),
        ];
        for result in results.drain(..) {
            let error = result.unwrap_err();
            assert!(error.contains("not a regular file"), "{error}");
            assert_eq!(snapshot(folder), before);
        }
        assert_eq!(fs::read_to_string(&outside).unwrap(), outside_text);
        assert!(
            fs::symlink_metadata(&manifest)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        fs::remove_file(&manifest).unwrap();
        fs::remove_file(&outside).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn rename_and_delete_restore_file_and_manifest_when_writable_steps_fail() {
    use std::os::unix::fs::PermissionsExt;

    // Rename rollback when saving the moved manifest key fails.
    {
        let directory = TempDir::new().unwrap();
        let folder = directory.path();
        let manuscript = "![Map](images/map.png)\n";
        let book_path = book(&directory, manuscript);
        let images = folder.join("images");
        write_png(&images.join("map.png"), 20, 10);
        let manifest = manifest_path(&directory);
        content_images_save_layout(
            &book_path,
            "images/map.png",
            &settings(Some("Map"), Some("60%"), None, true),
        )
        .unwrap();
        let manifest_before = fs::read_to_string(&manifest).unwrap();
        let original = fs::metadata(folder).unwrap().permissions();
        fs::set_permissions(folder, fs::Permissions::from_mode(0o555)).unwrap();
        let blocked = fs::write(folder.join(".write-probe"), b"probe").is_err();
        if blocked {
            let error =
                content_images_rename(&book_path, "images/map.png", "atlas.png").unwrap_err();
            assert!(!error.is_empty());
            assert!(
                images.join("map.png").is_file(),
                "rename must roll back the file"
            );
            assert!(!images.join("atlas.png").exists());
            assert_eq!(
                fs::read_to_string(&manifest).unwrap(),
                manifest_before,
                "failed manifest save leaves the manifest intact"
            );
        } else {
            let _ = fs::remove_file(folder.join(".write-probe"));
        }
        fs::set_permissions(folder, original).unwrap();
        let state = content_images_state(&book_path).unwrap();
        assert_eq!(
            row(&state, "images/map.png").layout,
            settings(Some("Map"), Some("60%"), None, true)
        );
    }

    // Delete restores the manifest when removing the image file fails.
    {
        let directory = TempDir::new().unwrap();
        let folder = directory.path();
        let manuscript = "![Map](images/map.png)\n";
        let book_path = book(&directory, manuscript);
        let images = folder.join("images");
        write_png(&images.join("map.png"), 20, 10);
        let manifest = manifest_path(&directory);
        content_images_save_layout(
            &book_path,
            "images/map.png",
            &settings(Some("Map"), Some("60%"), None, true),
        )
        .unwrap();
        let manifest_before = fs::read_to_string(&manifest).unwrap();
        let original = fs::metadata(&images).unwrap().permissions();
        fs::set_permissions(&images, fs::Permissions::from_mode(0o555)).unwrap();
        let blocked = fs::write(images.join(".write-probe"), b"probe").is_err();
        if blocked {
            let error = content_images_delete(&book_path, "images/map.png").unwrap_err();
            assert!(!error.is_empty());
            assert!(images.join("map.png").is_file());
            assert_eq!(
                fs::read_to_string(&manifest).unwrap(),
                manifest_before,
                "failed delete restores the previous manifest"
            );
        } else {
            let _ = fs::remove_file(images.join(".write-probe"));
        }
        fs::set_permissions(&images, original).unwrap();
        let state = content_images_state(&book_path).unwrap();
        assert_eq!(
            row(&state, "images/map.png").layout,
            settings(Some("Map"), Some("60%"), None, true)
        );
    }
}
