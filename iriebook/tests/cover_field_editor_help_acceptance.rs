//! Independent acceptance for the user-facing authoring guide and the tracked
//! contract docs covering the Cover fields editor formatting toggles.
//!
//! Pins the documented toggle invariant, exact sparse uppercase storage, and
//! default omission alongside the UI/core acceptance rows.

use std::fs;
use std::path::Path;

fn docs_text(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs")
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

#[test]
fn authoring_guide_documents_cover_field_editor_and_formatting_toggles() {
    let html = iriebook::engines::help::render_authoring_guide();
    for expected in [
        "Cover fields",
        "read-only single-line previews",
        "pencil popup in <strong>Cover fields</strong> has <strong>Markdown</strong> and <strong>Uppercase</strong> switches",
        "<code>markdown</code> and an exact field-level <code>style.text-transform</code> such as <code>uppercase</code>",
        "Only <code>Blurb</code> starts with Markdown on.",
        "Enabling Uppercase also enables Markdown, and Uppercase stays active only while Markdown stays on; turning Uppercase off leaves Markdown on.",
        "Leave a standard value blank to restore its default.",
        "add a custom row in <strong>Cover fields</strong>",
        "fields with markdown off keep tags literal.",
    ] {
        assert!(
            html.contains(expected),
            "authoring guide must document {expected:?}"
        );
    }
}

#[test]
fn contract_docs_document_toggle_invariant_exact_storage_and_default_omission() {
    let covers = docs_text("designcraft-covers.md");
    for expected in [
        "**Markdown** and **Uppercase** switches",
        "Only `Blurb` defaults to Markdown on",
        "Uppercase is a full-field style stored",
        "`style.text-transform: uppercase`",
        "never a boolean",
        "Enabling Uppercase also",
        "enables Markdown.",
        "turning Markdown off leaves the field literal",
        "turning Uppercase off leaves",
        "Markdown on.",
        "Default values and default formatting",
        "are never written to `cover.yaml`.",
        "Invalid rows fail `invalid_cover_fields`",
        "Hand-edited `lowercase` or `capitalize` transforms remain",
    ] {
        assert!(
            covers.contains(expected),
            "docs/designcraft-covers.md must document {expected:?}"
        );
    }

    let storage = docs_text("designcraft-cover-storage-format.md");
    for expected in [
        "values plus Markdown and Uppercase toggles",
        "`style.text-transform: uppercase` value and enables markdown",
        "off leaves markdown on, and turning markdown off falls back to literal",
        "formatting choices sparsely while",
        "preserving unrelated style properties",
        "blank standard row removes its",
        "override instead of persisting the default.",
    ] {
        assert!(
            storage.contains(expected),
            "docs/designcraft-cover-storage-format.md must document {expected:?}"
        );
    }

    let templates = docs_text("templates/README.md");
    for expected in [
        "**Markdown** and **Uppercase** switches",
        "Only `Blurb` defaults to Markdown on",
        "Enabling Uppercase enables",
        "stores the full-field `style.text-transform: uppercase` value",
        "turning Uppercase off leaves Markdown on, while turning Markdown off makes the",
        "field literal",
        "copying those defaults into `cover.yaml`",
        "values and formatting choices sparsely",
    ] {
        assert!(
            templates.contains(expected),
            "docs/templates/README.md must document {expected:?}"
        );
    }
}
