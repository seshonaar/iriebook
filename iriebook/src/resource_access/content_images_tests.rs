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

#[test]
fn resolves_only_safe_catalog_paths() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);

    let nested = resolve_relative(&book_path, "images/nested/chart.png").unwrap();
    assert_eq!(nested, directory.path().join("images/nested/chart.png"));

    for invalid in [
        "chart.png",
        "/images/chart.png",
        "images",
        "images/",
        "images//chart.png",
        "images/../book.md",
        "images/nested/../../book.md",
        "images/.hidden.png",
        "images/.cache/chart.png",
        "images/nested\\chart.png",
        "images/bad\nname.png",
    ] {
        assert!(
            resolve_relative(&book_path, invalid).is_err(),
            "expected {invalid:?} to be rejected"
        );
    }
}

#[test]
fn validates_file_names_and_supported_import_formats() {
    for valid in ["map.png", "nested name.jpeg", "Chart.JPG", "vector.svg"] {
        assert!(
            validate_file_name(valid).is_ok(),
            "expected {valid:?} valid"
        );
    }
    for invalid in [
        "",
        "   ",
        ".",
        "..",
        ".hidden.png",
        "folder/map.png",
        "folder\\map.png",
        "map\0.png",
        "map\n.png",
    ] {
        assert!(
            validate_file_name(invalid).is_err(),
            "expected {invalid:?} rejected"
        );
    }

    for supported in [
        "map.png",
        "photo.jpg",
        "photo.jpeg",
        "PHOTO.JPEG",
        "mixed.PnG",
    ] {
        assert!(
            is_supported_import_path(Path::new(supported)),
            "expected {supported:?} supported"
        );
    }
    for unsupported in ["vector.svg", "cover.gif", "map.webp", "map", ".png"] {
        assert!(
            !is_supported_import_path(Path::new(unsupported)),
            "expected {unsupported:?} unsupported"
        );
    }
}

#[test]
fn copies_replaces_renames_and_removes_files_without_leaving_temporary_entries() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    fs::write(&book_path, "# Book").unwrap();
    let sources = TempDir::new().unwrap();
    let first = sources.path().join("first.png");
    let second = sources.path().join("second.png");
    fs::write(&first, b"first bytes").unwrap();
    fs::write(&second, b"second bytes").unwrap();

    let images = ensure_images_folder(&book_path).unwrap();
    assert!(images.is_dir());
    let destination = images.join("map.png");
    copy_contents(&first, &destination).unwrap();
    assert_eq!(fs::read(&destination).unwrap(), b"first bytes");
    copy_contents(&second, &destination).unwrap();
    assert_eq!(fs::read(&destination).unwrap(), b"second bytes");

    let renamed = images.join("atlas.png");
    rename_path(&destination, &renamed).unwrap();
    assert!(!destination.exists());
    assert_eq!(fs::read(&renamed).unwrap(), b"second bytes");

    remove_path(&renamed).unwrap();
    assert!(!renamed.exists());
    let leftovers = fs::read_dir(&images)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with('.'))
        .collect::<Vec<_>>();
    assert!(leftovers.is_empty(), "leftovers: {leftovers:?}");

    fs::remove_dir(&images).unwrap();
    fs::write(&images, "not a directory").unwrap();
    let error = ensure_images_folder(&book_path).unwrap_err();
    assert!(error.to_string().contains("not a directory"), "{error}");
}

fn layout(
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

#[test]
fn missing_layout_manifest_is_empty_and_saving_round_trips_sparse_entries() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    fs::write(&book_path, "# Book").unwrap();

    assert!(load_layout_manifest(&book_path).unwrap().is_empty());
    assert!(!manifest_path(&book_path).exists());

    let entries = BTreeMap::from([
        (
            "images/map.png".to_string(),
            layout(Some("The old city"), Some("60%"), Some("2in"), true),
        ),
        (
            "images/nested/chart.jpg".to_string(),
            layout(None, Some("50%"), None, false),
        ),
    ]);
    save_layout_manifest(&book_path, &entries).unwrap();

    let manifest = manifest_path(&book_path);
    assert!(manifest.is_file());
    let yaml = fs::read_to_string(&manifest).unwrap();
    assert!(yaml.contains("version: 1"));
    assert!(yaml.contains("images/map.png"));
    assert_eq!(load_layout_manifest(&book_path).unwrap(), entries);

    let leftovers = fs::read_dir(directory.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with('.'))
        .collect::<Vec<_>>();
    assert!(leftovers.is_empty(), "leftovers: {leftovers:?}");

    save_layout_manifest(&book_path, &BTreeMap::new()).unwrap();
    assert!(!manifest.exists());
}

#[test]
fn manifest_rejects_invalid_yaml_paths_and_non_regular_files() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    fs::write(&book_path, "# Book").unwrap();
    let manifest = manifest_path(&book_path);
    let valid = BTreeMap::from([(
        "images/map.png".to_string(),
        layout(Some("Map"), None, None, false),
    )]);

    let invalid_path = BTreeMap::from([(
        "images/../book.md".to_string(),
        layout(Some("Escape"), None, None, false),
    )]);
    let error = save_layout_manifest(&book_path, &invalid_path).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Invalid content-images manifest image path"),
        "{error}"
    );
    assert!(!manifest.exists());

    fs::write(&manifest, "version: 2\nimages: {}\n").unwrap();
    let error = load_layout_manifest(&book_path).unwrap_err();
    assert!(error.to_string().contains("version 1"), "{error}");
    save_layout_manifest(&book_path, &valid).unwrap();

    fs::remove_file(&manifest).unwrap();
    fs::create_dir(&manifest).unwrap();
    let error = load_layout_manifest(&book_path).unwrap_err();
    assert!(error.to_string().contains("not a regular file"), "{error}");
    let error = save_layout_manifest(&book_path, &valid).unwrap_err();
    assert!(error.to_string().contains("not a regular file"), "{error}");
    let error = save_layout_manifest(&book_path, &BTreeMap::new()).unwrap_err();
    assert!(error.to_string().contains("not a regular file"), "{error}");
}

#[test]
#[cfg(unix)]
fn manifest_refuses_symlinks() {
    let directory = TempDir::new().unwrap();
    let book_path = book(&directory);
    fs::write(&book_path, "# Book").unwrap();
    let outside = directory.path().join("outside.yaml");
    fs::write(&outside, "version: 1\nimages: {}\n").unwrap();
    let manifest = manifest_path(&book_path);
    std::os::unix::fs::symlink(&outside, &manifest).unwrap();

    let error = load_layout_manifest(&book_path).unwrap_err();
    assert!(error.to_string().contains("not a regular file"), "{error}");
    let entries = BTreeMap::from([(
        "images/map.png".to_string(),
        layout(Some("Map"), None, None, false),
    )]);
    let error = save_layout_manifest(&book_path, &entries).unwrap_err();
    assert!(error.to_string().contains("not a regular file"), "{error}");
    assert_eq!(
        fs::read_to_string(&outside).unwrap(),
        "version: 1\nimages: {}\n"
    );
}
