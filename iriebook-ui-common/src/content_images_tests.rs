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
