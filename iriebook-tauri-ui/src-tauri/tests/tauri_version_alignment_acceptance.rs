//! Independent acceptance for Tauri npm/Rust version alignment: the declared
//! npm package ranges, the npm lockfile packages (including CLI platform
//! binaries) and the workspace Cargo.lock must share major/minor releases so the
//! Tauri build does not refuse to start, and the UI README must document it.
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

/// npm package -> Rust crate in the workspace Cargo.lock.
const PACKAGES: [(&str, &str); 4] = [
    ("@tauri-apps/api", "tauri"),
    ("@tauri-apps/cli", "tauri"),
    ("@tauri-apps/plugin-opener", "tauri-plugin-opener"),
    ("@tauri-apps/plugin-updater", "tauri-plugin-updater"),
];

fn tauri_ui_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("src-tauri has a parent UI directory")
        .to_path_buf()
}

fn workspace_root() -> PathBuf {
    tauri_ui_root()
        .parent()
        .expect("UI directory has a workspace parent")
        .to_path_buf()
}

fn read(path: &PathBuf) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn cargo_versions() -> BTreeMap<String, String> {
    let lock = read(&workspace_root().join("Cargo.lock"));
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

fn major_minor(version: &str) -> (u64, u64) {
    let mut parts = version.split('.');
    let major = parts
        .next()
        .and_then(|part| part.parse().ok())
        .unwrap_or_else(|| panic!("version {version} has a numeric major"));
    let minor = parts
        .next()
        .and_then(|part| part.parse().ok())
        .unwrap_or_else(|| panic!("version {version} has a numeric minor"));
    (major, minor)
}

/// A declared dependency range must pin at least major.minor; an open `^2`
/// lets npm drift to another Tauri minor that the Tauri CLI refuses to build.
fn declared_major_minor(range: &str, package: &str) -> (u64, u64) {
    let version = range
        .strip_prefix('^')
        .or_else(|| range.strip_prefix('~'))
        .unwrap_or(range);
    let components = version.split('.').collect::<Vec<_>>();
    assert!(
        components.len() >= 3
            && components.iter().all(|component| !component.is_empty()
                && component
                    .chars()
                    .all(|character| character.is_ascii_digit())),
        "{package} declaration {range:?} must name a major.minor.patch version, not drift"
    );
    major_minor(version)
}

#[test]
fn tauri_npm_packages_and_lockfiles_align_with_rust_crates() {
    let root = tauri_ui_root();
    let manifest: serde_json::Value =
        serde_json::from_str(&read(&root.join("package.json"))).expect("parse package.json");
    let lock: serde_json::Value = serde_json::from_str(&read(&root.join("package-lock.json")))
        .expect("parse package-lock.json");
    let cargo = cargo_versions();
    let root_package = &lock["packages"][""];

    for (npm_package, rust_crate) in PACKAGES {
        let rust_version = cargo
            .get(rust_crate)
            .unwrap_or_else(|| panic!("Cargo.lock must record {rust_crate}"));
        let expected = major_minor(rust_version);

        let declared = manifest["dependencies"][npm_package]
            .as_str()
            .or_else(|| manifest["devDependencies"][npm_package].as_str())
            .unwrap_or_else(|| panic!("package.json must declare {npm_package}"));
        assert_eq!(
            declared_major_minor(declared, npm_package),
            expected,
            "{npm_package} declaration {declared} must match {rust_crate} {rust_version}"
        );

        let locked_declared = root_package["dependencies"][npm_package]
            .as_str()
            .or_else(|| root_package["devDependencies"][npm_package].as_str())
            .unwrap_or_else(|| panic!("package-lock.json root must declare {npm_package}"));
        assert_eq!(
            locked_declared, declared,
            "package-lock.json root declaration for {npm_package} must match package.json"
        );

        let locked_version = lock["packages"][format!("node_modules/{npm_package}")]["version"]
            .as_str()
            .unwrap_or_else(|| panic!("package-lock.json must record {npm_package}"));
        assert_eq!(
            major_minor(locked_version),
            expected,
            "locked {npm_package} {locked_version} must match {rust_crate} {rust_version}"
        );
    }

    let cli_version = lock["packages"]["node_modules/@tauri-apps/cli"]["version"]
        .as_str()
        .expect("package-lock.json records @tauri-apps/cli");
    let mut platform_packages = 0;
    for (path, entry) in lock["packages"]
        .as_object()
        .expect("package-lock.json packages is an object")
    {
        let Some(name) = path.strip_prefix("node_modules/@tauri-apps/cli-") else {
            continue;
        };
        assert!(
            !name.contains('/'),
            "unexpected nested CLI package path {path}"
        );
        assert_eq!(
            entry["version"].as_str(),
            Some(cli_version),
            "CLI platform binary {path} must match @tauri-apps/cli {cli_version}"
        );
        platform_packages += 1;
    }
    assert!(
        platform_packages >= 1,
        "package-lock.json must record the CLI platform binaries"
    );
}

#[test]
fn ui_readme_documents_npm_and_rust_version_alignment() {
    let readme = read(&tauri_ui_root().join("README.md"));
    let normalized = readme.split_whitespace().collect::<Vec<_>>().join(" ");
    for expected in [
        "The Tauri CLI refuses to build when the npm Tauri packages and Rust crates are on different major/minor releases.",
        "Keep `@tauri-apps/api`, `@tauri-apps/cli` and the `@tauri-apps/plugin-*` packages aligned with their `tauri` and `tauri-plugin-*` crate versions in the workspace `Cargo.lock` whenever dependencies are refreshed.",
    ] {
        assert!(
            normalized.contains(expected),
            "README must document the version alignment contract: {expected:?}"
        );
    }
}
