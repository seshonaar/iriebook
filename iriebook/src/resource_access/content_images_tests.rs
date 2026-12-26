use super::*;
use image::{Rgb, RgbImage};
use tempfile::TempDir;

fn write_png(path: &Path, width: u32, height: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    RgbImage::from_pixel(width, height, Rgb([20, 120, 220]))
        .save(path)
        .unwrap();
}

fn book(directory: &TempDir) -> PathBuf {
    directory.path().join("book.md")
}

#[test]
fn missing_images_folder_is_an_empty_catalog() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    fs::write(&book_path, "# Book").unwrap();

    assert!(list(&book_path).unwrap().is_empty());
}

#[test]
fn lists_regular_files_recursively_with_header_facts_and_revision() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    fs::write(&book_path, "# Book").unwrap();
    let images = directory.path().join("images");
    write_png(&images.join("map.png"), 40, 20);
    write_png(&images.join("nested/chart.png"), 30, 35);
    fs::write(images.join("vector.svg"), "<svg/>").unwrap();
    fs::write(images.join(".hidden.png"), "hidden").unwrap();
    fs::create_dir_all(images.join(".cache")).unwrap();
    fs::write(images.join(".cache/ignored.png"), "hidden").unwrap();

    let entries = list(&book_path).unwrap();

    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.relative_path.as_str())
            .collect::<Vec<_>>(),
        vec![
            "images/map.png",
            "images/nested/chart.png",
            "images/vector.svg"
        ]
    );
    let map = &entries[0];
    assert_eq!((map.width_px, map.height_px), (40, 20));
    assert!(map.byte_size > 0);
    assert!(!map.revision.is_empty());
    assert_eq!(map.path, images.join("map.png"));
    let nested = &entries[1];
    assert_eq!((nested.width_px, nested.height_px), (30, 35));
    assert!(nested.path.ends_with("nested/chart.png"));
    let vector = &entries[2];
    assert_eq!((vector.width_px, vector.height_px), (0, 0));
}

#[test]
fn rejects_an_images_path_that_is_not_a_directory() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    fs::write(&book_path, "# Book").unwrap();
    fs::write(directory.path().join("images"), "not a directory").unwrap();

    let error = list(&book_path).unwrap_err();

    assert!(error.to_string().contains("not a directory"), "{error}");
}
