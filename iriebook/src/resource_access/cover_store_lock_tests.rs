use super::*;

fn book(directory: &tempfile::TempDir) -> PathBuf {
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    book
}

#[test]
fn a_held_writer_lock_is_refused_without_waiting() {
    let directory = tempfile::TempDir::new().unwrap();
    let book = book(&directory);
    let _held = lock_cover_store(&book).unwrap();
    let started = std::time::Instant::now();

    let error = lock_cover_store(&book).unwrap_err();

    assert!(error.to_string().contains("another operation"));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(1),
        "try_lock must not block while another writer holds the lock"
    );
}

#[test]
fn leaving_writer_scope_releases_the_lock_even_with_a_duplicated_descriptor() {
    let directory = tempfile::TempDir::new().unwrap();
    let book = book(&directory);
    let guard = lock_cover_store(&book).unwrap();
    let inherited = guard.0.try_clone().unwrap();
    drop(guard);

    let next = lock_cover_store(&book);
    assert!(
        next.is_ok(),
        "writer scope must explicitly unlock before closing its descriptor: {:?}",
        next.err()
    );
    drop(inherited);
}

#[test]
fn first_write_creates_local_ignore_rules_once() {
    let directory = tempfile::TempDir::new().unwrap();
    let book = book(&directory);

    ensure_cover_store(&book).unwrap();
    let path = cover_root(&book).join(".gitignore");
    let first = std::fs::read_to_string(&path).unwrap();
    for rule in [
        ".write.lock",
        ".tmp-*",
        "**/.tmp-*",
        ".*.tmp-*",
        "exports/",
        "previews/",
        "stages/",
    ] {
        assert!(
            first.lines().any(|line| line == rule),
            "missing rule {rule}"
        );
    }

    ensure_cover_store(&book).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), first);
}

#[cfg(unix)]
#[test]
fn a_symlinked_lock_file_is_refused() {
    use std::os::unix::fs::symlink;

    let directory = tempfile::TempDir::new().unwrap();
    let book = book(&directory);
    let root = cover_root(&book);
    std::fs::create_dir_all(&root).unwrap();
    let outside = directory.path().join("outside.lock");
    std::fs::write(&outside, b"not a cover lock").unwrap();
    symlink(&outside, root.join(".write.lock")).unwrap();

    let error = lock_cover_store(&book).unwrap_err();
    assert!(error.to_string().contains("regular file"));
}
