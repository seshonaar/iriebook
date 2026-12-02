//! Acceptance for the workspace design storage contract.
//!
//! These rows are CLI-free and run with the normal suite. They pin the
//! explicit-workspace, naming, atomic-write, staging, and missing-design
//! behaviour that the ui-common lifecycle seam will build on. Association,
//! usage, and panel rows are added when that seam compiles.
//!
//! Contract: `docs/cover-design-library.md` (`ab0b931` / `760a4b0`).

use iriebook::resource_access::design_library::{CoverDesignLibrary, DESIGNS_DIR};
use iriebook::utilities::hash::sha256_hex_bytes;
use std::fs;
use tempfile::TempDir;

fn library(root: &std::path::Path) -> CoverDesignLibrary {
    CoverDesignLibrary::new(root)
}

/// A lone book's workspace is its own folder: designs/ sits beside it.
#[test]
fn l2a_a_lone_book_workspace_is_the_explicit_folder() {
    let root = TempDir::new().unwrap();
    let lone = root.path().join("lone");
    fs::create_dir_all(&lone).unwrap();
    fs::write(lone.join("manuscript.md"), "# One\n").unwrap();

    let library = library(&lone);
    library.write_new("canonical", b"design bytes").unwrap();

    assert_eq!(
        library.path("canonical").unwrap(),
        lone.join(DESIGNS_DIR).join("canonical.designcraft")
    );
    let listed = library.list().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "canonical");
    assert_eq!(listed[0].sha256, sha256_hex_bytes(b"design bytes"));

    // The parent was never consulted or populated.
    assert!(!root.path().join(DESIGNS_DIR).exists());
}

/// A nested book does not walk to an ancestor workspace; absence is by name.
#[test]
fn l2b_storage_never_guesses_an_ancestor_workspace() {
    let root = TempDir::new().unwrap();
    let workspace = library(root.path());
    workspace.write_new("canonical", b"design bytes").unwrap();

    let nested = root.path().join("series/book-a");
    fs::create_dir_all(&nested).unwrap();
    let nested_library = library(&nested);

    assert!(nested_library.list().unwrap().is_empty());
    assert!(!nested_library.exists("canonical"));
    let error = nested_library.path("canonical").unwrap_err();
    assert!(error.to_string().contains("does not exist"), "{error}");
}

/// Design names are plain file stems and are never overwritten.
#[test]
fn l3_names_are_unique_and_never_overwritten() {
    let root = TempDir::new().unwrap();
    let library = library(root.path());
    library.write_new("canonical", b"first").unwrap();
    let first_digest = library.digest("canonical").unwrap();

    let error = library.write_new("canonical", b"second").unwrap_err();
    assert!(error.to_string().contains("already exists"), "{error}");
    assert_eq!(library.digest("canonical").unwrap(), first_digest);

    library.duplicate("canonical", "noir").unwrap();
    let error = library.duplicate("canonical", "noir").unwrap_err();
    assert!(error.to_string().contains("already exists"), "{error}");
    let error = library.rename("canonical", "noir").unwrap_err();
    assert!(error.to_string().contains("already exists"), "{error}");
    assert_eq!(library.digest("canonical").unwrap(), first_digest);

    library.rename("canonical", "renamed").unwrap();
    assert!(!library.exists("canonical"));
    assert!(library.exists("renamed"));
    assert_eq!(library.digest("renamed").unwrap(), first_digest);

    for name in ["", ".", "..", ".hidden", "a/b", "a\\b", "trailing."] {
        let error = library.write_new(name, b"bytes").unwrap_err();
        assert!(
            error.to_string().contains("not a plain file name"),
            "{name:?} was accepted: {error}"
        );
    }
}

/// Writes leave no temporary file, and a staged digest belongs to the staged bytes.
#[test]
fn l5_writes_are_atomic_and_staging_hashes_the_staged_copy() {
    let root = TempDir::new().unwrap();
    let library = library(root.path());
    library.write_new("canonical", b"design bytes").unwrap();

    let leftovers: Vec<String> = fs::read_dir(root.path().join(DESIGNS_DIR))
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| name.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "atomic write left {leftovers:?}");

    let staging = root.path().join("work/stage");
    let staged = library.stage("canonical", &staging).unwrap();
    assert_eq!(fs::read(&staged.path).unwrap(), b"design bytes");
    assert_eq!(staged.sha256, sha256_hex_bytes(b"design bytes"));
    assert_eq!(staged.path, staging.join("canonical.designcraft"));

    // An edit after staging cannot pair the new bytes with the old digest: the
    // staged copy and its digest stay together.
    fs::write(library.path("canonical").unwrap(), b"edited bytes").unwrap();
    assert_eq!(fs::read(&staged.path).unwrap(), b"design bytes");
    assert_eq!(staged.sha256, sha256_hex_bytes(b"design bytes"));

    let restaged = library.stage("canonical", &staging).unwrap();
    assert_eq!(restaged.sha256, sha256_hex_bytes(b"edited bytes"));
    assert_eq!(fs::read(&restaged.path).unwrap(), b"edited bytes");
}

#[cfg(unix)]
#[test]
fn l5_symlinked_designs_are_refused() {
    let root = TempDir::new().unwrap();
    let library = library(root.path());
    library.write_new("real", b"design bytes").unwrap();
    std::os::unix::fs::symlink(
        root.path().join(DESIGNS_DIR).join("real.designcraft"),
        root.path().join(DESIGNS_DIR).join("linked.designcraft"),
    )
    .unwrap();

    let names: Vec<String> = library
        .list()
        .unwrap()
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(names, vec!["real".to_string()]);
    let error = library.path("linked").unwrap_err();
    assert!(error.to_string().contains("symlink"), "{error}");
}

/// Missing designs are reported by name, never substituted.
#[test]
fn l6_storage_reports_a_missing_design_by_name() {
    let root = TempDir::new().unwrap();
    let library = library(root.path());
    assert!(!library.exists("absent"));
    assert!(library.list().unwrap().is_empty());

    for error in [
        library.path("absent").unwrap_err(),
        library.digest("absent").unwrap_err(),
        library.delete("absent").unwrap_err(),
    ] {
        assert!(error.to_string().contains("does not exist"), "{error}");
    }
}
