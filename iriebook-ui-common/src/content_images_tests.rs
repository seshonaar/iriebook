use super::*;
use image::{Rgb, RgbImage};
use iriebook::utilities::content_image_layout::{
    ContentImageAnchor, ContentImagePageContainer, ContentImagePlacement,
};
use tempfile::TempDir;

fn write_png(path: &Path, width: u32, height: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    RgbImage::from_pixel(width, height, Rgb([40, 150, 90]))
        .save(path)
        .unwrap();
}

fn write_jpeg(path: &Path, width: u32, height: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    RgbImage::from_pixel(width, height, Rgb([190, 80, 50]))
        .save(path)
        .unwrap();
}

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
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality)
        .encode_image(&noisy_rgb_image(width, height))
        .unwrap();
    fs::write(path, bytes).unwrap();
}

fn book(directory: &TempDir) -> std::path::PathBuf {
    let path = directory.path().join("book.md");
    fs::write(&path, "# Book").unwrap();
    path
}

#[test]
fn missing_images_folder_returns_an_empty_catalog() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);

    let state = content_images_state(&book_path).unwrap();

    assert!(state.images.is_empty());
}

#[test]
fn catalog_reports_usage_from_the_manuscript_and_satellites() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 64, 32);
    write_jpeg(&images.join("chart.jpg"), 48, 48);
    write_png(&images.join("copyright.png"), 16, 16);
    write_png(&images.join("nested/photo.png"), 24, 18);
    write_png(&images.join("unused.png"), 10, 20);
    let folder = directory.path();
    fs::write(
        &book_path,
        r#"# Book

![Map](images/map.png)

[IMAGE: images/chart.jpg | Chart]{width=60%}

```md
![Hidden](images/unused.png)
```
"#,
    )
    .unwrap();
    fs::write(
        folder.join("blurb.md"),
        "![Photo](<images/nested/photo.png>)",
    )
    .unwrap();
    fs::write(
        folder.join("copyright.txt"),
        "[IMAGE: images/copyright.png]",
    )
    .unwrap();

    let state = content_images_state(&book_path).unwrap();

    assert_eq!(
        state
            .images
            .iter()
            .map(|image| image.relative_path.as_str())
            .collect::<Vec<_>>(),
        vec![
            "images/chart.jpg",
            "images/copyright.png",
            "images/map.png",
            "images/nested/photo.png",
            "images/unused.png",
        ]
    );
    let map = state
        .images
        .iter()
        .find(|image| image.relative_path == "images/map.png")
        .unwrap();
    assert!(map.used);
    assert_eq!(map.syntax, "[IMAGE: images/map.png]");
    assert_eq!((map.width_px, map.height_px), (64, 32));
    assert!(map.byte_size > 0);
    assert!(!map.revision.is_empty());
    assert_eq!(map.path, images.join("map.png").to_string_lossy());
    assert!(
        state
            .images
            .iter()
            .find(|image| image.relative_path == "images/chart.jpg")
            .unwrap()
            .used
    );
    assert!(
        state
            .images
            .iter()
            .find(|image| image.relative_path == "images/copyright.png")
            .unwrap()
            .used
    );
    assert!(
        state
            .images
            .iter()
            .find(|image| image.relative_path == "images/nested/photo.png")
            .unwrap()
            .used
    );
    assert!(
        !state
            .images
            .iter()
            .find(|image| image.relative_path == "images/unused.png")
            .unwrap()
            .used
    );
}

#[test]
fn catalogs_files_with_unreadable_dimensions_normally() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    fs::create_dir_all(&images).unwrap();
    fs::write(images.join("vector.svg"), "<svg/>").unwrap();

    let state = content_images_state(&book_path).unwrap();

    assert_eq!(state.images.len(), 1);
    assert_eq!(state.images[0].relative_path, "images/vector.svg");
    assert_eq!(
        (state.images[0].width_px, state.images[0].height_px),
        (0, 0)
    );
    assert_eq!(state.images[0].syntax, "[IMAGE: images/vector.svg]");
    assert!(!state.images[0].used);
}

#[test]
fn errors_when_the_manuscript_cannot_be_read() {
    let directory = TempDir::new().unwrap();
    let missing_book = directory.path().join("missing.md");

    let error = content_images_state(&missing_book).unwrap_err();

    assert!(error.contains("missing.md"), "{error}");
}

fn completed(outcome: ContentImageImportOutcome) -> (ContentImagesState, u32, u32, u32) {
    match outcome {
        ContentImageImportOutcome::Completed {
            state,
            imported,
            overwritten,
            skipped,
        } => (state, imported, overwritten, skipped),
        other => panic!("expected completed import, got {other:?}"),
    }
}

fn image_path(state: &ContentImagesState, relative_path: &str) -> ContentImageRow {
    state
        .images
        .iter()
        .find(|image| image.relative_path == relative_path)
        .cloned()
        .unwrap_or_else(|| panic!("missing {relative_path}"))
}

