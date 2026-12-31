//! Independent acceptance for content-image compression and in-place optimization
//! over real temporary book folders.
//!
//! Exercises policy-driven imports (opaque PNG to JPEG, alpha PNG kept, final-name
//! conflicts), replace extension migration with manifest/manuscript/satellite rewrites,
//! optimize-all conversion totals/idempotence with unsupported formats untouched, and
//! collision rejection before any write.

use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage, Rgba, RgbaImage};
use iriebook_ui_common::ContentImageLayoutSettings;
use iriebook_ui_common::content_images::{
    ContentImageImportDecision, ContentImageImportDecisionKind, ContentImageImportOutcome,
    ContentImageRow, ContentImagesState, content_images_import, content_images_optimize,
    content_images_replace, content_images_save_layout, content_images_state,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn noisy_rgb_image(width: u32, height: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| {
        let seed = x.wrapping_mul(73856093) ^ y.wrapping_mul(19349663);
        Rgb([
            ((seed >> 3) & 0xff) as u8,
            ((seed >> 11) & 0xff) as u8,
            ((seed >> 19) & 0xff) as u8,
        ])
    })
}

fn write_noisy_png(path: &Path, width: u32, height: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    noisy_rgb_image(width, height).save(path).unwrap();
}

fn write_noisy_jpeg(path: &Path, width: u32, height: u32, quality: u8) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, quality)
        .encode_image(&noisy_rgb_image(width, height))
        .unwrap();
    fs::write(path, bytes).unwrap();
}

fn write_alpha_png(path: &Path, width: u32, height: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    RgbaImage::from_fn(width, height, |x, y| {
        Rgba([
            (x * 5) as u8,
            (y * 7) as u8,
            120,
            if x < 4 { 0 } else { 255 },
        ])
    })
    .save(path)
    .unwrap();
}

fn book(directory: &TempDir, manuscript: &str) -> PathBuf {
    let book = directory.path().join("book.md");
    fs::write(&book, manuscript).unwrap();
    book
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

fn row<'a>(state: &'a ContentImagesState, relative: &str) -> &'a ContentImageRow {
    state
        .images
        .iter()
        .find(|row| row.relative_path == relative)
        .unwrap_or_else(|| panic!("missing catalog row {relative}"))
}

fn visible_entries(directory: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    names
}

