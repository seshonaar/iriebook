use super::*;
use std::cell::RefCell;
use tempfile::TempDir;

#[test]
fn writes_and_replaces_without_leaving_a_temporary_file() {
    let directory = TempDir::new().unwrap();
    let destination = directory.path().join("nested/state.json");

    write(&destination, b"first", None).unwrap();
    assert_eq!(fs::read(&destination).unwrap(), b"first");

    write(&destination, b"second", None).unwrap();
    assert_eq!(fs::read(&destination).unwrap(), b"second");
    assert_eq!(
        fs::read_dir(destination.parent().unwrap()).unwrap().count(),
        1
    );
}

#[test]
fn the_guard_runs_before_and_after_the_parent_exists() {
    let directory = TempDir::new().unwrap();
    let destination = directory.path().join("fresh/state.json");
    let seen = RefCell::new(Vec::new());
    let guard = |path: &Path| {
        seen.borrow_mut()
            .push((path.to_path_buf(), path.parent().unwrap().exists()));
        Ok(())
    };

    write(&destination, b"bytes", Some(&guard)).unwrap();

    assert_eq!(
        seen.into_inner(),
        vec![(destination.clone(), false), (destination, true)]
    );
}

#[test]
fn a_refusing_guard_leaves_the_destination_untouched() {
    let directory = TempDir::new().unwrap();
    let destination = directory.path().join("state.json");
    fs::write(&destination, b"previous").unwrap();
    let guard = |_: &Path| Err(IrieBookError::CoverStorage("refused".into()));

    let error = write(&destination, b"replacement", Some(&guard)).unwrap_err();

    assert!(matches!(error, IrieBookError::CoverStorage(_)));
    assert_eq!(fs::read(&destination).unwrap(), b"previous");
}
