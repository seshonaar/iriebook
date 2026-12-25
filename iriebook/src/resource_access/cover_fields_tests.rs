use super::*;
use crate::utilities::cover_field_config::parse_cover_fields;
use tempfile::TempDir;

fn book(directory: &TempDir) -> PathBuf {
    let path = directory.path().join("book.md");
    fs::write(&path, "# Book").unwrap();
    path
}

#[test]
fn a_missing_file_is_an_empty_bag() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);

    assert!(load(&book).unwrap().is_empty());
}

#[test]
fn save_replaces_the_file_and_loads_multiline_values() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let fields = parse_cover_fields(
        "Tagline: |\n  A night that does not end\n  and a morning that never comes\nVolume: Cartea I\nTitle:\n  style:\n    text-transform: uppercase\n",
    )
    .unwrap();

    save(&book, &fields).unwrap();

    assert_eq!(load(&book).unwrap(), fields);
    let text = fs::read_to_string(path(&book)).unwrap();
    assert!(text.contains("Tagline: |"));
    assert!(text.contains("text-transform: uppercase"));
}

#[test]
fn an_invalid_file_stays_unreadable_until_it_is_fixed() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    fs::write(path(&book), "ISBNBarcode: override.png\n").unwrap();

    let error = load(&book).unwrap_err().to_string();
    assert!(error.contains("reserved"), "{error}");

    save(&book, &parse_cover_fields("Tagline: Night\n").unwrap()).unwrap();
    assert_eq!(
        load(&book)
            .unwrap()
            .get("Tagline")
            .and_then(|entry| entry.value.as_deref()),
        Some("Night")
    );
}

#[test]
#[cfg(unix)]
fn a_symlinked_cover_yaml_is_refused() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let outside = directory.path().join("elsewhere.yaml");
    fs::write(&outside, "Tagline: Night\n").unwrap();
    std::os::unix::fs::symlink(&outside, path(&book)).unwrap();

    let error = load(&book).unwrap_err().to_string();
    assert!(error.contains("symlink"), "{error}");
}
