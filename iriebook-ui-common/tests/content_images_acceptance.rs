//! Independent acceptance for the read-only content-image catalog.
//!
//! Drives `content_images_state` over real temporary book folders: recursive
//! inventory facts and ordering, usage from the active manuscript and known
//! satellites (`blurb.md`, `copyright.txt`), Markdown/Google Docs reference
//! forms, ignored code and non-local targets, missing/error states, and the
//! guarantee that inspection never writes to the book folder.

use image::{Rgb, RgbImage};
use iriebook_ui_common::content_images::{ContentImagesState, content_images_state};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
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

fn row<'a>(
    state: &'a ContentImagesState,
    relative: &str,
) -> &'a iriebook_ui_common::content_images::ContentImageRow {
    state
        .images
        .iter()
        .find(|row| row.relative_path == relative)
        .unwrap_or_else(|| panic!("missing catalog row {relative}"))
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

#[test]
fn real_book_catalog_reports_sorted_files_usage_and_facts_without_writing() {
    let directory = TempDir::new().unwrap();
    let folder = directory.path();
    let book = folder.join("book.md");
    let images = folder.join("images");
    fs::write(
        &book,
        "# Synthetic Book\n\n\
         ![Map](images/map.png)\n\
         ![Chart][chart]\n\
         ![City](<images/old city.png>)\n\
         ![Spaced](images/percent%20space.png)\n\
         [IMAGE: images/escaped.png \\| Escaped]\n\
         \\[IMAGE: images/docs.png \\| Docs\\]\\{width=60%\\}\n\
         ![Missing](images/missing.png)\n\n\
         [chart]: images/chart.png\n\n\
         ```markdown\n\
         ![Fenced](images/fenced.png)\n\
         ```\n\n\
         `![Inline](images/inline.png)`\n\n\
         ![Remote](https://example.com/images/remote.png)\n\
         ![Data](data:image/png;base64,AAAA)\n\
         ![Escape](../images/escape.png)\n",
    )
    .unwrap();
    fs::write(
        folder.join("blurb.md"),
        "![Photo](<images/nested/photo.jpg>)\n[IMAGE: images/blurb-only.png]",
    )
    .unwrap();
    fs::write(
        folder.join("copyright.txt"),
        "[IMAGE: images/copyright-only.png]",
    )
    .unwrap();
    fs::write(
        folder.join("notes.md"),
        "![Unclaimed](images/unclaimed.png)",
    )
    .unwrap();

    write_png(&images.join("map.png"), 64, 32);
    write_png(&images.join("chart.png"), 30, 20);
    write_png(&images.join("old city.png"), 16, 16);
    write_png(&images.join("percent space.png"), 18, 18);
    write_png(&images.join("escaped.png"), 12, 12);
    write_png(&images.join("docs.png"), 14, 14);
    write_png(&images.join("fenced.png"), 10, 10);
    write_png(&images.join("inline.png"), 10, 10);
    write_png(&images.join("remote.png"), 10, 10);
    write_png(&images.join("data.png"), 10, 10);
    write_png(&images.join("escape.png"), 10, 10);
    write_png(&images.join("unclaimed.png"), 10, 10);
    write_png(&images.join("blurb-only.png"), 20, 10);
    write_png(&images.join("copyright-only.png"), 8, 8);
    write_jpeg(&images.join("nested/photo.jpg"), 22, 14);
    fs::write(
        images.join("vector.svg"),
        "<svg xmlns='http://www.w3.org/2000/svg'/>",
    )
    .unwrap();
    fs::write(images.join("notes.txt"), "plain text asset").unwrap();
    fs::write(images.join(".hidden.png"), "hidden").unwrap();
    fs::create_dir_all(images.join(".cache")).unwrap();
    fs::write(images.join(".cache/cached.png"), "hidden folder").unwrap();

    let before = snapshot(folder);
    let state = content_images_state(&book).unwrap();
    let paths: Vec<_> = state
        .images
        .iter()
        .map(|row| row.relative_path.as_str())
        .collect();
    assert_eq!(
        paths,
        [
            "images/blurb-only.png",
            "images/chart.png",
            "images/copyright-only.png",
            "images/data.png",
            "images/docs.png",
            "images/escape.png",
            "images/escaped.png",
            "images/fenced.png",
            "images/inline.png",
            "images/map.png",
            "images/nested/photo.jpg",
            "images/notes.txt",
            "images/old city.png",
            "images/percent space.png",
            "images/remote.png",
            "images/unclaimed.png",
            "images/vector.svg",
        ],
        "the catalog lists every regular non-hidden file recursively in path order"
    );
    for relative in [
        "images/map.png",
        "images/chart.png",
        "images/old city.png",
        "images/percent space.png",
        "images/escaped.png",
        "images/docs.png",
        "images/blurb-only.png",
        "images/nested/photo.jpg",
        "images/copyright-only.png",
    ] {
        assert!(
            row(&state, relative).used,
            "{relative} should be marked used"
        );
    }
    for relative in [
        "images/fenced.png",
        "images/inline.png",
        "images/remote.png",
        "images/data.png",
        "images/escape.png",
        "images/unclaimed.png",
        "images/vector.svg",
        "images/notes.txt",
    ] {
        assert!(
            !row(&state, relative).used,
            "{relative} must not be marked used (code/non-local/unknown satellite)"
        );
    }
    for image in &state.images {
        assert_eq!(
            image.syntax,
            format!("[IMAGE: {}]", image.relative_path),
            "core owns the base directive for {}",
            image.relative_path
        );
        assert_eq!(
            image.path,
            images
                .join(image.relative_path.trim_start_matches("images/"))
                .to_string_lossy(),
            "row path should be the filesystem path under images/"
        );
    }

    let map = row(&state, "images/map.png");
    assert_eq!((map.width_px, map.height_px), (64, 32));
    assert_eq!(
        map.byte_size as u64,
        fs::metadata(images.join("map.png")).unwrap().len()
    );
    assert!(map.revision.parse::<u64>().is_ok() && map.revision != "0");
    let nested = row(&state, "images/nested/photo.jpg");
    assert_eq!((nested.width_px, nested.height_px), (22, 14));
    for unsupported in ["images/vector.svg", "images/notes.txt"] {
        let asset = row(&state, unsupported);
        assert_eq!(
            (asset.width_px, asset.height_px),
            (0, 0),
            "{unsupported} remains listed with unavailable dimensions"
        );
        assert_eq!(
            asset.byte_size as u64,
            fs::metadata(&asset.path).unwrap().len()
        );
    }

    let after = snapshot(folder);
    assert_eq!(
        after, before,
        "catalog inspection must not create, modify, rename, or delete book files"
    );
    assert_eq!(content_images_state(&book).unwrap(), state);
    assert_eq!(snapshot(folder), before);
}