fn snapshot_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, directory: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(relative, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn assert_no_hidden_or_temp_files(images: &Path) {
    for relative in snapshot_tree(images).keys() {
        let name = relative.rsplit('/').next().unwrap();
        assert!(
            !name.starts_with('.') && !name.ends_with(".tmp"),
            "unexpected hidden or temporary file {relative}"
        );
    }
}

#[test]
fn import_optimizes_opaque_png_keeps_alpha_and_rejects_final_name_conflicts() {
    let directory = TempDir::new().unwrap();
    let manuscript = "# Synthetic\n\n![Plate](images/plate.png)\n\n![Sticker](images/sticker.png)\n\n![Photo](images/Photo.JPEG)\n";
    let book_path = book(&directory, manuscript);
    let sources = TempDir::new().unwrap();
    let plate_source = sources.path().join("plate.png");
    write_noisy_png(&plate_source, 96, 72);
    let plate_source_bytes = fs::read(&plate_source).unwrap();
    let alpha_source = sources.path().join("sticker.png");
    write_alpha_png(&alpha_source, 32, 32);
    let alpha_bytes = fs::read(&alpha_source).unwrap();
    let photo_source = sources.path().join("Photo.JPEG");
    write_noisy_jpeg(&photo_source, 40, 30, 75);
    let photo_bytes = fs::read(&photo_source).unwrap();

    let outcome = content_images_import(
        &book_path,
        &[
            source_path(&plate_source),
            source_path(&alpha_source),
            source_path(&photo_source),
        ],
        &[],
    )
    .unwrap();
    let (state, imported, overwritten, skipped) = completed(outcome);
    assert_eq!((imported, overwritten, skipped), (3, 0, 0));
    assert_eq!(
        state
            .images
            .iter()
            .map(|row| row.relative_path.as_str())
            .collect::<Vec<_>>(),
        [
            "images/Photo.JPEG",
            "images/plate.jpg",
            "images/sticker.png"
        ]
    );

    let images = directory.path().join("images");
    let plate_bytes = fs::read(images.join("plate.jpg")).unwrap();
    assert!(
        plate_bytes.len() < plate_source_bytes.len(),
        "opaque PNG must convert to smaller JPEG"
    );
    assert_eq!(
        image::guess_format(&plate_bytes).unwrap(),
        image::ImageFormat::Jpeg
    );
    let decoded_plate = image::load_from_memory(&plate_bytes).unwrap();
    assert_eq!((decoded_plate.width(), decoded_plate.height()), (96, 72));
    assert!(!images.join("plate.png").exists());
    let plate = row(&state, "images/plate.jpg");
    assert!(
        !plate.used,
        "import never rewrites the manuscript, so the old .png reference is not moved"
    );
    assert_eq!((plate.width_px, plate.height_px), (96, 72));
    assert_eq!(plate.byte_size as usize, plate_bytes.len());
    assert_eq!(
        fs::read(&plate_source).unwrap(),
        plate_source_bytes,
        "import leaves the source file untouched"
    );

    assert_eq!(fs::read(images.join("sticker.png")).unwrap(), alpha_bytes);
    let sticker = row(&state, "images/sticker.png");
    assert!(sticker.used);
    assert_eq!((sticker.width_px, sticker.height_px), (32, 32));
    assert_eq!(
        fs::read(images.join("Photo.JPEG")).unwrap(),
        photo_bytes,
        "a JPEG that would not shrink by a quarter keeps bytes and uppercase extension style"
    );
    let photo = row(&state, "images/Photo.JPEG");
    assert!(photo.used);
    assert_eq!((photo.width_px, photo.height_px), (40, 30));
    assert_eq!(
        fs::read_to_string(&book_path).unwrap(),
        manuscript,
        "Add images must not edit manuscript or satellite references"
    );
    assert_eq!(
        visible_entries(&images),
        ["Photo.JPEG", "plate.jpg", "sticker.png"]
    );
    assert_no_hidden_or_temp_files(&images);

    // Conflict detection names the final stored path, not the source PNG name.
    let outcome = content_images_import(&book_path, &[source_path(&plate_source)], &[]).unwrap();
    let ContentImageImportOutcome::NeedsDecisions { conflicts } = outcome else {
        panic!("optimized destination already exists and must request a decision");
    };
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].source_path, source_path(&plate_source));
    assert_eq!(conflicts[0].file_name, "plate.jpg");
    assert_eq!(conflicts[0].relative_path, "images/plate.jpg");

    let outcome = content_images_import(
        &book_path,
        &[source_path(&plate_source)],
        &[ContentImageImportDecision {
            source_path: source_path(&plate_source),
            decision: ContentImageImportDecisionKind::Skip,
        }],
    )
    .unwrap();
    let (_, imported, overwritten, skipped) = completed(outcome);
    assert_eq!((imported, overwritten, skipped), (0, 0, 1));
    assert_eq!(fs::read(images.join("plate.jpg")).unwrap(), plate_bytes);

    let updated = TempDir::new().unwrap();
    let updated_source = updated.path().join("plate.png");
    write_noisy_png(&updated_source, 80, 60);
    let updated_source_bytes = fs::read(&updated_source).unwrap();
    let outcome = content_images_import(&book_path, &[source_path(&updated_source)], &[]).unwrap();
    assert!(matches!(
        outcome,
        ContentImageImportOutcome::NeedsDecisions { .. }
    ));
    let outcome = content_images_import(
        &book_path,
        &[source_path(&updated_source)],
        &[ContentImageImportDecision {
            source_path: source_path(&updated_source),
            decision: ContentImageImportDecisionKind::Overwrite,
        }],
    )
    .unwrap();
    let (state, imported, overwritten, skipped) = completed(outcome);
    assert_eq!((imported, overwritten, skipped), (0, 1, 0));
    let overwritten_plate = fs::read(images.join("plate.jpg")).unwrap();
    assert!(overwritten_plate.len() < updated_source_bytes.len());
    assert_eq!(
        image::guess_format(&overwritten_plate).unwrap(),
        image::ImageFormat::Jpeg
    );
    let decoded = image::load_from_memory(&overwritten_plate).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (80, 60));
    assert_eq!(
        (
            row(&state, "images/plate.jpg").width_px,
            row(&state, "images/plate.jpg").height_px
        ),
        (80, 60)
    );

    // Two different source names that optimize to the same final filename are rejected
    // before any write.
    let before_duplicate = snapshot_tree(directory.path());
    let conflict_sources = TempDir::new().unwrap();
    let png_source = conflict_sources.path().join("cover.png");
    let jpeg_source = conflict_sources.path().join("cover.jpg");
    write_noisy_png(&png_source, 72, 54);
    write_noisy_jpeg(&jpeg_source, 72, 54, 100);
    let error = content_images_import(
        &book_path,
        &[source_path(&png_source), source_path(&jpeg_source)],
        &[],
    )
    .unwrap_err();
    assert!(
        error.contains("same file name") && error.contains("cover.jpg"),
        "{error}"
    );
    assert_eq!(snapshot_tree(directory.path()), before_duplicate);
    assert!(!images.join("cover.jpg").exists());

    let broken_source = conflict_sources.path().join("broken.png");
    fs::write(&broken_source, b"not an image").unwrap();
    let error = content_images_import(&book_path, &[source_path(&broken_source)], &[]).unwrap_err();
    assert!(
        error.contains("broken.png") && error.contains("Cannot optimize content image"),
        "{error}"
    );
    assert_eq!(snapshot_tree(directory.path()), before_duplicate);
}

