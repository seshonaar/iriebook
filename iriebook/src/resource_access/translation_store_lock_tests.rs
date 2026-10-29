use super::lock;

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
