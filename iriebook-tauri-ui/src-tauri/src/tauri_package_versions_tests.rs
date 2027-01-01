use std::{collections::BTreeMap, fs, path::PathBuf};

fn major_minor(version: &str) -> String {
    version.split('.').take(2).collect::<Vec<_>>().join(".")
}

fn cargo_versions() -> BTreeMap<String, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock");
    let lock = fs::read_to_string(&path).expect("read workspace Cargo.lock");
    let mut versions = BTreeMap::new();
    let mut name = None;
    for line in lock.lines() {
        if line == "[[package]]" {
            name = None;
        } else if let Some(value) = line.strip_prefix("name = \"") {
            name = value.strip_suffix('"').map(str::to_owned);
        } else if let Some(value) = line.strip_prefix("version = \"")
            && let Some(version) = value.strip_suffix('"')
            && let Some(package) = name.take()
        {
            versions.insert(package, version.to_owned());
        }
    }
    versions
}

fn package_lock_versions() -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../package-lock.json");
    let lock = fs::read_to_string(&path).expect("read npm package-lock.json");
    serde_json::from_str(&lock).expect("parse npm package-lock.json")
}

fn lock_version<'a>(lock: &'a serde_json::Value, package: &str) -> &'a str {
    lock["packages"][format!("node_modules/{package}")]["version"]
        .as_str()
        .unwrap_or_else(|| panic!("package-lock.json must record {package}"))
}

#[test]
fn tauri_npm_packages_match_rust_crate_major_minor_versions() {
    let cargo = cargo_versions();
    let npm = package_lock_versions();
    for (npm_package, rust_crate) in [
        ("@tauri-apps/api", "tauri"),
        ("@tauri-apps/cli", "tauri"),
        ("@tauri-apps/plugin-opener", "tauri-plugin-opener"),
        ("@tauri-apps/plugin-updater", "tauri-plugin-updater"),
    ] {
        let npm_version = lock_version(&npm, npm_package);
        let rust_version = cargo
            .get(rust_crate)
            .unwrap_or_else(|| panic!("Cargo.lock must record {rust_crate}"));
        assert_eq!(
            major_minor(npm_version),
            major_minor(rust_version),
            "{npm_package} {npm_version} must match {rust_crate} {rust_version} major/minor for Tauri build"
        );
    }
}