#[test]
fn replace_migrates_extension_and_updates_manifest_manuscript_and_satellites() {
    let directory = TempDir::new().unwrap();
    let manuscript = "# Book\r\n\r\n[IMAGE: images/map.png | The old city]{width=60%}\r\n\r\n![Map](images/map.png \"Title\")\r\n\r\n```md\r\n![Fenced](images/map.png)\r\n```\r\n";
    let book_path = book(&directory, manuscript);
    let blurb_path = directory.path().join("blurb.md");
    fs::write(&blurb_path, "![Blurb](<images/map.png>)\r\n").unwrap();
    let copyright_path = directory.path().join("copyright.txt");
    fs::write(&copyright_path, "[IMAGE: images/map.png]\r\n").unwrap();
    let images = directory.path().join("images");
    write_noisy_png(&images.join("map.png"), 48, 36);
    let layout = settings(Some("The old city"), Some("60%"), Some("2in"), true);
    content_images_save_layout(&book_path, "images/map.png", &layout).unwrap();

    let sources = TempDir::new().unwrap();
    let replacement = sources.path().join("new-map.png");
    write_noisy_png(&replacement, 96, 72);
    let replacement_bytes = fs::read(&replacement).unwrap();
    let state =
        content_images_replace(&book_path, "images/map.png", &source_path(&replacement)).unwrap();

    assert_eq!(
        state
            .images
            .iter()
            .map(|row| row.relative_path.as_str())
            .collect::<Vec<_>>(),
        ["images/map.jpg"]
    );
    let map = row(&state, "images/map.jpg");
    assert!(map.used);
    assert_eq!((map.width_px, map.height_px), (96, 72));
    assert_eq!(map.layout, layout);
    assert_eq!(
        map.syntax,
        "[IMAGE: images/map.jpg | The old city]{width=60% height=2in .page-break .full-page}"
    );
    assert!(!images.join("map.png").exists());
    let stored = fs::read(images.join("map.jpg")).unwrap();
    assert_eq!(
        image::guess_format(&stored).unwrap(),
        image::ImageFormat::Jpeg
    );
    assert!(stored.len() < replacement_bytes.len());
    let decoded = image::load_from_memory(&stored).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (96, 72));
    assert_eq!(
        fs::read_to_string(&book_path).unwrap(),
        "# Book\r\n\r\n[IMAGE: images/map.jpg | The old city]{width=60%}\r\n\r\n![Map](images/map.jpg \"Title\")\r\n\r\n```md\r\n![Fenced](images/map.png)\r\n```\r\n"
    );
    assert_eq!(
        fs::read_to_string(&blurb_path).unwrap(),
        "![Blurb](<images/map.jpg>)\r\n"
    );
    assert_eq!(
        fs::read_to_string(&copyright_path).unwrap(),
        "[IMAGE: images/map.jpg]\r\n"
    );
    let manifest = fs::read_to_string(directory.path().join("content-images.yaml")).unwrap();
    assert!(manifest.contains("images/map.jpg:"));
    assert!(!manifest.contains("images/map.png:"));
    assert_eq!(visible_entries(&images), ["map.jpg"]);
    assert_no_hidden_or_temp_files(&images);
}

