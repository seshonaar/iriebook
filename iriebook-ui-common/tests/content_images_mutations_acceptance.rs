//! Independent acceptance for Content images mutation actions over real
//! temporary book folders.
//!
//! Drives the public `content_images_import`, `content_images_replace`,
//! `content_images_rename`, and `content_images_delete` orchestration seams:
//! policy-driven imports, explicit per-conflict decisions with no writes until
//! resolved, validation/refusal paths, in-place replacement or extension
//! migration with reference rewrites, filesystem-only renames preserving
//! references, and delete removing only the requested regular file.

use image::{Rgb, RgbImage};
use iriebook_ui_common::content_images::{
    ContentImageImportDecision, ContentImageImportDecisionKind, ContentImageImportOutcome,
    ContentImagesState, content_images_delete, content_images_import, content_images_rename,
    content_images_replace, content_images_state,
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

fn png_bytes(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    RgbImage::from_pixel(width, height, Rgb([20, 160, 80]))
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    bytes
}

fn jpeg_bytes(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    RgbImage::from_pixel(width, height, Rgb([180, 60, 140]))
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Jpeg,
        )
        .unwrap();
    bytes
}

fn book(directory: &TempDir, manuscript: &str) -> PathBuf {
    let book = directory.path().join("book.md");
    fs::write(&book, manuscript).unwrap();
    book
}

fn source_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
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

fn visible_entries(directory: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    names
}

#[test]
fn import_keeps_small_png_and_jpeg_bytes_when_compression_would_not_shrink_them() {
    let directory = TempDir::new().unwrap();
    let manuscript = "# Synthetic Book\n\n![Map](images/map.png)\n";
    let book_path = book(&directory, manuscript);
    let sources = TempDir::new().unwrap();
    let map_source = sources.path().join("map.png");
    let mut map_bytes = png_bytes(40, 20);
    map_bytes.extend_from_slice(b"\nIRIEBOOK_BYTE_PROOF_NOT_REENCODED");
    fs::write(&map_source, &map_bytes).unwrap();
    let photo_source = sources.path().join("Photo.JPEG");
    let photo_bytes = jpeg_bytes(26, 18);
    fs::write(&photo_source, &photo_bytes).unwrap();

    let outcome = content_images_import(
        &book_path,
        &[source_path(&map_source), source_path(&photo_source)],
        &[],
    )
    .unwrap();
    let (state, imported, overwritten, skipped) = completed(outcome);
    assert_eq!((imported, overwritten, skipped), (2, 0, 0));
    assert_eq!(
        state
            .images
            .iter()
            .map(|row| row.relative_path.as_str())
            .collect::<Vec<_>>(),
        ["images/Photo.JPEG", "images/map.png"]
    );
    let map = row(&state, "images/map.png");
    assert!(map.used);
    assert_eq!((map.width_px, map.height_px), (40, 20));
    assert_eq!(map.byte_size as usize, map_bytes.len());
    let photo = row(&state, "images/Photo.JPEG");
    assert!(!photo.used);
    assert_eq!((photo.width_px, photo.height_px), (26, 18));
    assert_eq!(photo.byte_size as usize, photo_bytes.len());

    let images = directory.path().join("images");
    assert_eq!(
        fs::read(images.join("map.png")).unwrap(),
        map_bytes,
        "import keeps bytes when JPEG would not be smaller, including trailing bytes"
    );
    assert_eq!(
        fs::read(images.join("Photo.JPEG")).unwrap(),
        photo_bytes,
        "uppercase JPEG extension is accepted and original filename is kept"
    );
    assert_eq!(
        fs::read(&map_source).unwrap(),
        map_bytes,
        "source files are untouched"
    );
    assert_eq!(
        fs::read_to_string(&book_path).unwrap(),
        manuscript,
        "import must not edit the manuscript"
    );
    assert_eq!(visible_entries(&images), ["Photo.JPEG", "map.png"]);
    assert_eq!(
        fs::read_dir(&images)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with('.'))
            .collect::<Vec<_>>(),
        Vec::<String>::new(),
        "no temporary import files remain"
    );
}

