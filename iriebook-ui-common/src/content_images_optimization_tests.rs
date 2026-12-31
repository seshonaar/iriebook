use super::*;

#[test]
fn import_optimizes_opaque_png_to_jpeg_and_keeps_transparent_png() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let sources = TempDir::new().unwrap();
    let plate = sources.path().join("plate.png");
    write_noisy_png(&plate, 96, 72);
    let plate_size = fs::metadata(&plate).unwrap().len() as usize;
    let sticker = sources.path().join("sticker.png");
    let rgba = image::RgbaImage::from_fn(32, 32, |x, _| {
        image::Rgba([40, 120, 200, if x < 4 { 0 } else { 255 }])
    });
    rgba.save(&sticker).unwrap();
    let sticker_bytes = fs::read(&sticker).unwrap();

    let outcome = content_images_import(
        &book_path,
        &[
            plate.to_string_lossy().into_owned(),
            sticker.to_string_lossy().into_owned(),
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
        vec!["images/plate.jpg", "images/sticker.png"]
    );
    let stored_plate = fs::read(directory.path().join("images/plate.jpg")).unwrap();
    assert!(stored_plate.len() < plate_size);
    assert_eq!(
        image::guess_format(&stored_plate).unwrap(),
        image::ImageFormat::Jpeg
    );
    assert_eq!(
        fs::read(directory.path().join("images/sticker.png")).unwrap(),
        sticker_bytes
    );

    let conflict =
        content_images_import(&book_path, &[plate.to_string_lossy().into_owned()], &[]).unwrap();
    match conflict {
        ContentImageImportOutcome::NeedsDecisions { conflicts } => {
            assert_eq!(conflicts.len(), 1);
            assert_eq!(conflicts[0].file_name, "plate.jpg");
            assert_eq!(conflicts[0].relative_path, "images/plate.jpg");
        }
        other => panic!("expected a conflict on the optimized destination, got {other:?}"),
    }
}

#[test]
fn optimize_all_converts_images_rewrites_references_and_reports_totals() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_noisy_png(&images.join("map.png"), 96, 72);
    write_noisy_png(&images.join("chart.png"), 80, 60);
    write_noisy_png(&images.join("nested/sketch.png"), 70, 50);
    let alpha = image::RgbaImage::from_fn(24, 24, |x, _| {
        image::Rgba([120, 30, 80, if x == 0 { 0 } else { 255 }])
    });
    alpha.save(images.join("alpha.png")).unwrap();
    fs::write(images.join("vector.svg"), "<svg/>").unwrap();
    let manuscript = "# Book\r\n\r\n[IMAGE: images/map.png | The old city]{width=60%}\r\n\r\n![Chart](images/chart.png \"Chart\")\r\n\r\n![Sketch](<images/nested/sketch.png>)\r\n";
    fs::write(&book_path, manuscript).unwrap();
    let blurb_path = directory.path().join("blurb.md");
    let blurb = "[IMAGE: images/map.png | Map]\r\n";
    fs::write(&blurb_path, blurb).unwrap();
    let copyright_path = directory.path().join("copyright.txt");
    let copyright = "![C](images/chart.png)\r\n";
    fs::write(&copyright_path, copyright).unwrap();
    content_images_save_layout(
        &book_path,
        "images/map.png",
        &layout_settings(Some("Map"), Some("60%"), Some("2in"), true),
    )
    .unwrap();
    let before = content_images_state(&book_path).unwrap();
    let before_total: u64 = before
        .images
        .iter()
        .map(|image| image.byte_size as u64)
        .sum();
    let alpha_bytes = fs::read(images.join("alpha.png")).unwrap();
    let svg_bytes = fs::read(images.join("vector.svg")).unwrap();

    let outcome = content_images_optimize(&book_path).unwrap();

    assert_eq!(outcome.optimized, 3);
    assert!(outcome.bytes_after < outcome.bytes_before);
    assert_eq!(outcome.bytes_before as u64, before_total);
    assert_eq!(
        outcome
            .state
            .images
            .iter()
            .map(|image| image.relative_path.as_str())
            .collect::<Vec<_>>(),
        vec![
            "images/alpha.png",
            "images/chart.jpg",
            "images/map.jpg",
            "images/nested/sketch.jpg",
            "images/vector.svg",
        ]
    );
    let after_total: u64 = outcome
        .state
        .images
        .iter()
        .map(|image| image.byte_size as u64)
        .sum();
    assert_eq!(outcome.bytes_after as u64, after_total);
    for old in [
        "images/map.png",
        "images/chart.png",
        "images/nested/sketch.png",
    ] {
        assert!(
            !directory.path().join(old).exists(),
            "{old} must be removed"
        );
    }
    for new in [
        "images/map.jpg",
        "images/chart.jpg",
        "images/nested/sketch.jpg",
    ] {
        let bytes = fs::read(directory.path().join(new)).unwrap();
        assert_eq!(
            image::guess_format(&bytes).unwrap(),
            image::ImageFormat::Jpeg,
            "{new}"
        );
    }
    assert_eq!(fs::read(images.join("alpha.png")).unwrap(), alpha_bytes);
    assert_eq!(fs::read(images.join("vector.svg")).unwrap(), svg_bytes);
    assert_eq!(
        fs::read_to_string(&book_path).unwrap(),
        "# Book\r\n\r\n[IMAGE: images/map.jpg | The old city]{width=60%}\r\n\r\n![Chart](images/chart.jpg \"Chart\")\r\n\r\n![Sketch](<images/nested/sketch.jpg>)\r\n"
    );
    assert_eq!(
        fs::read_to_string(&blurb_path).unwrap(),
        "[IMAGE: images/map.jpg | Map]\r\n"
    );
    assert_eq!(
        fs::read_to_string(&copyright_path).unwrap(),
        "![C](images/chart.jpg)\r\n"
    );
    let map = image_path(&outcome.state, "images/map.jpg");
    assert!(map.used);
    assert_eq!(
        map.layout,
        layout_settings(Some("Map"), Some("60%"), Some("2in"), true)
    );
    assert_eq!(
        map.syntax,
        "[IMAGE: images/map.jpg | Map]{width=60% height=2in .page-break .full-page}"
    );
    let manifest = content_image_store::load_layout_manifest(&book_path).unwrap();
    assert!(manifest.contains_key("images/map.jpg"));
    assert!(!manifest.contains_key("images/map.png"));
    assert!(
        fs::read_dir(&images)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .all(|name| !name.starts_with('.')),
        "optimization leaves no backup or temporary files"
    );

    let rerun = content_images_optimize(&book_path).unwrap();
    assert_eq!(rerun.optimized, 0);
    assert_eq!(rerun.bytes_before, outcome.bytes_after);
    assert_eq!(rerun.bytes_after, outcome.bytes_after);
    assert_eq!(
        fs::read_to_string(&book_path).unwrap(),
        "# Book\r\n\r\n[IMAGE: images/map.jpg | The old city]{width=60%}\r\n\r\n![Chart](images/chart.jpg \"Chart\")\r\n\r\n![Sketch](<images/nested/sketch.jpg>)\r\n"
    );
}

