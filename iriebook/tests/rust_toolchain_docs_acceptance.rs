//! Docs contract acceptance for the Rust toolchain minimum required by the
//! refreshed Tauri Specta workspace dependencies.

use std::fs;
use std::path::PathBuf;

fn readme() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../README.md");
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

#[test]
fn readme_states_the_workspace_rust_minimum_toolchain() {
    let readme = readme();
    let toolchain_section = readme
        .split("**Rust Toolchain**")
        .nth(1)
        .expect("README must describe the Rust toolchain prerequisite");
    let section = toolchain_section
        .split("**CachyOS / Arch Linux installer**")
        .next()
        .unwrap();

    assert!(
        section.contains("workspace requires Rust 1.100 or newer"),
        "README Rust toolchain section must state the minimum supported Rust version:\n{section}"
    );
    assert!(
        section.contains("rustup update stable"),
        "README Rust toolchain section must tell contributors to update stable Rust:\n{section}"
    );
}