#[test]
fn import_conflicts_never_write_until_every_decision_is_explicit() {
    let directory = TempDir::new().unwrap();
    let manuscript = "# Synthetic Book\n\n![Map](images/map.png)\n";
    let book_path = book(&directory, manuscript);
    let images = directory.path().join("images");
    let original_map = png_bytes(10, 10);
    fs::create_dir_all(&images).unwrap();
    fs::write(images.join("map.png"), &original_map).unwrap();
    let original_chart = png_bytes(12, 12);
    fs::write(images.join("chart.png"), &original_chart).unwrap();
    let blurb_path = directory.path().join("blurb.md");
    let blurb = "![Chart](images/chart.png)\n";
    fs::write(&blurb_path, blurb).unwrap();

    let sources = TempDir::new().unwrap();
    let map_source = sources.path().join("map.png");
    let chart_source = sources.path().join("chart.png");
    let photo_source = sources.path().join("photo.png");
    let new_map = png_bytes(40, 20);
    let new_chart = png_bytes(20, 40);
    let new_photo = png_bytes(15, 25);
    fs::write(&map_source, &new_map).unwrap();
    fs::write(&chart_source, &new_chart).unwrap();
    fs::write(&photo_source, &new_photo).unwrap();
    let source_paths = vec![
        source_path(&map_source),
        source_path(&chart_source),
        source_path(&photo_source),
    ];

    let outcome = content_images_import(&book_path, &source_paths, &[]).unwrap();
    let ContentImageImportOutcome::NeedsDecisions { conflicts } = outcome else {
        panic!("conflicting destinations must request decisions");
    };
    assert_eq!(
        conflicts
            .iter()
            .map(|conflict| (
                conflict.source_path.as_str(),
                conflict.file_name.as_str(),
                conflict.relative_path.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            (source_paths[0].as_str(), "map.png", "images/map.png"),
            (source_paths[1].as_str(), "chart.png", "images/chart.png"),
        ]
    );
    assert_eq!(fs::read(images.join("map.png")).unwrap(), original_map);
    assert_eq!(fs::read(images.join("chart.png")).unwrap(), original_chart);
    assert!(!images.join("photo.png").exists());

    let partial = [ContentImageImportDecision {
        source_path: source_paths[0].clone(),
        decision: ContentImageImportDecisionKind::Overwrite,
    }];
    let outcome = content_images_import(&book_path, &source_paths, &partial).unwrap();
    let ContentImageImportOutcome::NeedsDecisions { conflicts } = outcome else {
        panic!("remaining conflict must still request a decision");
    };
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].relative_path, "images/chart.png");
    assert_eq!(
        fs::read(images.join("map.png")).unwrap(),
        original_map,
        "even a resolved conflict is not written while another conflict is unresolved"
    );
    assert!(!images.join("photo.png").exists());

    let decisions = [
        ContentImageImportDecision {
            source_path: source_paths[0].clone(),
            decision: ContentImageImportDecisionKind::Overwrite,
        },
        ContentImageImportDecision {
            source_path: source_paths[1].clone(),
            decision: ContentImageImportDecisionKind::Skip,
        },
    ];
    let outcome = content_images_import(&book_path, &source_paths, &decisions).unwrap();
    let (state, imported, overwritten, skipped) = completed(outcome);
    assert_eq!((imported, overwritten, skipped), (1, 1, 1));
    assert_eq!(fs::read(images.join("map.png")).unwrap(), new_map);
    assert_eq!(fs::read(images.join("chart.png")).unwrap(), original_chart);
    assert_eq!(fs::read(images.join("photo.png")).unwrap(), new_photo);
    assert_eq!(
        (
            row(&state, "images/map.png").width_px,
            row(&state, "images/map.png").height_px
        ),
        (40, 20)
    );
    assert_eq!(
        (
            row(&state, "images/chart.png").width_px,
            row(&state, "images/chart.png").height_px
        ),
        (12, 12)
    );
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(fs::read_to_string(&blurb_path).unwrap(), blurb);
}