#[test]
fn import_copies_supported_images_into_a_missing_folder_without_resizing() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let sources = TempDir::new().unwrap();
    let map_source = sources.path().join("map.png");
    let photo_source = sources.path().join("photo.jpeg");
    write_png(&map_source, 40, 20);
    write_jpeg(&photo_source, 30, 25);
    let map_bytes = fs::read(&map_source).unwrap();
    let photo_bytes = fs::read(&photo_source).unwrap();

    let outcome = content_images_import(
        &book_path,
        &[
            map_source.to_string_lossy().into_owned(),
            photo_source.to_string_lossy().into_owned(),
        ],
        &[],
    )
    .unwrap();

    let (state, imported, overwritten, skipped) = completed(outcome);
    assert_eq!((imported, overwritten, skipped), (2, 0, 0));
    assert_eq!(
        state
            .images
            .iter()
            .map(|image| image.relative_path.as_str())
            .collect::<Vec<_>>(),
        vec!["images/map.png", "images/photo.jpeg"]
    );
    let map = image_path(&state, "images/map.png");
    assert_eq!((map.width_px, map.height_px), (40, 20));
    assert_eq!(map.byte_size as usize, map_bytes.len());
    let photo = image_path(&state, "images/photo.jpeg");
    assert_eq!((photo.width_px, photo.height_px), (30, 25));
    assert_eq!(photo.byte_size as usize, photo_bytes.len());
    assert_eq!(
        fs::read(directory.path().join("images/map.png")).unwrap(),
        map_bytes
    );
    assert_eq!(
        fs::read(directory.path().join("images/photo.jpeg")).unwrap(),
        photo_bytes
    );
}

#[test]
fn import_requires_explicit_decisions_for_conflicts_before_writing() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 10, 10);
    write_png(&images.join("chart.png"), 12, 12);
    let original_map = fs::read(images.join("map.png")).unwrap();
    let original_chart = fs::read(images.join("chart.png")).unwrap();

    let sources = TempDir::new().unwrap();
    let map_source = sources.path().join("map.png");
    let chart_source = sources.path().join("chart.png");
    let photo_source = sources.path().join("photo.png");
    write_png(&map_source, 40, 20);
    write_png(&chart_source, 20, 40);
    write_png(&photo_source, 15, 25);
    let source_paths = vec![
        map_source.to_string_lossy().into_owned(),
        chart_source.to_string_lossy().into_owned(),
        photo_source.to_string_lossy().into_owned(),
    ];

    let outcome = content_images_import(&book_path, &source_paths, &[]).unwrap();
    let ContentImageImportOutcome::NeedsDecisions { conflicts } = outcome else {
        panic!("expected conflict decisions");
    };
    assert_eq!(
        conflicts
            .iter()
            .map(|conflict| (conflict.file_name.as_str(), conflict.relative_path.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("map.png", "images/map.png"),
            ("chart.png", "images/chart.png")
        ]
    );
    assert_eq!(conflicts[0].source_path, source_paths[0]);
    assert_eq!(fs::read(images.join("map.png")).unwrap(), original_map);
    assert_eq!(fs::read(images.join("chart.png")).unwrap(), original_chart);
    assert!(!images.join("photo.png").exists());

    let partial = vec![ContentImageImportDecision {
        source_path: source_paths[0].clone(),
        decision: ContentImageImportDecisionKind::Overwrite,
    }];
    let outcome = content_images_import(&book_path, &source_paths, &partial).unwrap();
    let ContentImageImportOutcome::NeedsDecisions { conflicts } = outcome else {
        panic!("expected remaining conflict decision");
    };
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].relative_path, "images/chart.png");
    assert_eq!(fs::read(images.join("map.png")).unwrap(), original_map);
    assert!(!images.join("photo.png").exists());

    let decisions = vec![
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
    let map = image_path(&state, "images/map.png");
    assert_eq!((map.width_px, map.height_px), (40, 20));
    assert_eq!(
        fs::read(images.join("map.png")).unwrap(),
        fs::read(&map_source).unwrap()
    );
    assert_eq!(fs::read(images.join("chart.png")).unwrap(), original_chart);
    assert_eq!(
        fs::read(images.join("photo.png")).unwrap(),
        fs::read(&photo_source).unwrap()
    );
    assert_eq!(image_path(&state, "images/chart.png").width_px, 12);
}

#[test]
fn import_rejects_unsupported_hidden_duplicate_and_missing_sources() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let sources = TempDir::new().unwrap();
    let gif = sources.path().join("animated.gif");
    fs::write(&gif, b"gif").unwrap();
    let error =
        content_images_import(&book_path, &[gif.to_string_lossy().into_owned()], &[]).unwrap_err();
    assert!(error.contains("Unsupported image format"), "{error}");

    let hidden = sources.path().join(".hidden.png");
    write_png(&hidden, 8, 8);
    let error = content_images_import(&book_path, &[hidden.to_string_lossy().into_owned()], &[])
        .unwrap_err();
    assert!(error.contains("Invalid image file name"), "{error}");

    let first = sources.path().join("one/same.png");
    let second = sources.path().join("two/same.png");
    write_png(&first, 8, 8);
    write_png(&second, 9, 9);
    let error = content_images_import(
        &book_path,
        &[
            first.to_string_lossy().into_owned(),
            second.to_string_lossy().into_owned(),
        ],
        &[],
    )
    .unwrap_err();
    assert!(error.contains("same file name"), "{error}");

    let missing = sources.path().join("missing.png");
    let error = content_images_import(&book_path, &[missing.to_string_lossy().into_owned()], &[])
        .unwrap_err();
    assert!(error.contains("Failed to read source image"), "{error}");
    assert!(!directory.path().join("images").exists());

    let valid = sources.path().join("valid.png");
    write_png(&valid, 10, 10);
    let error = content_images_import(
        &book_path,
        &[valid.to_string_lossy().into_owned()],
        &[ContentImageImportDecision {
            source_path: "other.png".to_string(),
            decision: ContentImageImportDecisionKind::Skip,
        }],
    )
    .unwrap_err();
    assert!(error.contains("unselected image"), "{error}");
    assert!(!directory.path().join("images").exists());
}

