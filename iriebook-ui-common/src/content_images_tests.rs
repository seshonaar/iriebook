use super::*;
use image::{Rgb, RgbImage};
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
fn replace_keeps_filename_and_updates_contents_without_touching_the_manuscript() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 10, 10);
    let manuscript = "![Map](images/map.png)\n";
    fs::write(&book_path, manuscript).unwrap();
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

    let wrong_format = sources.path().join("new-photo.jpg");
    write_jpeg(&wrong_format, 50, 50);
    let error = content_images_replace(
        &book_path,
        "images/map.png",
        &wrong_format.to_string_lossy(),
    )
    .unwrap_err();
    assert!(error.contains("format must match"), "{error}");
    assert_eq!(fs::read(images.join("map.png")).unwrap(), replacement_bytes);

    let same = content_images_replace(
        &book_path,
        "images/map.png",
        &images.join("map.png").to_string_lossy(),
    )
    .unwrap();
    assert_eq!(image_path(&same, "images/map.png").byte_size, map.byte_size);

    let unsupported = sources.path().join("vector.svg");
    fs::write(&unsupported, "<svg/>").unwrap();
    let error =
        content_images_replace(&book_path, "images/map.png", &unsupported.to_string_lossy())
            .unwrap_err();
    assert!(error.contains("Unsupported image format"), "{error}");
    assert_eq!(fs::read(images.join("map.png")).unwrap(), replacement_bytes);

    let error = content_images_replace(
        &book_path,
        "images/../book.md",
        &replacement.to_string_lossy(),
    )
    .unwrap_err();
    assert!(error.contains("Invalid image file name"), "{error}");
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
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