#[test]
fn import_validation_refuses_bad_sources_decisions_and_nonregular_destinations_without_writes() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory, "# Synthetic Book\n");
    let images = directory.path().join("images");
    let existing = png_bytes(9, 9);
    fs::create_dir_all(&images).unwrap();
    fs::write(images.join("map.png"), &existing).unwrap();
    let before = visible_entries(&images);

    let sources = TempDir::new().unwrap();
    let gif = sources.path().join("animated.gif");
    fs::write(&gif, b"gif").unwrap();
    let hidden = sources.path().join(".hidden.png");
    write_png(&hidden, 8, 8);
    let missing = sources.path().join("missing.png");
    let first_same = sources.path().join("one/same.png");
    let second_same = sources.path().join("two/same.png");
    write_png(&first_same, 8, 8);
    write_png(&second_same, 9, 9);
    let valid = sources.path().join("valid.png");
    write_png(&valid, 10, 10);
    let conflict_source = sources.path().join("conflict/map.png");
    write_png(&conflict_source, 14, 14);

    let failures: Vec<(&str, Vec<String>, Vec<ContentImageImportDecision>)> = vec![
        (
            "Unsupported image format",
            vec![source_path(&gif)],
            Vec::new(),
        ),
        (
            "Invalid image file name",
            vec![source_path(&hidden)],
            Vec::new(),
        ),
        (
            "Failed to read source image",
            vec![source_path(&missing)],
            Vec::new(),
        ),
        (
            "same file name",
            vec![source_path(&first_same), source_path(&second_same)],
            Vec::new(),
        ),
        (
            "unselected image",
            vec![source_path(&valid)],
            vec![ContentImageImportDecision {
                source_path: source_path(&sources.path().join("other.png")),
                decision: ContentImageImportDecisionKind::Skip,
            }],
        ),
        (
            "only valid for a destination conflict",
            vec![source_path(&valid)],
            vec![ContentImageImportDecision {
                source_path: source_path(&valid),
                decision: ContentImageImportDecisionKind::Skip,
            }],
        ),
        (
            "only valid for a destination conflict",
            vec![source_path(&valid)],
            vec![ContentImageImportDecision {
                source_path: source_path(&valid),
                decision: ContentImageImportDecisionKind::Overwrite,
            }],
        ),
        (
            "only valid for a destination conflict",
            vec![source_path(&conflict_source), source_path(&valid)],
            vec![
                ContentImageImportDecision {
                    source_path: source_path(&conflict_source),
                    decision: ContentImageImportDecisionKind::Skip,
                },
                ContentImageImportDecision {
                    source_path: source_path(&valid),
                    decision: ContentImageImportDecisionKind::Overwrite,
                },
            ],
        ),
        (
            "Duplicate import decision",
            vec![source_path(&conflict_source)],
            vec![
                ContentImageImportDecision {
                    source_path: source_path(&conflict_source),
                    decision: ContentImageImportDecisionKind::Skip,
                },
                ContentImageImportDecision {
                    source_path: source_path(&conflict_source),
                    decision: ContentImageImportDecisionKind::Overwrite,
                },
            ],
        ),
    ];
    for (needle, paths, decisions) in failures {
        let error = content_images_import(&book_path, &paths, &decisions)
            .expect_err("invalid import request must be refused");
        assert!(error.contains(needle), "expected {needle:?} in {error}");
        assert_eq!(visible_entries(&images), before);
        assert_eq!(fs::read(images.join("map.png")).unwrap(), existing);
    }

    // A regular destination is required for overwrite; skipping keeps the
    // non-regular entry untouched.
    fs::create_dir_all(images.join("blocked.png")).unwrap();
    let blocked_source = sources.path().join("blocked.png");
    write_png(&blocked_source, 10, 10);
    let blocked_source = source_path(&blocked_source);
    let outcome = content_images_import(&book_path, &[blocked_source.clone()], &[]).unwrap();
    assert!(matches!(
        outcome,
        ContentImageImportOutcome::NeedsDecisions { .. }
    ));
    let error = content_images_import(
        &book_path,
        &[blocked_source.clone()],
        &[ContentImageImportDecision {
            source_path: blocked_source.clone(),
            decision: ContentImageImportDecisionKind::Overwrite,
        }],
    )
    .unwrap_err();
    assert!(error.contains("not a regular file"), "{error}");
    assert!(images.join("blocked.png").is_dir());
    let outcome = content_images_import(
        &book_path,
        &[blocked_source.clone()],
        &[ContentImageImportDecision {
            source_path: blocked_source.clone(),
            decision: ContentImageImportDecisionKind::Skip,
        }],
    )
    .unwrap();
    let (_, imported, overwritten, skipped) = completed(outcome);
    assert_eq!((imported, overwritten, skipped), (0, 0, 1));
    assert!(images.join("blocked.png").is_dir());

    // Importing the same file that is already at its destination is a safe
    // no-op even when explicitly overwritten.
    let same = source_path(&images.join("map.png"));
    let outcome = content_images_import(&book_path, &[same.clone()], &[]).unwrap();
    assert!(matches!(
        outcome,
        ContentImageImportOutcome::NeedsDecisions { .. }
    ));
    let outcome = content_images_import(
        &book_path,
        &[same.clone()],
        &[ContentImageImportDecision {
            source_path: same,
            decision: ContentImageImportDecisionKind::Overwrite,
        }],
    )
    .unwrap();
    let (_, imported, overwritten, skipped) = completed(outcome);
    assert_eq!((imported, overwritten, skipped), (0, 0, 1));
    assert_eq!(fs::read(images.join("map.png")).unwrap(), existing);
}