#[test]
fn import_rejects_duplicate_decisions_for_a_conflict_without_writing() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 10, 10);
    let original_map = fs::read(images.join("map.png")).unwrap();
    let sources = TempDir::new().unwrap();
    let source = sources.path().join("map.png");
    write_png(&source, 30, 20);
    let source_path = source.to_string_lossy().into_owned();

    let error = content_images_import(
        &book_path,
        &[source_path.clone()],
        &[
            ContentImageImportDecision {
                source_path: source_path.clone(),
                decision: ContentImageImportDecisionKind::Skip,
            },
            ContentImageImportDecision {
                source_path: source_path.clone(),
                decision: ContentImageImportDecisionKind::Overwrite,
            },
        ],
    )
    .unwrap_err();
    assert!(error.contains("Duplicate import decision"), "{error}");
    assert_eq!(fs::read(images.join("map.png")).unwrap(), original_map);
}

#[test]
fn import_rejects_decisions_for_non_conflicting_sources_without_writing() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let sources = TempDir::new().unwrap();
    let new_source = sources.path().join("new.png");
    write_png(&new_source, 18, 14);
    let new_source_path = new_source.to_string_lossy().into_owned();

    for decision in [
        ContentImageImportDecisionKind::Skip,
        ContentImageImportDecisionKind::Overwrite,
    ] {
        let error = content_images_import(
            &book_path,
            &[new_source_path.clone()],
            &[ContentImageImportDecision {
                source_path: new_source_path.clone(),
                decision,
            }],
        )
        .unwrap_err();
        assert!(
            error.contains("only valid for a destination conflict"),
            "{error}"
        );
        assert!(!directory.path().join("images").exists());
    }

    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 12, 12);
    let original_map = fs::read(images.join("map.png")).unwrap();
    let map_source = sources.path().join("map.png");
    write_png(&map_source, 24, 20);
    let map_source_path = map_source.to_string_lossy().into_owned();

    let error = content_images_import(
        &book_path,
        &[map_source_path.clone(), new_source_path.clone()],
        &[
            ContentImageImportDecision {
                source_path: map_source_path.clone(),
                decision: ContentImageImportDecisionKind::Skip,
            },
            ContentImageImportDecision {
                source_path: new_source_path.clone(),
                decision: ContentImageImportDecisionKind::Overwrite,
            },
        ],
    )
    .unwrap_err();
    assert!(
        error.contains("only valid for a destination conflict"),
        "{error}"
    );
    assert_eq!(fs::read(images.join("map.png")).unwrap(), original_map);
    assert!(!images.join("new.png").exists());
}

#[test]
fn import_handles_self_import_and_non_regular_destinations_safely() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 14, 16);
    let original_map = fs::read(images.join("map.png")).unwrap();
    let same_source = images.join("map.png").to_string_lossy().into_owned();

    let outcome = content_images_import(&book_path, &[same_source.clone()], &[]).unwrap();
    assert!(matches!(
        outcome,
        ContentImageImportOutcome::NeedsDecisions { .. }
    ));
    let outcome = content_images_import(
        &book_path,
        &[same_source],
        &[ContentImageImportDecision {
            source_path: images.join("map.png").to_string_lossy().into_owned(),
            decision: ContentImageImportDecisionKind::Overwrite,
        }],
    )
    .unwrap();
    let (_, imported, overwritten, skipped) = completed(outcome);
    assert_eq!((imported, overwritten, skipped), (0, 0, 1));
    assert_eq!(fs::read(images.join("map.png")).unwrap(), original_map);

    fs::create_dir_all(images.join("blocked.png")).unwrap();
    let blocked_sources = TempDir::new().unwrap();
    let blocked_source = blocked_sources.path().join("blocked.png");
    write_png(&blocked_source, 10, 10);
    let blocked_source = blocked_source.to_string_lossy().into_owned();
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
            source_path: blocked_source,
            decision: ContentImageImportDecisionKind::Skip,
        }],
    )
    .unwrap();
    let (_, imported, overwritten, skipped) = completed(outcome);
    assert_eq!((imported, overwritten, skipped), (0, 0, 1));
    assert!(images.join("blocked.png").is_dir());
}