#[test]
fn optimize_all_compresses_large_jpeg_in_place_without_renaming() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_noisy_jpeg(&images.join("photo.jpg"), 160, 120, 100);
    let before = fs::metadata(images.join("photo.jpg")).unwrap().len();

    let outcome = content_images_optimize(&book_path).unwrap();

    assert_eq!(outcome.optimized, 1);
    assert_eq!(
        outcome
            .state
            .images
            .iter()
            .map(|image| image.relative_path.as_str())
            .collect::<Vec<_>>(),
        vec!["images/photo.jpg"]
    );
    let after = fs::metadata(images.join("photo.jpg")).unwrap().len();
    assert!(after < before);
    assert_eq!(
        image::guess_format(&fs::read(images.join("photo.jpg")).unwrap()).unwrap(),
        image::ImageFormat::Jpeg
    );
    let rerun = content_images_optimize(&book_path).unwrap();
    assert_eq!(rerun.optimized, 0);
}

#[test]
fn optimize_all_rejects_destination_collisions_before_any_write() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    let images = directory.path().join("images");
    write_noisy_png(&images.join("plate.png"), 96, 72);
    write_noisy_png(&images.join("other.png"), 80, 60);
    write_jpeg(&images.join("plate.jpg"), 20, 20);
    let manuscript = "![Plate](images/plate.png)\n![Other](images/other.png)\n";
    fs::write(&book_path, manuscript).unwrap();
    content_images_save_layout(
        &book_path,
        "images/plate.png",
        &layout_settings(Some("Plate"), None, None, false),
    )
    .unwrap();
    let plate_bytes = fs::read(images.join("plate.png")).unwrap();
    let plate_jpg_bytes = fs::read(images.join("plate.jpg")).unwrap();
    let other_bytes = fs::read(images.join("other.png")).unwrap();
    let manifest_before = fs::read(directory.path().join("content-images.yaml")).unwrap();

    let error = content_images_optimize(&book_path).unwrap_err();

    assert!(error.contains("already exists"), "{error}");
    assert_eq!(fs::read(images.join("plate.png")).unwrap(), plate_bytes);
    assert_eq!(fs::read(images.join("plate.jpg")).unwrap(), plate_jpg_bytes);
    assert_eq!(fs::read(images.join("other.png")).unwrap(), other_bytes);
    assert_eq!(fs::read_to_string(&book_path).unwrap(), manuscript);
    assert_eq!(
        fs::read(directory.path().join("content-images.yaml")).unwrap(),
        manifest_before
    );
}
