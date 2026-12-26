//! Independent acceptance for content-image discovery, reference indexing, and
//! core-owned Google Docs directive formatting.
//!
//! These rows use real temporary book folders and the public resource/engine
//! seams. They pin the covered filesystem contract (recursive regular
//! non-hidden files, readable dimensions, missing/non-directory handling) and
//! the usage-signal indexes (canonical/Google Docs/reference/angle/percent
//! forms, ignored code, non-local and escaping targets) without checking
//! existence, which remains the publication/sync preflight's job.

use image::{Rgb, RgbImage};
use iriebook::engines::{default_content_image_reference_engine, format_content_image_directive};
use iriebook::resource_access::content_images::{self, CONTENT_IMAGES_FOLDER};
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn write_png(path: &Path, width: u32, height: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    RgbImage::from_pixel(width, height, Rgb([20, 140, 220]))
        .save(path)
        .unwrap();
}

fn write_jpeg(path: &Path, width: u32, height: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    RgbImage::from_pixel(width, height, Rgb([210, 90, 40]))
        .save(path)
        .unwrap();
}

#[test]
fn inventory_lists_regular_non_hidden_files_recursively_with_sorted_facts() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    fs::write(&book, "# Synthetic Book\n").unwrap();
    let images = directory.path().join(CONTENT_IMAGES_FOLDER);
    assert_eq!(CONTENT_IMAGES_FOLDER, "images");

    write_png(&images.join("map.png"), 42, 17);
    write_jpeg(&images.join("nested/photo.jpg"), 31, 23);
    fs::write(
        images.join("vector.svg"),
        "<svg xmlns='http://www.w3.org/2000/svg'/>",
    )
    .unwrap();
    fs::write(images.join("notes.txt"), "not an image").unwrap();
    fs::write(images.join("broken.png"), "corrupt image bytes").unwrap();
    fs::write(images.join(".hidden.png"), "hidden file").unwrap();
    fs::create_dir_all(images.join(".cache")).unwrap();
    fs::write(images.join(".cache/ignored.png"), "hidden folder").unwrap();
    fs::create_dir_all(images.join("empty")).unwrap();

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(images.join("map.png"), images.join("linked-map.png")).unwrap();
        std::os::unix::fs::symlink(images.join("nested"), images.join("linked-folder")).unwrap();
    }

    let entries = content_images::list(&book).unwrap();
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.relative_path.as_str())
            .collect::<Vec<_>>(),
        [
            "images/broken.png",
            "images/map.png",
            "images/nested/photo.jpg",
            "images/notes.txt",
            "images/vector.svg",
        ],
        "only regular non-hidden files are listed recursively in path order"
    );
    let by_path = |path: &str| {
        entries
            .iter()
            .find(|entry| entry.relative_path == path)
            .unwrap_or_else(|| panic!("missing inventory row {path}"))
    };

    let map = by_path("images/map.png");
    assert_eq!((map.width_px, map.height_px), (42, 17));
    assert_eq!(map.path, images.join("map.png"));
    assert_eq!(
        map.byte_size,
        fs::metadata(images.join("map.png")).unwrap().len()
    );
    assert!(
        map.revision.parse::<u64>().is_ok() && map.revision != "0",
        "revision should be a millisecond stamp: {:?}",
        map.revision
    );

    let nested = by_path("images/nested/photo.jpg");
    assert_eq!((nested.width_px, nested.height_px), (31, 23));
    assert_eq!(nested.path, images.join("nested/photo.jpg"));
    for unsupported in ["images/vector.svg", "images/notes.txt", "images/broken.png"] {
        let row = by_path(unsupported);
        assert_eq!(
            (row.width_px, row.height_px),
            (0, 0),
            "{unsupported} is still listed with dimensions unavailable"
        );
        assert_eq!(row.byte_size, fs::metadata(&row.path).unwrap().len());
        assert!(row.revision.parse::<u64>().is_ok());
    }
    assert_eq!(
        by_path("images/vector.svg").byte_size,
        fs::metadata(images.join("vector.svg")).unwrap().len()
    );
    assert_eq!(
        content_images::folder(&book),
        images,
        "inventory folder is the book folder's images/ directory"
    );
}

#[test]
fn inventory_treats_missing_folder_as_empty_and_non_directory_as_storage_error() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    fs::write(&book, "# Synthetic Book\n").unwrap();
    let images = directory.path().join("images");

    assert!(
        content_images::list(&book).unwrap().is_empty(),
        "a missing images folder is an empty catalog"
    );

    fs::write(&images, "not a directory").unwrap();
    let error = content_images::list(&book).unwrap_err().to_string();
    assert!(
        error.contains("not a directory"),
        "non-directory images path must be a storage error: {error}"
    );

    fs::remove_file(&images).unwrap();
    fs::create_dir_all(&images).unwrap();
    assert!(content_images::list(&book).unwrap().is_empty());
}

#[test]
fn reference_engine_indexes_local_authoring_forms_and_ignores_code_and_nonlocal_targets() {
    let content = "\
![Map](images/map.png)
![Again](./images/map.png)
![Old city](<images/old city.png>)
![Encoded](images/another%20one.jpg)
![Chart][chart]
[IMAGE: images/doc.png | Description]{width=60%}
\\[IMAGE: images/escaped.png \\| Escaped\\]\\{height=40%\\}
[IMAGE: images/nested/with space.png]
![Reference angle][space-ref]

[chart]: images/chart.png
[space-ref]: <images/reference space.png>

```markdown
![Fenced](images/fenced.png)
[IMAGE: images/fenced-doc.png]
```

~~~
![Tilde](images/tilde.png)
[IMAGE: images/tilde-doc.png]
~~~

`![Inline](images/inline.png)` and `[IMAGE: images/inline-doc.png]`

![Remote](https://example.com/images/remote.png)
![Protocol](//example.com/images/protocol.png)
![Data](data:image/png;base64,AAAA)
![File](file:///tmp/images/file.png)
![Ftp](ftp://example.com/images/ftp.png)
![Up](../images/escape.png)
![Encoded up](..%2Fimages%2Fencoded-escape.png)
![Absolute](/images/absolute.png)
![Backslash](images\\backslash.png)
![Query](images/query.png?cache=1)
![Missing local](images/missing.png)
";
    let targets = default_content_image_reference_engine()
        .referenced_targets(content)
        .unwrap();
    assert_eq!(
        targets,
        [
            "images/another one.jpg",
            "images/chart.png",
            "images/doc.png",
            "images/escaped.png",
            "images/map.png",
            "images/missing.png",
            "images/nested/with space.png",
            "images/old city.png",
            "images/reference space.png",
        ],
        "local authoring forms are normalized, sorted, deduplicated, and never existence-checked"
    );
}

#[test]
fn directive_formatting_is_the_core_base_google_docs_syntax() {
    assert_eq!(
        format_content_image_directive("images/map.png"),
        "[IMAGE: images/map.png]"
    );
    assert_eq!(
        format_content_image_directive("images/nested/old city.png"),
        "[IMAGE: images/nested/old city.png]"
    );
    assert_eq!(
        format_content_image_directive("images/vector.svg"),
        "[IMAGE: images/vector.svg]"
    );
}