#[test]
fn replace_keeps_in_place_when_the_policy_keeps_png_and_moves_references_when_it_switches_format() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 10, 10);
    let manuscript = "![Map](images/map.png)\n";
    fs::write(&book_path, manuscript).unwrap();
    let blurb_path = directory.path().join("blurb.md");
    fs::write(&blurb_path, "[IMAGE: images/map.png | Map]\n").unwrap();
    content_images_save_layout(
        &book_path,
        "images/map.png",
        &layout_settings(Some("Map"), None, None, false),
    )
    .unwrap();
    let sources = TempDir::new().unwrap();
    let replacement = sources.path().join("new-photo.png");
    write_png(&replacement, 35, 20);
    let replacement_bytes = fs::read(&replacement).unwrap();

    let state =
        content_images_replace(&book_path, "images/map.png", &replacement.to_string_lossy())
            .unwrap();

    assert_eq!(
        state
            .images
            .iter()
            .map(|image| image.relative_path.as_str())
            .collect::<Vec<_>>(),
        vec!["images/map.png"]
    );
    let map = image_path(&state, "images/map.png");
    assert!(map.used);
    assert_eq!((map.width_px, map.height_px), (35, 20));
    assert_eq!(fs::read(images.join("map.png")).unwrap(), replacement_bytes);
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);

    let jpeg_replacement = sources.path().join("new-photo.jpg");
    write_noisy_jpeg(&jpeg_replacement, 60, 40, 100);
    let state = content_images_replace(
        &book_path,
        "images/map.png",
        &jpeg_replacement.to_string_lossy(),
    )
    .unwrap();
    assert_eq!(
        state
            .images
            .iter()
            .map(|image| image.relative_path.as_str())
            .collect::<Vec<_>>(),
        vec!["images/map.jpg"]
    );
    assert!(!images.join("map.png").exists());
    assert!(images.join("map.jpg").exists());
    assert_eq!(
        fs::read_to_string(&book_path).unwrap(),
        "![Map](images/map.jpg)\n"
    );
    assert_eq!(
        fs::read_to_string(&blurb_path).unwrap(),
        "[IMAGE: images/map.jpg | Map]\n"
    );
    let manifest = content_image_store::load_layout_manifest(&book_path).unwrap();
    assert_eq!(
        manifest.get("images/map.jpg"),
        Some(&layout_settings(Some("Map"), None, None, false))
    );
    assert!(!manifest.contains_key("images/map.png"));

    let same = content_images_replace(
        &book_path,
        "images/map.jpg",
        &images.join("map.jpg").to_string_lossy(),
    )
    .unwrap();
    let unchanged = fs::read(images.join("map.jpg")).unwrap();
    assert_eq!(
        image_path(&same, "images/map.jpg").byte_size as usize,
        unchanged.len()
    );

    let unsupported = sources.path().join("vector.svg");
    fs::write(&unsupported, "<svg/>").unwrap();
    let error =
        content_images_replace(&book_path, "images/map.jpg", &unsupported.to_string_lossy())
            .unwrap_err();
    assert!(error.contains("Unsupported image format"), "{error}");
    assert_eq!(fs::read(images.join("map.jpg")).unwrap(), unchanged);

    let error = content_images_replace(
        &book_path,
        "images/../book.md",
        &replacement.to_string_lossy(),
    )
    .unwrap_err();
    assert!(error.contains("Invalid image file name"), "{error}");
    assert_eq!(
        fs::read_to_string(&book_path).unwrap(),
        "![Map](images/map.jpg)\n"
    );
}

#[test]
fn rename_changes_only_the_file_and_leaves_references_untouched() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 22, 18);
    write_png(&images.join("nested/photo.png"), 15, 17);
    write_png(&images.join("taken.png"), 9, 9);
    let manuscript = "![Map](images/map.png)\n![Photo](images/nested/photo.png)\n";
    let blurb = "![Map again](images/map.png)\n";
    fs::write(&book_path, manuscript).unwrap();
    fs::write(directory.path().join("blurb.md"), blurb).unwrap();

    let state = content_images_rename(&book_path, "images/map.png", "atlas.png").unwrap();
    assert!(
        state
            .images
            .iter()
            .all(|image| image.relative_path != "images/map.png")
    );
    let atlas = image_path(&state, "images/atlas.png");
    assert!(!atlas.used);
    assert!(images.join("atlas.png").is_file());
    assert!(!images.join("map.png").exists());
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(
        fs::read_to_string(directory.path().join("blurb.md")).unwrap(),
        blurb
    );

    let state =
        content_images_rename(&book_path, "images/nested/photo.png", "portrait.png").unwrap();
    assert!(
        state
            .images
            .iter()
            .all(|image| image.relative_path != "images/nested/photo.png")
    );
    assert!(images.join("nested/portrait.png").is_file());

    let error = content_images_rename(&book_path, "images/atlas.png", "taken.png").unwrap_err();
    assert!(error.contains("already exists"), "{error}");
    assert!(images.join("atlas.png").is_file());
    assert!(images.join("taken.png").is_file());

    for invalid in [
        "",
        "  ",
        ".",
        "..",
        ".hidden.png",
        "sub/name.png",
        "bad\\name.png",
        "../escape.png",
    ] {
        assert!(
            content_images_rename(&book_path, "images/atlas.png", invalid).is_err(),
            "expected {invalid:?} rejected"
        );
    }
    assert!(images.join("atlas.png").is_file());

    let state = content_images_rename(&book_path, "images/atlas.png", "atlas.png").unwrap();
    assert!(image_path(&state, "images/atlas.png").relative_path == "images/atlas.png");

    let error = content_images_rename(&book_path, "images/../book.md", "other.md").unwrap_err();
    assert!(error.contains("Invalid image file name"), "{error}");
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
}

#[test]
fn delete_removes_only_the_file_even_when_used() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 12, 12);
    write_png(&images.join("other.png"), 8, 8);
    let manuscript = "![Map](images/map.png)\n";
    let copyright = "[IMAGE: images/map.png]\n";
    fs::write(&book_path, manuscript).unwrap();
    fs::write(directory.path().join("copyright.txt"), copyright).unwrap();

    let state = content_images_delete(&book_path, "images/map.png").unwrap();
    assert_eq!(
        state
            .images
            .iter()
            .map(|image| image.relative_path.as_str())
            .collect::<Vec<_>>(),
        vec!["images/other.png"]
    );
    assert!(!images.join("map.png").exists());
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(
        fs::read_to_string(directory.path().join("copyright.txt")).unwrap(),
        copyright
    );

    let error = content_images_delete(&book_path, "images/map.png").unwrap_err();
    assert!(error.contains("not found"), "{error}");
    let error = content_images_delete(&book_path, "images/../book.md").unwrap_err();
    assert!(error.contains("Invalid image file name"), "{error}");
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
}

