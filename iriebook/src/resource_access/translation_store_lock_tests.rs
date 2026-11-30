use super::lock;

#[test]
fn a_held_writer_lock_is_reported_without_waiting() {
    let folder = tempfile::tempdir().unwrap();
    let _held = lock(folder.path()).unwrap();
    let started = std::time::Instant::now();
    let next = lock(folder.path());
    assert!(next.is_err(), "a held writer lock must be refused");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(1),
        "try_lock must not block while another writer holds the lock"
    );
}

#[test]
fn leaving_writer_scope_releases_lock_even_with_a_duplicated_descriptor() {
    let folder = tempfile::tempdir().unwrap();
    let guard = lock(folder.path()).unwrap();
    // dup and fork share the same open-file description on Linux. A concurrent
    // process spawn can temporarily retain it even with close-on-exec enabled.
    let inherited = guard.0.try_clone().unwrap();
    drop(guard);
    let next = lock(folder.path());
    assert!(
        next.is_ok(),
        "Writer scope must explicitly unlock before closing its descriptor"
    );
    drop(inherited);
}