#[test]
fn replace_applies_policy_keeps_same_format_or_migrates_extension_and_rewrites_references() {
    let directory = TempDir::new().unwrap();
    let manuscript = "![Map](images/map.png)\n![Photo](images/nested/photo.jpg)\n";
    let book_path = book(&directory, manuscript);
    let blurb_path = directory.path().join("blurb.md");
    let blurb = "[IMAGE: images/map.png]\n";
    fs::write(&blurb_path, blurb).unwrap();
    let copyright_path = directory.path().join("copyright.txt");
    let copyright = "[IMAGE: images/nested/photo.jpg]\n";
    fs::write(&copyright_path, copyright).unwrap();
    let images = directory.path().join("images");
    fs::create_dir_all(images.join("nested")).unwrap();
    write_png(&images.join("map.png"), 10, 10);
    write_jpeg(&images.join("nested/photo.jpg"), 15, 15);

    let sources = TempDir::new().unwrap();
    let replacement_png = sources.path().join("replacement.png");
    let png_bytes = png_bytes(35, 20);
    fs::write(&replacement_png, &png_bytes).unwrap();
    let state =
        content_images_replace(&book_path, "images/map.png", &source_path(&replacement_png))
            .unwrap();
    let map = row(&state, "images/map.png");
    assert!(map.used);
    assert_eq!((map.width_px, map.height_px), (35, 20));
    assert_eq!(
        fs::read(images.join("map.png")).unwrap(),
        png_bytes,
        "a small opaque PNG stays PNG with its bytes when JPEG would not be smaller"
    );
    assert!(!images.join("replacement.png").exists());
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(fs::read_to_string(&blurb_path).unwrap(), blurb);
    assert_eq!(fs::read_to_string(&copyright_path).unwrap(), copyright);

    let replacement_jpeg = sources.path().join("other.jpeg");
    let photo_jpeg_bytes = jpeg_bytes(24, 11);
    fs::write(&replacement_jpeg, &photo_jpeg_bytes).unwrap();
    let state = content_images_replace(
        &book_path,
        "images/nested/photo.jpg",
        &source_path(&replacement_jpeg),
    )
    .unwrap();
    let photo = row(&state, "images/nested/photo.jpg");
    assert!(photo.used);
    assert_eq!((photo.width_px, photo.height_px), (24, 11));
    assert_eq!(
        fs::read(images.join("nested/photo.jpg")).unwrap(),
        photo_jpeg_bytes,
        "JPEG family replacement keeps the .jpg filename and nested folder"
    );
    assert!(!images.join("nested/other.jpeg").exists());
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(fs::read_to_string(&blurb_path).unwrap(), blurb);
    assert_eq!(fs::read_to_string(&copyright_path).unwrap(), copyright);

    let before = content_images_state(&book_path).unwrap();
    let same = content_images_replace(
        &book_path,
        "images/map.png",
        &source_path(&images.join("map.png")),
    )
    .unwrap();
    assert_eq!(same, before, "same-file replacement is a no-op");
    assert_eq!(fs::read(images.join("map.png")).unwrap(), png_bytes);

    // Replacing a PNG with a JPEG source migrates the stored extension and
    // rewrites manuscript and satellite references to the moved path.
    let switch_source = sources.path().join("portrait.jpeg");
    let switch_bytes = jpeg_bytes(28, 13);
    fs::write(&switch_source, &switch_bytes).unwrap();
    let state =
        content_images_replace(&book_path, "images/map.png", &source_path(&switch_source)).unwrap();
    assert_eq!(
        state
            .images
            .iter()
            .map(|row| row.relative_path.as_str())
            .collect::<Vec<_>>(),
        ["images/map.jpg", "images/nested/photo.jpg"]
    );
    let map = row(&state, "images/map.jpg");
    assert!(map.used);
    assert_eq!((map.width_px, map.height_px), (28, 13));
    assert!(!images.join("map.png").exists());
    assert_eq!(fs::read(images.join("map.jpg")).unwrap(), switch_bytes);
    assert!(!images.join("portrait.jpeg").exists());
    let manuscript_after = "![Map](images/map.jpg)\n![Photo](images/nested/photo.jpg)\n";
    let blurb_after = "[IMAGE: images/map.jpg]\n";
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript_after);
    assert_eq!(fs::read_to_string(&blurb_path).unwrap(), blurb_after);
    assert_eq!(fs::read_to_string(&copyright_path).unwrap(), copyright);

    let map_bytes = fs::read(images.join("map.jpg")).unwrap();
    let rejections: Vec<(&str, &str, String)> = vec![
        (
            "Unsupported image format",
            "images/map.jpg",
            source_path(&{
                let svg = sources.path().join("vector.svg");
                fs::write(&svg, "<svg/>").unwrap();
                svg
            }),
        ),
        (
            "Failed to read source image",
            "images/map.jpg",
            source_path(&sources.path().join("missing.png")),
        ),
        (
            "Invalid image file name",
            "images/../book.md",
            source_path(&replacement_png),
        ),
        (
            "must be under images/",
            "book.md",
            source_path(&replacement_png),
        ),
        (
            "not found",
            "images/missing.png",
            source_path(&replacement_png),
        ),
    ];
    for (needle, relative, source) in rejections {
        let error = content_images_replace(&book_path, relative, &source)
            .expect_err("invalid replacement must be refused");
        assert!(error.contains(needle), "expected {needle:?} in {error}");
        assert_eq!(fs::read(images.join("map.jpg")).unwrap(), map_bytes);
        assert_eq!(
            fs::read(images.join("nested/photo.jpg")).unwrap(),
            photo_jpeg_bytes
        );
        assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript_after);
        assert_eq!(fs::read_to_string(&blurb_path).unwrap(), blurb_after);
        assert_eq!(fs::read_to_string(&copyright_path).unwrap(), copyright);
    }
    let folder = images.join("folder.png");
    fs::create_dir_all(&folder).unwrap();
    let error = content_images_replace(
        &book_path,
        "images/folder.png",
        &source_path(&replacement_png),
    )
    .unwrap_err();
    assert!(error.contains("not a regular file"), "{error}");
    assert!(folder.is_dir());
    assert_eq!(
        visible_entries(&images),
        ["folder.png", "map.jpg", "nested"]
    );
}