fn layout_settings(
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

fn anchored_layout_settings(anchor: ContentImageAnchor) -> ContentImageLayoutSettings {
    ContentImageLayoutSettings {
        description: Some("Map".to_string()),
        width: Some("60%".to_string()),
        height: None,
        anchor: Some(anchor),
        page_break: true,
        page_container: ContentImagePageContainer::PrintableArea,
        placement: None,
        ..ContentImageLayoutSettings::default()
    }
}

#[test]
fn catalog_applies_manifest_layout_to_configured_syntax() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 20, 10);
    write_png(&images.join("other.png"), 10, 10);
    let manifest = std::collections::BTreeMap::from([
        (
            "images/map.png".to_string(),
            layout_settings(Some("The old city"), Some("60%"), Some("2in"), true),
        ),
        (
            "images/missing.png".to_string(),
            layout_settings(Some("Stale entry"), None, None, false),
        ),
    ]);
    content_image_store::save_layout_manifest(&book_path, &manifest).unwrap();

    let state = content_images_state(&book_path).unwrap();

    let map = image_path(&state, "images/map.png");
    assert_eq!(
        map.layout,
        layout_settings(Some("The old city"), Some("60%"), Some("2in"), true)
    );
    assert_eq!(
        map.syntax,
        "[IMAGE: images/map.png | The old city]{width=60% height=2in .page-break .full-page}"
    );
    let other = image_path(&state, "images/other.png");
    assert_eq!(other.layout, ContentImageLayoutSettings::default());
    assert_eq!(other.syntax, "[IMAGE: images/other.png]");
}

#[test]
fn save_layout_persists_sparse_entries_and_clears_empty_manifest() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 20, 10);
    let manuscript = "![Map](images/map.png)\n";
    fs::write(&book_path, manuscript).unwrap();
    let manifest_path = content_image_store::manifest_path(&book_path);

    let state = content_images_save_layout(
        &book_path,
        "images/map.png",
        &layout_settings(Some("  The old city  "), Some(" 60% "), Some("2IN"), true),
    )
    .unwrap();

    let map = image_path(&state, "images/map.png");
    assert_eq!(
        map.layout,
        layout_settings(Some("The old city"), Some("60%"), Some("2in"), true)
    );
    assert_eq!(
        map.syntax,
        "[IMAGE: images/map.png | The old city]{width=60% height=2in .page-break .full-page}"
    );
    let yaml = fs::read_to_string(&manifest_path).unwrap();
    assert!(yaml.contains("version: 1"));
    assert!(yaml.contains("images/map.png:"));
    assert!(yaml.contains("width: 60%"));
    assert_eq!(
        content_image_store::load_layout_manifest(&book_path)
            .unwrap()
            .get("images/map.png")
            .unwrap(),
        &map.layout
    );
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);

    let state = content_images_save_layout(
        &book_path,
        "images/map.png",
        &layout_settings(Some("Map"), None, None, false),
    )
    .unwrap();
    let map = image_path(&state, "images/map.png");
    assert_eq!(map.layout, layout_settings(Some("Map"), None, None, false));
    assert_eq!(map.syntax, "[IMAGE: images/map.png | Map]");
    let yaml = fs::read_to_string(&manifest_path).unwrap();
    assert!(!yaml.contains("page_break"));
    assert!(!yaml.contains("width:"));

    let state = content_images_save_layout(
        &book_path,
        "images/map.png",
        &layout_settings(Some("   "), None, None, false),
    )
    .unwrap();
    let map = image_path(&state, "images/map.png");
    assert_eq!(map.layout, ContentImageLayoutSettings::default());
    assert_eq!(map.syntax, "[IMAGE: images/map.png]");
    assert!(!manifest_path.exists());
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
}

#[test]
fn anchored_layout_persists_and_follows_rename() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 20, 10);
    let manifest_path = content_image_store::manifest_path(&book_path);

    let state = content_images_save_layout(
        &book_path,
        "images/map.png",
        &anchored_layout_settings(ContentImageAnchor::TopLeft),
    )
    .unwrap();
    let map = image_path(&state, "images/map.png");
    assert_eq!(
        map.layout,
        anchored_layout_settings(ContentImageAnchor::TopLeft)
    );
    assert_eq!(
        map.syntax,
        "[IMAGE: images/map.png | Map]{width=60% anchor=top-left .page-break .printable-area}"
    );
    let yaml = fs::read_to_string(&manifest_path).unwrap();
    assert!(yaml.contains("anchor: top-left"), "{yaml}");

    let state = content_images_rename(&book_path, "images/map.png", "renamed.png").unwrap();
    let renamed = image_path(&state, "images/renamed.png");
    assert_eq!(
        renamed.layout,
        anchored_layout_settings(ContentImageAnchor::TopLeft)
    );
    assert_eq!(
        renamed.syntax,
        "[IMAGE: images/renamed.png | Map]{width=60% anchor=top-left .page-break .printable-area}"
    );
    let entries = content_image_store::load_layout_manifest(&book_path).unwrap();
    assert!(!entries.contains_key("images/map.png"));
    assert_eq!(
        entries.get("images/renamed.png"),
        Some(&anchored_layout_settings(ContentImageAnchor::TopLeft))
    );
}

