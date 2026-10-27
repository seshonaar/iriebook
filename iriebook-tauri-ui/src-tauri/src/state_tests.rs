use super::AppStateHolder;
use std::{path::PathBuf, sync::Arc};

#[test]
fn refreshing_the_same_library_keeps_manager_ownership() {
    let holder = AppStateHolder::new();
    let path = PathBuf::from("/library");
    holder.initialize(path.clone());
    let first = holder.get().unwrap();
    holder.initialize(path);
    assert!(Arc::ptr_eq(&first, &holder.get().unwrap()));
}

#[test]
fn switching_libraries_replaces_the_state() {
    let holder = AppStateHolder::new();
    holder.initialize(PathBuf::from("/one"));
    let first = holder.get().unwrap();
    holder.initialize(PathBuf::from("/two"));
    assert!(!Arc::ptr_eq(&first, &holder.get().unwrap()));
}
