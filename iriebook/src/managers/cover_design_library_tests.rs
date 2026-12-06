use super::*;
use crate::resource_access::cover_design_usage::CoverDesignUsageProvider;
use crate::utilities::cover_starter;
use std::collections::BTreeMap;
use std::path::PathBuf;
use tempfile::TempDir;

#[derive(Default)]
struct FakeUsage {
    used: BTreeMap<String, usize>,
}

impl CoverDesignUsageProvider for FakeUsage {
    fn used_by(&self, design: &str) -> Vec<PathBuf> {
        let count = self.used.get(design).copied().unwrap_or(0);
        (0..count)
            .map(|index| PathBuf::from(format!("/books/{design}-{index}")))
            .collect()
    }
}

fn manager(used: &[(&str, usize)]) -> (TempDir, CoverDesignLibraryManager) {
    let root = TempDir::new().unwrap();
    let mut usage = FakeUsage::default();
    for (name, count) in used {
        usage.used.insert((*name).to_string(), *count);
    }
    let library = CoverDesignLibrary::new(root.path());
    (
        root,
        CoverDesignLibraryManager::new(library, Arc::new(usage)),
    )
}

#[test]
fn creating_from_the_starter_writes_the_bundled_bytes() {
    let (_root, manager) = manager(&[]);
    manager.create_from_starter("canonical").unwrap();
    let name = manager.list().unwrap()[0].name.clone();
    assert_eq!(name, "canonical");
    let path = manager.library().path("canonical").unwrap();
    assert_eq!(
        std::fs::read(path).unwrap(),
        cover_starter::template_bytes()
    );
}

#[test]
fn creating_an_existing_design_is_refused_with_its_code() {
    let (_root, manager) = manager(&[]);
    manager.create_from_starter("canonical").unwrap();
    let error = manager.create_from_starter("canonical").unwrap_err();
    assert_eq!(error.code(), "design_exists");
}

#[test]
fn resetting_a_design_restores_the_bundled_starter_bytes() {
    let (_root, manager) = manager(&[]);
    manager.create_from_starter("canonical").unwrap();
    let path = manager.library().path("canonical").unwrap();
    std::fs::write(&path, b"edited in DesignCraft").unwrap();

    manager.reset_to_default("canonical").unwrap();
    assert_eq!(
        std::fs::read(&path).unwrap(),
        cover_starter::template_bytes()
    );
    assert_eq!(manager.list().unwrap()[0].name, "canonical");
}

#[test]
fn resetting_a_missing_design_reports_the_missing_code() {
    let (_root, manager) = manager(&[]);
    assert_eq!(
        manager.reset_to_default("absent").unwrap_err().code(),
        "missing_design"
    );
}

#[test]
fn duplicate_and_rename_refuse_an_existing_target() {
    let (_root, manager) = manager(&[]);
    manager.create_from_starter("canonical").unwrap();
    manager.duplicate("canonical", "noir").unwrap();
    assert_eq!(
        manager.duplicate("canonical", "noir").unwrap_err().code(),
        "design_exists"
    );
    assert_eq!(
        manager.rename("noir", "canonical").unwrap_err().code(),
        "design_exists"
    );
}

#[test]
fn a_design_in_use_cannot_be_renamed_or_deleted() {
    let (_root, manager) = manager(&[("canonical", 2)]);
    manager.create_from_starter("canonical").unwrap();

    let error = manager.rename("canonical", "renamed").unwrap_err();
    assert_eq!(error.code(), "design_in_use");
    assert!(error.to_string().contains("2 book(s)"));

    assert_eq!(
        manager.delete("canonical").unwrap_err().code(),
        "design_in_use"
    );
    assert!(manager.library().exists("canonical"));
}

#[test]
fn an_unused_design_can_be_renamed_and_deleted() {
    let (_root, manager) = manager(&[]);
    manager.create_from_starter("canonical").unwrap();
    manager.rename("canonical", "renamed").unwrap();
    assert!(manager.library().exists("renamed"));
    manager.delete("renamed").unwrap();
    assert!(manager.list().unwrap().is_empty());
}

#[test]
fn missing_designs_report_the_missing_code() {
    let (_root, manager) = manager(&[]);
    assert_eq!(
        manager.delete("absent").unwrap_err().code(),
        "missing_design"
    );
    assert_eq!(
        manager.rename("absent", "other").unwrap_err().code(),
        "missing_design"
    );
}

#[test]
fn unusable_names_report_an_invalid_design() {
    let (_root, manager) = manager(&[]);
    let error = manager.create_from_starter("not/a/name").unwrap_err();
    assert_eq!(error.code(), "invalid_design");
}