#[test]
fn save_layout_preserves_other_entries_and_rejects_invalid_requests() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 20, 10);
    write_png(&images.join("chart.jpg"), 10, 20);
    let manifest_path = content_image_store::manifest_path(&book_path);
    content_images_save_layout(
        &book_path,
        "images/map.png",
        &layout_settings(Some("Map"), Some("50%"), None, false),
    )
    .unwrap();
    let before = fs::read_to_string(&manifest_path).unwrap();

    for invalid in [
        layout_settings(Some("Bad]description"), None, None, false),
        layout_settings(None, Some("wide"), None, false),
        layout_settings(None, None, Some("0in"), false),
        ContentImageLayoutSettings {
            anchor: Some(ContentImageAnchor::TopLeft),
            ..ContentImageLayoutSettings::default()
        },
    ] {
        let error =
            content_images_save_layout(&book_path, "images/chart.jpg", &invalid).unwrap_err();
        assert!(
            error.contains("description")
                || error.contains("width")
                || error.contains("height")
                || error.contains("anchor"),
            "{error}"
        );
        assert_eq!(fs::read_to_string(&manifest_path).unwrap(), before);
    }

    for (relative_path, error_part) in [
        ("images/missing.png", "not found"),
        ("images/../book.md", "Invalid image file name"),
    ] {
        let error = content_images_save_layout(
            &book_path,
            relative_path,
            &layout_settings(Some("Map"), None, None, false),
        )
        .unwrap_err();
        assert!(error.contains(error_part), "{error}");
        assert_eq!(fs::read_to_string(&manifest_path).unwrap(), before);
    }

    fs::create_dir(images.join("folder.png")).unwrap();
    let error = content_images_save_layout(
        &book_path,
        "images/folder.png",
        &layout_settings(Some("Map"), None, None, false),
    )
    .unwrap_err();
    assert!(error.contains("not a regular file"), "{error}");
    assert_eq!(fs::read_to_string(&manifest_path).unwrap(), before);

    content_images_save_layout(
        &book_path,
        "images/chart.jpg",
        &layout_settings(None, Some("40%"), None, false),
    )
    .unwrap();
    let entries = content_image_store::load_layout_manifest(&book_path).unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(
        entries.get("images/map.png"),
        Some(&layout_settings(Some("Map"), Some("50%"), None, false))
    );
    assert_eq!(
        entries.get("images/chart.jpg"),
        Some(&layout_settings(None, Some("40%"), None, false))
    );
}

#[test]
fn replace_and_import_overwrite_keep_existing_layout_settings() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 20, 10);
    content_images_save_layout(
        &book_path,
        "images/map.png",
        &layout_settings(Some("Map"), Some("60%"), Some("2in"), true),
    )
    .unwrap();
    let sources = TempDir::new().unwrap();
    let replacement = sources.path().join("replacement.png");
    write_png(&replacement, 40, 30);

    let state =
        content_images_replace(&book_path, "images/map.png", &replacement.to_string_lossy())
            .unwrap();
    let map = image_path(&state, "images/map.png");
    assert_eq!(
        map.layout,
        layout_settings(Some("Map"), Some("60%"), Some("2in"), true)
    );
    assert_eq!(
        map.syntax,
        "[IMAGE: images/map.png | Map]{width=60% height=2in .page-break .full-page}"
    );

    let overwrite = sources.path().join("map.png");
    write_png(&overwrite, 50, 25);
    let outcome = content_images_import(
        &book_path,
        &[overwrite.to_string_lossy().into_owned()],
        &[ContentImageImportDecision {
            source_path: overwrite.to_string_lossy().into_owned(),
            decision: ContentImageImportDecisionKind::Overwrite,
        }],
    )
    .unwrap();
    let state = completed(outcome).0;
    let map = image_path(&state, "images/map.png");
    assert_eq!(
        map.layout,
        layout_settings(Some("Map"), Some("60%"), Some("2in"), true)
    );
    assert_eq!(
        map.syntax,
        "[IMAGE: images/map.png | Map]{width=60% height=2in .page-break .full-page}"
    );
}

#[test]
fn rename_moves_manifest_key_with_nested_path_and_leaves_unconfigured_manifest_alone() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("nested/photo.png"), 20, 10);
    write_png(&images.join("other.png"), 10, 10);
    write_png(&images.join("plain.png"), 10, 10);
    let manuscript = "![Photo](images/nested/photo.png)\n";
    fs::write(&book_path, manuscript).unwrap();
    content_images_save_layout(
        &book_path,
        "images/nested/photo.png",
        &layout_settings(Some("Photo"), Some("50%"), None, true),
    )
    .unwrap();
    content_images_save_layout(
        &book_path,
        "images/other.png",
        &layout_settings(None, None, Some("2in"), false),
    )
    .unwrap();
    let manifest_path = content_image_store::manifest_path(&book_path);

    let state =
        content_images_rename(&book_path, "images/nested/photo.png", "portrait.png").unwrap();
    let portrait = image_path(&state, "images/nested/portrait.png");
    assert_eq!(
        portrait.layout,
        layout_settings(Some("Photo"), Some("50%"), None, true)
    );
    assert_eq!(
        portrait.syntax,
        "[IMAGE: images/nested/portrait.png | Photo]{width=50% .page-break .full-page}"
    );
    assert!(
        state
            .images
            .iter()
            .all(|image| image.relative_path != "images/nested/photo.png")
    );
    let entries = content_image_store::load_layout_manifest(&book_path).unwrap();
    assert!(!entries.contains_key("images/nested/photo.png"));
    assert_eq!(
        entries.get("images/nested/portrait.png"),
        Some(&layout_settings(Some("Photo"), Some("50%"), None, true))
    );
    assert_eq!(
        entries.get("images/other.png"),
        Some(&layout_settings(None, None, Some("2in"), false))
    );
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    let manifest_before_plain = fs::read_to_string(&manifest_path).unwrap();

    let state = content_images_rename(&book_path, "images/plain.png", "plain-renamed.png").unwrap();
    assert!(
        state
            .images
            .iter()
            .all(|image| image.relative_path != "images/plain.png")
    );
    assert_eq!(
        fs::read_to_string(&manifest_path).unwrap(),
        manifest_before_plain
    );

    let manifest_before_refusal = fs::read_to_string(&manifest_path).unwrap();
    let error =
        content_images_rename(&book_path, "images/other.png", "plain-renamed.png").unwrap_err();
    assert!(error.contains("already exists"), "{error}");
    assert!(images.join("other.png").is_file());
    assert_eq!(
        fs::read_to_string(&manifest_path).unwrap(),
        manifest_before_refusal
    );
}