#[test]
fn replace_rejects_extension_and_manifest_collisions_without_writes() {
    let directory = TempDir::new().unwrap();
    let manuscript = "![Map](images/map.png)\n";
    let book_path = book(&directory, manuscript);
    let images = directory.path().join("images");
    write_noisy_png(&images.join("map.png"), 48, 36);
    write_noisy_jpeg(&images.join("map.jpg"), 20, 20, 75);
    let sources = TempDir::new().unwrap();
    let replacement = sources.path().join("replacement.png");
    write_noisy_png(&replacement, 96, 72);
    let before = snapshot_tree(directory.path());

    let error = content_images_replace(&book_path, "images/map.png", &source_path(&replacement))
        .unwrap_err();
    assert!(error.contains("already exists"), "{error}");
    assert!(
        error.contains("map.jpg"),
        "collision error should name the target path: {error}"
    );
    assert_eq!(snapshot_tree(directory.path()), before);

    let manifest_directory = TempDir::new().unwrap();
    let manifest_manuscript = "![Map](images/map.png)\n";
    let manifest_book = book(&manifest_directory, manifest_manuscript);
    let manifest_images = manifest_directory.path().join("images");
    write_noisy_png(&manifest_images.join("map.png"), 48, 36);
    write_noisy_jpeg(&manifest_images.join("map.jpg"), 12, 12, 75);
    content_images_save_layout(
        &manifest_book,
        "images/map.jpg",
        &settings(Some("Existing target"), None, None, false),
    )
    .unwrap();
    fs::remove_file(manifest_images.join("map.jpg")).unwrap();
    let before = snapshot_tree(manifest_directory.path());
    let error =
        content_images_replace(&manifest_book, "images/map.png", &source_path(&replacement))
            .unwrap_err();
    assert!(
        error.contains("layout") && error.contains("images/map.jpg"),
        "{error}"
    );
    assert_eq!(snapshot_tree(manifest_directory.path()), before);
    assert_eq!(
        fs::read_to_string(&manifest_book).unwrap(),
        manifest_manuscript
    );
}