#[test]
fn rename_changes_only_one_file_and_validates_names_and_targets() {
    let directory = TempDir::new().unwrap();
    let manuscript = "![Map](images/map.png)\n![Photo](images/nested/photo.png)\n";
    let book_path = book(&directory, manuscript);
    let blurb_path = directory.path().join("blurb.md");
    let blurb = "![Map again](images/map.png)\n";
    fs::write(&blurb_path, blurb).unwrap();
    let copyright_path = directory.path().join("copyright.txt");
    let copyright = "![Photo](images/nested/photo.png)\n";
    fs::write(&copyright_path, copyright).unwrap();
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 22, 18);
    let nested = images.join("nested/photo.png");
    write_png(&nested, 15, 17);
    write_png(&images.join("taken.png"), 9, 9);
    let map_bytes = fs::read(images.join("map.png")).unwrap();
    let nested_bytes = fs::read(&nested).unwrap();
    let taken_bytes = fs::read(images.join("taken.png")).unwrap();

    let state = content_images_rename(&book_path, "images/map.png", "atlas.png").unwrap();
    assert!(
        state
            .images
            .iter()
            .all(|row| row.relative_path != "images/map.png")
    );
    let atlas = row(&state, "images/atlas.png");
    assert!(!atlas.used);
    assert_eq!(atlas.syntax, "[IMAGE: images/atlas.png]");
    assert!(images.join("atlas.png").is_file());
    assert!(!images.join("map.png").exists());
    assert_eq!(fs::read(images.join("atlas.png")).unwrap(), map_bytes);
    assert_eq!(fs::read(images.join("taken.png")).unwrap(), taken_bytes);
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(fs::read_to_string(&blurb_path).unwrap(), blurb);
    assert_eq!(fs::read_to_string(&copyright_path).unwrap(), copyright);

    let state =
        content_images_rename(&book_path, "images/nested/photo.png", "portrait.png").unwrap();
    assert!(
        state
            .images
            .iter()
            .all(|row| row.relative_path != "images/nested/photo.png")
    );
    let portrait = row(&state, "images/nested/portrait.png");
    assert!(!portrait.used);
    assert!(images.join("nested/portrait.png").is_file());
    assert!(!images.join("nested/photo.png").exists());
    assert_eq!(
        fs::read(images.join("nested/portrait.png")).unwrap(),
        nested_bytes
    );
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(fs::read_to_string(&blurb_path).unwrap(), blurb);
    assert_eq!(fs::read_to_string(&copyright_path).unwrap(), copyright);

    let before = content_images_state(&book_path).unwrap();
    let same = content_images_rename(&book_path, "images/atlas.png", "atlas.png").unwrap();
    assert_eq!(same, before, "renaming to the same name is a no-op");
    assert_eq!(fs::read(images.join("atlas.png")).unwrap(), map_bytes);

    let error = content_images_rename(&book_path, "images/atlas.png", "taken.png").unwrap_err();
    assert!(error.contains("already exists"), "{error}");
    assert!(images.join("atlas.png").is_file());
    assert!(images.join("taken.png").is_file());

    for invalid in [
        "",
        "   ",
        ".",
        "..",
        ".hidden.png",
        "sub/name.png",
        "bad\\name.png",
        "line\n.png",
        "nul\0.png",
    ] {
        let error = content_images_rename(&book_path, "images/atlas.png", invalid)
            .expect_err("invalid rename target must be refused");
        assert!(
            error.contains("Invalid image file name"),
            "{invalid:?}: {error}"
        );
    }
    for (relative, expected) in [
        ("images/missing.png", "not found"),
        ("images/../book.md", "Invalid image file name"),
        ("book.md", "must be under images/"),
    ] {
        let error = content_images_rename(&book_path, relative, "renamed.png")
            .expect_err("invalid rename source must be refused");
        assert!(error.contains(expected), "{relative}: {error}");
    }
    assert_eq!(fs::read(images.join("atlas.png")).unwrap(), map_bytes);
    assert_eq!(
        fs::read(images.join("nested/portrait.png")).unwrap(),
        nested_bytes
    );
    assert_eq!(fs::read(images.join("taken.png")).unwrap(), taken_bytes);
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(fs::read_to_string(&blurb_path).unwrap(), blurb);
    assert_eq!(fs::read_to_string(&copyright_path).unwrap(), copyright);
    assert_eq!(
        visible_entries(&images),
        ["atlas.png", "nested", "taken.png"]
    );
}

