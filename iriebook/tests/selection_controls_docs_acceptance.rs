//! Docs/source contract acceptance for the shared selection controls.
//!
//! The native and widget acceptance journeys exercise the behavior at runtime;
//! this contract test pins the documented promises and the single native
//! `<select>` exception in the Markdown editor toolbar overlay.

use std::{
    fs,
    path::{Path, PathBuf},
};

fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn production_tsx_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).expect("read source directory");
    for entry in entries {
        let entry = entry.expect("read source entry");
        let path = entry.path();
        if path.is_dir() {
            production_tsx_files(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("tsx") {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if !name.contains(".test.") {
                out.push(path);
            }
        }
    }
}

#[test]
fn selection_controls_docs_document_portal_scroll_keyboard_and_model_picker() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let docs = collapsed(
        &fs::read_to_string(root.join("docs/selection-controls.md"))
            .expect("read docs/selection-controls.md"),
    );

    for expected in [
        "Choice fields use the shared `Select` control instead of a native `<select>`.",
        "Its menu is rendered outside dialog and pane scroll containers, stays within the viewport, and scrolls internally so every option remains reachable regardless of list length.",
        "Keyboard navigation, typeahead, disabling, labels and empty-value options follow the same behavior everywhere the control is used.",
        "Discovered AI models use the shared searchable `Combobox`.",
        "Filtering and selection happen in one control: typing narrows the discovered models in place, and the list scrolls within the viewport while showing each model identity and optional context window.",
        "The transparent overlay selector in the Markdown editor toolbar remains a native `<select>`",
    ] {
        assert!(
            docs.contains(expected),
            "docs/selection-controls.md must document {expected:?}"
        );
    }
}

#[test]
fn production_components_only_keep_the_documented_native_overlay_select() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let components = root.join("iriebook-tauri-ui/src");
    let mut files = Vec::new();
    production_tsx_files(&components, &mut files);
    let native: Vec<_> = files
        .iter()
        .filter(|path| {
            fs::read_to_string(path)
                .map(|source| source.contains("<select"))
                .unwrap_or(false)
        })
        .map(|path| {
            path.strip_prefix(&root)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();

    assert_eq!(
        native,
        vec!["iriebook-tauri-ui/src/components/editor/MarkdownEditor.tsx".to_string()],
        "every visible select must use the shared control except the documented Markdown editor overlay"
    );
}
