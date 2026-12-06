use super::*;
use iriebook::utilities::cover_starter;
use iriebook::utilities::hash::sha256_hex_bytes;

#[test]
fn resetting_a_design_restores_the_bundled_starter_and_reports_its_digest() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    create_design(workspace, "canonical").unwrap();
    let path = open_design_path(workspace, "canonical").unwrap();
    std::fs::write(&path, b"edited in DesignCraft").unwrap();

    let state = reset_design(workspace, "canonical").unwrap();

    assert_eq!(
        std::fs::read(&path).unwrap(),
        cover_starter::template_bytes()
    );
    let row = state
        .designs
        .iter()
        .find(|row| row.name == "canonical")
        .unwrap();
    assert_eq!(
        row.sha256,
        sha256_hex_bytes(cover_starter::template_bytes())
    );
}

#[test]
fn resetting_a_missing_design_reports_the_missing_code() {
    let root = tempfile::tempdir().unwrap();

    let error = reset_design(root.path(), "absent").unwrap_err();

    assert_eq!(error.code, "missing_design");
}