#[test]
fn delete_removes_only_the_requested_regular_file_even_when_used() {
    let directory = TempDir::new().unwrap();
    let manuscript = "![Map](images/map.png)\n![](images/nested/photo.png)\n";
    let book_path = book(&directory, manuscript);
    let copyright_path = directory.path().join("copyright.txt");
    let copyright = "[IMAGE: images/nested/photo.png]\n";
    fs::write(&copyright_path, copyright).unwrap();
    let blurb_path = directory.path().join("blurb.md");
    let blurb = "![Map](images/map.png)\n";
    fs::write(&blurb_path, blurb).unwrap();
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 12, 12);
    write_png(&images.join("other.png"), 8, 8);
    write_png(&images.join("nested/photo.png"), 6, 7);
    let other_bytes = fs::read(images.join("other.png")).unwrap();
    let photo_bytes = fs::read(images.join("nested/photo.png")).unwrap();

    let state = content_images_delete(&book_path, "images/map.png").unwrap();
    assert_eq!(
        state
            .images
            .iter()
            .map(|row| row.relative_path.as_str())
            .collect::<Vec<_>>(),
        ["images/nested/photo.png", "images/other.png"]
    );
    assert!(!images.join("map.png").exists());
    assert_eq!(fs::read(images.join("other.png")).unwrap(), other_bytes);
    assert_eq!(
        fs::read(images.join("nested/photo.png")).unwrap(),
        photo_bytes
    );
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(fs::read_to_string(&blurb_path).unwrap(), blurb);
    assert_eq!(fs::read_to_string(&copyright_path).unwrap(), copyright);
    assert!(
        row(&state, "images/nested/photo.png").used,
        "other referenced rows stay marked used"
    );

    let state = content_images_delete(&book_path, "images/nested/photo.png").unwrap();
    assert_eq!(
        state
            .images
            .iter()
            .map(|row| row.relative_path.as_str())
            .collect::<Vec<_>>(),
        ["images/other.png"]
    );
    assert!(!images.join("nested/photo.png").exists());
    assert_eq!(fs::read(images.join("other.png")).unwrap(), other_bytes);
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(fs::read_to_string(&copyright_path).unwrap(), copyright);

    for (relative, expected) in [
        ("images/map.png", "not found"),
        ("images/../book.md", "Invalid image file name"),
        ("book.md", "must be under images/"),
    ] {
        let error = content_images_delete(&book_path, relative)
            .expect_err("invalid delete target must be refused");
        assert!(error.contains(expected), "{relative}: {error}");
    }
    fs::create_dir_all(images.join("folder.png")).unwrap();
    let error = content_images_delete(&book_path, "images/folder.png").unwrap_err();
    assert!(error.contains("not a regular file"), "{error}");
    assert!(images.join("folder.png").is_dir());
    assert_eq!(fs::read(images.join("other.png")).unwrap(), other_bytes);
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(fs::read_to_string(&blurb_path).unwrap(), blurb);
    assert_eq!(fs::read_to_string(&copyright_path).unwrap(), copyright);
    assert!(
        images.join("nested").is_dir(),
        "deleting a nested file removes only that file"
    );
    assert_eq!(
        visible_entries(&images),
        ["folder.png", "nested", "other.png"]
    );
}