#[test]
fn optimize_all_converts_rewrites_references_reports_totals_and_is_idempotent() {
    let directory = TempDir::new().unwrap();
    let images = directory.path().join("images");
    let manuscript = "# Book\r\n\r\n[IMAGE: images/map.png | The old city]{width=60%}\r\n\r\n![Chart](images/chart.png \"Chart\")\r\n\r\n![Sketch](<images/nested/sketch.png>)\r\n\r\n![Alpha](images/alpha.png)\r\n\r\n![Large](images/large.jpg)\r\n\r\n![Vector](images/vector.svg)\r\n";
    let book_path = book(&directory, manuscript);
    let blurb_path = directory.path().join("blurb.md");
    fs::write(&blurb_path, "[IMAGE: images/map.png | Map]\r\n").unwrap();
    let copyright_path = directory.path().join("copyright.txt");
    fs::write(&copyright_path, "![C](images/chart.png)\r\n").unwrap();

    write_noisy_png(&images.join("map.png"), 96, 72);
    write_noisy_png(&images.join("chart.png"), 80, 60);
    write_noisy_png(&images.join("nested/sketch.png"), 70, 50);
    write_alpha_png(&images.join("alpha.png"), 32, 32);
    write_noisy_jpeg(&images.join("large.jpg"), 160, 120, 100);
    write_noisy_jpeg(&images.join("small.jpg"), 40, 30, 75);
    fs::write(images.join("vector.svg"), "<svg/>").unwrap();
    let before_sizes: BTreeMap<String, usize> = BTreeMap::from([
        (
            "map.png".to_string(),
            fs::metadata(images.join("map.png")).unwrap().len() as usize,
        ),
        (
            "chart.png".to_string(),
            fs::metadata(images.join("chart.png")).unwrap().len() as usize,
        ),
        (
            "nested/sketch.png".to_string(),
            fs::metadata(images.join("nested/sketch.png"))
                .unwrap()
                .len() as usize,
        ),
        (
            "large.jpg".to_string(),
            fs::metadata(images.join("large.jpg")).unwrap().len() as usize,
        ),
    ]);
    let alpha_bytes = fs::read(images.join("alpha.png")).unwrap();
    let small_bytes = fs::read(images.join("small.jpg")).unwrap();
    let svg_bytes = fs::read(images.join("vector.svg")).unwrap();
    let map_layout = settings(Some("Map"), Some("60%"), Some("2in"), true);
    content_images_save_layout(&book_path, "images/map.png", &map_layout).unwrap();
    let before_state = content_images_state(&book_path).unwrap();
    let expected_before: u64 = before_state
        .images
        .iter()
        .map(|row| row.byte_size as u64)
        .sum();

    let outcome = content_images_optimize(&book_path).unwrap();

    assert_eq!(outcome.optimized, 4);
    assert_eq!(outcome.bytes_before as u64, expected_before);
    let actual_after: u64 = outcome
        .state
        .images
        .iter()
        .map(|row| row.byte_size as u64)
        .sum();
    assert_eq!(outcome.bytes_after as u64, actual_after);
    assert!(outcome.bytes_before > outcome.bytes_after);
    assert_eq!(
        outcome
            .state
            .images
            .iter()
            .map(|row| row.relative_path.as_str())
            .collect::<Vec<_>>(),
        [
            "images/alpha.png",
            "images/chart.jpg",
            "images/large.jpg",
            "images/map.jpg",
            "images/nested/sketch.jpg",
            "images/small.jpg",
            "images/vector.svg",
        ]
    );
    for old in ["map.png", "chart.png", "nested/sketch.png"] {
        assert!(!images.join(old).exists(), "{old} must be removed");
    }
    for (new, expected_dimensions, before_key) in [
        ("map.jpg", (96, 72), "map.png"),
        ("chart.jpg", (80, 60), "chart.png"),
        ("nested/sketch.jpg", (70, 50), "nested/sketch.png"),
    ] {
        let bytes = fs::read(images.join(new)).unwrap();
        assert_eq!(
            image::guess_format(&bytes).unwrap(),
            image::ImageFormat::Jpeg,
            "{new}"
        );
        assert!(bytes.len() < before_sizes[before_key], "{new}");
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert_eq!(
            (decoded.width(), decoded.height()),
            expected_dimensions,
            "{new}"
        );
    }
    let large_after = fs::read(images.join("large.jpg")).unwrap();
    assert!(large_after.len() < before_sizes["large.jpg"]);
    assert_eq!(
        image::guess_format(&large_after).unwrap(),
        image::ImageFormat::Jpeg
    );
    let large = image::load_from_memory(&large_after).unwrap();
    assert_eq!((large.width(), large.height()), (160, 120));
    assert_eq!(fs::read(images.join("alpha.png")).unwrap(), alpha_bytes);
    assert_eq!(fs::read(images.join("small.jpg")).unwrap(), small_bytes);
    assert_eq!(fs::read(images.join("vector.svg")).unwrap(), svg_bytes);

    assert_eq!(
        fs::read_to_string(&book_path).unwrap(),
        "# Book\r\n\r\n[IMAGE: images/map.jpg | The old city]{width=60%}\r\n\r\n![Chart](images/chart.jpg \"Chart\")\r\n\r\n![Sketch](<images/nested/sketch.jpg>)\r\n\r\n![Alpha](images/alpha.png)\r\n\r\n![Large](images/large.jpg)\r\n\r\n![Vector](images/vector.svg)\r\n"
    );
    assert_eq!(
        fs::read_to_string(&blurb_path).unwrap(),
        "[IMAGE: images/map.jpg | Map]\r\n"
    );
    assert_eq!(
        fs::read_to_string(&copyright_path).unwrap(),
        "![C](images/chart.jpg)\r\n"
    );
    let manifest = fs::read_to_string(directory.path().join("content-images.yaml")).unwrap();
    assert!(manifest.contains("images/map.jpg:"));
    assert!(!manifest.contains("images/map.png:"));
    let map = row(&outcome.state, "images/map.jpg");
    assert!(map.used);
    assert_eq!(map.layout, map_layout);
    assert_eq!(
        map.syntax,
        "[IMAGE: images/map.jpg | Map]{width=60% height=2in .page-break .full-page}"
    );
    assert_no_hidden_or_temp_files(&images);

    let snapshot_after = snapshot_tree(directory.path());
    let rerun = content_images_optimize(&book_path).unwrap();
    assert_eq!(rerun.optimized, 0);
    assert_eq!(rerun.bytes_before, outcome.bytes_after);
    assert_eq!(rerun.bytes_after, outcome.bytes_after);
    assert_eq!(rerun.state, outcome.state);
    assert_eq!(snapshot_tree(directory.path()), snapshot_after);
}

