use super::*;
use crate::utilities::hash::sha256_hex_bytes;
use std::fs;
use tempfile::TempDir;

fn library() -> (TempDir, CoverDesignLibrary) {
    let root = TempDir::new().unwrap();
    let library = CoverDesignLibrary::new(root.path());
    (root, library)
}

#[test]
fn an_absent_designs_folder_lists_nothing_and_creates_nothing() {
    let (root, library) = library();
    assert!(library.list().unwrap().is_empty());
    assert!(!root.path().join(DESIGNS_DIR).exists());
}

#[test]
fn a_written_design_is_listed_with_its_digest() {
    let (_root, library) = library();
    library.write_new("canonical", b"design bytes").unwrap();

    let listed = library.list().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "canonical");
    assert_eq!(listed[0].sha256, sha256_hex_bytes(b"design bytes"));
    assert_eq!(library.digest("canonical").unwrap(), listed[0].sha256);
    assert!(library.exists("canonical"));
}

#[test]
fn a_written_design_is_never_overwritten() {
    let (_root, library) = library();
    library.write_new("canonical", b"first").unwrap();
    let error = library.write_new("canonical", b"second").unwrap_err();
    assert!(error.to_string().contains("already exists"));
    assert_eq!(
        library.digest("canonical").unwrap(),
        sha256_hex_bytes(b"first")
    );
}

#[test]
fn design_names_are_plain_file_names() {
    let (_root, library) = library();
    for name in [
        "",
        ".",
        "..",
        ".hidden",
        "a/b",
        "a\\b",
        "a:b",
        "trailing.",
        "trailing ",
    ] {
        let error = library.write_new(name, b"bytes").unwrap_err();
        assert!(
            error.to_string().contains("not a plain file name"),
            "{name:?} was accepted: {error}"
        );
    }
}

#[test]
fn missing_designs_are_reported_by_name() {
    let (_root, library) = library();
    let error = library.path("absent").unwrap_err();
    assert!(error.to_string().contains("does not exist"));
    assert!(!library.exists("absent"));
}

#[test]
fn duplicate_copies_bytes_and_refuses_a_taken_name() {
    let (_root, library) = library();
    library.write_new("canonical", b"bytes").unwrap();
    library.duplicate("canonical", "noir").unwrap();

    assert_eq!(
        library.digest("noir").unwrap(),
        library.digest("canonical").unwrap()
    );
    let names: Vec<String> = library
        .list()
        .unwrap()
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(names, vec!["canonical".to_string(), "noir".to_string()]);

    let error = library.duplicate("canonical", "noir").unwrap_err();
    assert!(error.to_string().contains("already exists"));
}

#[test]
fn rename_moves_the_file_and_refuses_a_taken_name() {
    let (root, library) = library();
    library.write_new("canonical", b"bytes").unwrap();
    library.write_new("noir", b"other").unwrap();

    let error = library.rename("canonical", "noir").unwrap_err();
    assert!(error.to_string().contains("already exists"));

    library.rename("canonical", "renamed").unwrap();
    assert!(!root.path().join("designs/canonical.designcraft").exists());
    assert!(root.path().join("designs/renamed.designcraft").is_file());
}

#[test]
fn delete_removes_the_file_and_missing_names_fail() {
    let (root, library) = library();
    library.write_new("canonical", b"bytes").unwrap();
    library.delete("canonical").unwrap();
    assert!(!root.path().join("designs/canonical.designcraft").exists());

    let error = library.delete("canonical").unwrap_err();
    assert!(error.to_string().contains("does not exist"));
}

#[test]
fn replacing_overwrites_the_existing_bytes_and_refuses_a_missing_design() {
    let (_root, library) = library();
    library.write_new("canonical", b"first").unwrap();

    library.replace("canonical", b"second").unwrap();
    assert_eq!(
        library.digest("canonical").unwrap(),
        sha256_hex_bytes(b"second")
    );

    let error = library.replace("absent", b"bytes").unwrap_err();
    assert!(error.to_string().contains("does not exist"));
    assert!(!library.exists("absent"));
}

#[cfg(unix)]
#[test]
fn replacing_never_writes_through_a_symlink() {
    let (root, library) = library();
    let designs = root.path().join(DESIGNS_DIR);
    fs::create_dir_all(&designs).unwrap();
    let real = root.path().join("outside.designcraft");
    fs::write(&real, b"outside").unwrap();
    std::os::unix::fs::symlink(&real, designs.join("linked.designcraft")).unwrap();

    let error = library.replace("linked", b"replacement").unwrap_err();
    assert!(error.to_string().contains("symlink"));
    assert_eq!(fs::read(&real).unwrap(), b"outside");
}

#[test]
fn staging_copies_the_bytes_and_hashes_that_copy() {
    let (root, library) = library();
    library.write_new("canonical", b"design bytes").unwrap();
    let staging = root.path().join("work/stage");

    let staged = library.stage("canonical", &staging).unwrap();
    assert_eq!(fs::read(&staged.path).unwrap(), b"design bytes");
    assert_eq!(staged.sha256, sha256_hex_bytes(b"design bytes"));
    assert_eq!(staged.path, staging.join("canonical.designcraft"));
}

#[test]
fn listing_skips_other_files_and_symlinks() {
    let (root, library) = library();
    let designs = root.path().join(DESIGNS_DIR);
    fs::create_dir_all(&designs).unwrap();
    fs::write(designs.join("real.designcraft"), b"real").unwrap();
    fs::write(designs.join("notes.txt"), b"not a design").unwrap();
    fs::write(designs.join("no-extension"), b"not a design").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        designs.join("real.designcraft"),
        designs.join("linked.designcraft"),
    )
    .unwrap();

    let names: Vec<String> = library
        .list()
        .unwrap()
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(names, vec!["real".to_string()]);
}

#[cfg(unix)]
#[test]
fn a_symlinked_design_is_refused_by_name() {
    let (root, library) = library();
    let designs = root.path().join(DESIGNS_DIR);
    fs::create_dir_all(&designs).unwrap();
    fs::write(designs.join("real.designcraft"), b"real").unwrap();
    std::os::unix::fs::symlink(
        designs.join("real.designcraft"),
        designs.join("linked.designcraft"),
    )
    .unwrap();

    let error = library.path("linked").unwrap_err();
    assert!(error.to_string().contains("symlink"));
}