#[test]
fn delete_removes_manifest_entry_and_file_when_empty() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 20, 10);
    write_png(&images.join("other.png"), 10, 10);
    write_png(&images.join("plain.png"), 10, 10);
    let manuscript = "![Map](images/map.png)\n";
    fs::write(&book_path, manuscript).unwrap();
    content_images_save_layout(
        &book_path,
        "images/map.png",
        &layout_settings(Some("Map"), Some("60%"), None, true),
    )
    .unwrap();
    content_images_save_layout(
        &book_path,
        "images/other.png",
        &layout_settings(Some("Other"), None, None, false),
    )
    .unwrap();
    let manifest_path = content_image_store::manifest_path(&book_path);

    let state = content_images_delete(&book_path, "images/map.png").unwrap();
    assert!(
        state
            .images
            .iter()
            .all(|image| image.relative_path != "images/map.png")
    );
    assert!(!images.join("map.png").exists());
    let entries = content_image_store::load_layout_manifest(&book_path).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(
        entries.get("images/other.png"),
        Some(&layout_settings(Some("Other"), None, None, false))
    );
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    let manifest_after_map = fs::read_to_string(&manifest_path).unwrap();

    content_images_delete(&book_path, "images/plain.png").unwrap();
    assert_eq!(
        fs::read_to_string(&manifest_path).unwrap(),
        manifest_after_map
    );

    content_images_delete(&book_path, "images/other.png").unwrap();
    assert!(!manifest_path.exists());
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
}

#[test]
fn malformed_manifest_aborts_catalog_and_mutations_before_writes() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 20, 10);
    let manuscript = "![Map](images/map.png)\n";
    fs::write(&book_path, manuscript).unwrap();
    let manifest_path = content_image_store::manifest_path(&book_path);
    let malformed = "version: 2\nimages:\n  images/map.png:\n    description: Map\n";
    fs::write(&manifest_path, malformed).unwrap();

    let error = content_images_state(&book_path).unwrap_err();
    assert!(error.contains("version 1"), "{error}");
    let error = content_images_save_layout(
        &book_path,
        "images/map.png",
        &layout_settings(Some("Map"), None, None, false),
    )
    .unwrap_err();
    assert!(error.contains("version 1"), "{error}");
    let error = content_images_rename(&book_path, "images/map.png", "atlas.png").unwrap_err();
    assert!(error.contains("version 1"), "{error}");
    let error = content_images_delete(&book_path, "images/map.png").unwrap_err();
    assert!(error.contains("version 1"), "{error}");

    assert_eq!(fs::read_to_string(&manifest_path).unwrap(), malformed);
    assert!(images.join("map.png").is_file());
    assert!(!images.join("atlas.png").exists());
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
}

fn placed_layout(
    placement: Option<ContentImagePlacement>,
    page_break: bool,
) -> ContentImageLayoutSettings {
    ContentImageLayoutSettings {
        page_break,
        placement,
        ..ContentImageLayoutSettings::default()
    }
}

#[test]
fn catalog_exposes_published_chapters_and_dedication_structure() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    fs::write(
        &book_path,
        "### *For someone*\n\n## Prologue\n\nOpening.\n\n## Chapter 7\n\nBody.\n",
    )
    .unwrap();

    let state = content_images_state(&book_path).unwrap();

    assert_eq!(
        state.chapters,
        vec![
            ContentImageChapterOption {
                ordinal: 1,
                title: "Prologue".to_string(),
            },
            ContentImageChapterOption {
                ordinal: 2,
                title: "Chapter 1".to_string(),
            },
        ]
    );
    assert!(state.has_dedication);
}

#[test]
fn saves_and_moves_manifest_owned_page_placements() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("after.png"), 40, 20);
    write_png(&images.join("before.png"), 30, 30);
    fs::write(
        &book_path,
        "### *For someone*\n\n## Prologue\n\nOpening.\n\n## Chapter 7\n\nBody.\n",
    )
    .unwrap();

    let state = content_images_save_layout(
        &book_path,
        "images/after.png",
        &placed_layout(Some(ContentImagePlacement::AfterDedication), true),
    )
    .unwrap();
    let after = image_path(&state, "images/after.png");
    assert_eq!(
        after.layout.placement,
        Some(ContentImagePlacement::AfterDedication)
    );
    assert_eq!(
        after.syntax,
        "[IMAGE: images/after.png]{.page-break .full-page}"
    );

    let state = content_images_save_layout(
        &book_path,
        "images/before.png",
        &placed_layout(
            Some(ContentImagePlacement::BeforeChapter {
                chapter: 2,
                title: "Chapter 1".to_string(),
            }),
            true,
        ),
    )
    .unwrap();
    assert_eq!(
        image_path(&state, "images/before.png").layout.placement,
        Some(ContentImagePlacement::BeforeChapter {
            chapter: 2,
            title: "Chapter 1".to_string(),
        })
    );

    let manifest = content_image_store::load_layout_manifest(&book_path).unwrap();
    assert_eq!(
        manifest["images/after.png"].placement,
        Some(ContentImagePlacement::AfterDedication)
    );
    let renamed = content_images_rename(&book_path, "images/after.png", "front.png").unwrap();
    assert_eq!(
        image_path(&renamed, "images/front.png").layout.placement,
        Some(ContentImagePlacement::AfterDedication)
    );
    let manifest = content_image_store::load_layout_manifest(&book_path).unwrap();
    assert!(!manifest.contains_key("images/after.png"));
    assert!(manifest.contains_key("images/front.png"));
}