#[test]
fn optimize_all_rejects_image_and_manifest_collisions_before_any_write() {
    let directory = TempDir::new().unwrap();
    let manuscript = "![Plate](images/plate.png)\n![Other](images/other.png)\n";
    let book_path = book(&directory, manuscript);
    let images = directory.path().join("images");
    write_noisy_png(&images.join("plate.png"), 96, 72);
    write_noisy_png(&images.join("other.png"), 80, 60);
    write_noisy_jpeg(&images.join("plate.jpg"), 20, 20, 75);
    fs::write(
        directory.path().join("blurb.md"),
        "[IMAGE: images/plate.png]\n",
    )
    .unwrap();
    content_images_save_layout(
        &book_path,
        "images/plate.png",
        &settings(Some("Plate"), None, None, false),
    )
    .unwrap();
    let before = snapshot_tree(directory.path());

    let error = content_images_optimize(&book_path).unwrap_err();
    assert!(
        error.contains("already exists") && error.contains("images/plate.jpg"),
        "{error}"
    );
    assert_eq!(snapshot_tree(directory.path()), before);

    let manifest_directory = TempDir::new().unwrap();
    let manifest_manuscript = "![Map](images/map.png)\n";
    let manifest_book = book(&manifest_directory, manifest_manuscript);
    let manifest_images = manifest_directory.path().join("images");
    write_noisy_png(&manifest_images.join("map.png"), 96, 72);
    write_noisy_jpeg(&manifest_images.join("map.jpg"), 10, 10, 75);
    content_images_save_layout(
        &manifest_book,
        "images/map.jpg",
        &settings(Some("Existing target"), None, None, false),
    )
    .unwrap();
    fs::remove_file(manifest_images.join("map.jpg")).unwrap();
    let before_manifest = snapshot_tree(manifest_directory.path());

    let error = content_images_optimize(&manifest_book).unwrap_err();
    assert!(
        error.contains("layout manifest") && error.contains("images/map.jpg"),
        "{error}"
    );
    assert_eq!(snapshot_tree(manifest_directory.path()), before_manifest);
    assert_eq!(
        fs::read_to_string(&manifest_book).unwrap(),
        manifest_manuscript
    );
}