#[test]
fn missing_folders_invalid_paths_and_unreadable_manuscripts_report_the_documented_states() {
    let missing_folder = TempDir::new().unwrap();
    let book = missing_folder.path().join("book.md");
    fs::write(&book, "# Synthetic Book\n\n![Ghost](images/ghost.png)\n").unwrap();
    let state = content_images_state(&book).unwrap();
    assert!(
        state.images.is_empty(),
        "missing images/ is empty and usage does not validate target existence"
    );

    let non_directory = TempDir::new().unwrap();
    let book = non_directory.path().join("book.md");
    fs::write(&book, "# Synthetic Book\n").unwrap();
    fs::write(non_directory.path().join("images"), "not a directory").unwrap();
    let before = snapshot(non_directory.path());
    let error = content_images_state(&book)
        .expect_err("a non-directory images path must be reported as a storage error");
    assert!(error.contains("not a directory"), "{error}");
    assert_eq!(snapshot(non_directory.path()), before);

    let missing_manuscript = TempDir::new().unwrap();
    fs::create_dir_all(missing_manuscript.path().join("images")).unwrap();
    let missing_book = missing_manuscript.path().join("missing.md");
    let error =
        content_images_state(&missing_book).expect_err("an unreadable manuscript must be reported");
    assert!(
        error.contains("missing.md") || error.contains("Failed to read file"),
        "{error}"
    );
}

#[test]
fn bytes_and_revision_are_exposed_as_expected_map_for_frontend_facts() {
    // The composite state carries the exact byte size and a non-empty revision
    // stamp for every row; presentation formats these without re-deriving facts.
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    fs::write(&book, "# Book\n").unwrap();
    let images = directory.path().join("images");
    write_png(&images.join("tiny.png"), 1, 2);
    fs::write(images.join("bytes.txt"), b"12345").unwrap();

    let state = content_images_state(&book).unwrap();
    let facts: BTreeMap<_, _> = state
        .images
        .iter()
        .map(|row| {
            (
                row.relative_path.clone(),
                (
                    row.byte_size,
                    row.revision.clone(),
                    row.width_px,
                    row.height_px,
                ),
            )
        })
        .collect();
    assert_eq!(
        facts.get("images/bytes.txt").unwrap(),
        &(5, facts["images/bytes.txt"].1.clone(), 0, 0)
    );
    assert_eq!(
        (facts["images/tiny.png"].2, facts["images/tiny.png"].3),
        (1, 2)
    );
    assert!(
        facts
            .values()
            .all(|(_, revision, _, _)| !revision.is_empty())
    );
}