#[test]
fn rejects_stale_or_conflicting_page_placements_before_manifest_writes() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 20, 10);
    write_png(&images.join("used.png"), 20, 10);
    let manuscript = "## Prologue\n\n![Used](images/used.png)\n";
    fs::write(&book_path, manuscript).unwrap();

    let errors = [
        (
            "images/map.png",
            placed_layout(Some(ContentImagePlacement::AfterDedication), true),
            "no dedication page",
        ),
        (
            "images/map.png",
            placed_layout(
                Some(ContentImagePlacement::BeforeChapter {
                    chapter: 2,
                    title: "Chapter 2".to_string(),
                }),
                true,
            ),
            "1 chapters",
        ),
        (
            "images/map.png",
            placed_layout(
                Some(ContentImagePlacement::BeforeChapter {
                    chapter: 1,
                    title: "Old Prologue".to_string(),
                }),
                true,
            ),
            "Old Prologue",
        ),
        (
            "images/map.png",
            placed_layout(Some(ContentImagePlacement::AfterDedication), false),
            "page break",
        ),
        (
            "images/used.png",
            placed_layout(
                Some(ContentImagePlacement::BeforeChapter {
                    chapter: 1,
                    title: "Prologue".to_string(),
                }),
                true,
            ),
            "cannot also be referenced",
        ),
    ];
    for (relative_path, layout, expected) in errors {
        let error = content_images_save_layout(&book_path, relative_path, &layout).unwrap_err();
        assert!(error.contains(expected), "{expected}: {error}");
    }

    assert!(!content_image_store::manifest_path(&book_path).exists());
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
}

#[test]
fn rejects_unknown_fields_inside_manifest_placement_before_writes() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 20, 10);
    let manuscript = "## Prologue\n\nText.\n";
    fs::write(&book_path, manuscript).unwrap();
    let manifest_path = content_image_store::manifest_path(&book_path);
    let malformed = "version: 1\nimages:\n  images/map.png:\n    page_break: true\n    placement:\n      slot: after-dedication\n      extra: true\n";
    fs::write(&manifest_path, malformed).unwrap();

    let error = content_images_state(&book_path).unwrap_err();
    assert!(error.contains("extra"), "{error}");
    let error = content_images_save_layout(
        &book_path,
        "images/map.png",
        &layout_settings(None, None, None, true),
    )
    .unwrap_err();
    assert!(error.contains("extra"), "{error}");

    assert_eq!(fs::read_to_string(&manifest_path).unwrap(), malformed);
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
}

#[test]
fn rejects_duplicate_after_dedication_placement_before_manifest_writes() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("first.png"), 20, 10);
    write_png(&images.join("second.png"), 20, 10);
    fs::write(&book_path, "### *For someone*\n\n## Prologue\n\nText.\n").unwrap();

    content_images_save_layout(
        &book_path,
        "images/first.png",
        &placed_layout(Some(ContentImagePlacement::AfterDedication), true),
    )
    .unwrap();
    let manifest_path = content_image_store::manifest_path(&book_path);
    let manifest_before = fs::read_to_string(&manifest_path).unwrap();

    let error = content_images_save_layout(
        &book_path,
        "images/second.png",
        &placed_layout(Some(ContentImagePlacement::AfterDedication), true),
    )
    .unwrap_err();

    assert!(
        error.contains("already targets the same page placement"),
        "{error}"
    );
    assert!(error.contains("images/first.png"), "{error}");
    assert_eq!(fs::read_to_string(&manifest_path).unwrap(), manifest_before);
    let state = content_images_state(&book_path).unwrap();
    assert_eq!(
        image_path(&state, "images/second.png").layout,
        ContentImageLayoutSettings::default()
    );
}

#[test]
fn rejects_duplicate_before_chapter_placement_before_manifest_writes() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("first.png"), 20, 10);
    write_png(&images.join("second.png"), 20, 10);
    fs::write(
        &book_path,
        "## Prologue\n\nOpening.\n\n## Chapter 1\n\nBody.\n",
    )
    .unwrap();
    let placement = ContentImagePlacement::BeforeChapter {
        chapter: 2,
        title: "Chapter 1".to_string(),
    };

    content_images_save_layout(
        &book_path,
        "images/first.png",
        &placed_layout(Some(placement.clone()), true),
    )
    .unwrap();
    let manifest_path = content_image_store::manifest_path(&book_path);
    let manifest_before = fs::read_to_string(&manifest_path).unwrap();

    let error = content_images_save_layout(
        &book_path,
        "images/second.png",
        &placed_layout(Some(placement), true),
    )
    .unwrap_err();

    assert!(
        error.contains("already targets the same page placement"),
        "{error}"
    );
    assert!(error.contains("images/first.png"), "{error}");
    assert_eq!(fs::read_to_string(&manifest_path).unwrap(), manifest_before);
    let state = content_images_state(&book_path).unwrap();
    assert_eq!(
        image_path(&state, "images/second.png").layout,
        ContentImageLayoutSettings::default()
    );
}

#[path = "content_images_optimization_tests.rs"]
mod optimization_tests;
