//! Independent acceptance for the Content images authoring-guide mention and
//! the tracked `docs/content-images.md` contract.
//!
//! Pins scope, active-book synchronization, catalog facts, usage-reference
//! forms and exclusions, core-owned directive copy, read-only behavior, and
//! error/empty states in user-facing documentation.

use std::fs;
use std::path::Path;

fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn authoring_guide_points_to_content_images_tab_and_directive_copy() {
    let html = iriebook::engines::help::render_authoring_guide();
    for expected in [
        "<strong>Content images</strong> tab",
        "inspect the active book's <code>images/</code> folder",
        "whether the manuscript or a book satellite references each file",
        "copy its matching <code>[IMAGE: ...]</code> directive",
    ] {
        assert!(
            html.contains(expected),
            "authoring guide must document {expected:?}"
        );
    }
}

#[test]
fn content_images_contract_docs_pin_scope_catalog_usage_copy_and_read_only_behavior() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/content-images.md");
    let docs = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    let docs = collapsed(&docs);
    for expected in [
        "# Content images",
        "sits directly after **Cover designs**",
        "manages only files under the active book folder's `images/` directory",
        "**Active book** selector listing every discovered book in the active library, including translation editions",
        "same active-book selection as the Books list and other book-scoped tabs",
        "With no active book, the tab prompts for a selection and does not read any book files",
        "regular, non-hidden files under `<book folder>/images/`, recursively, ordered by book-relative path",
        "including formats such as SVG whose pixel dimensions are not readable",
        "pixel dimensions when readable (otherwise \"dimensions unavailable\")",
        "cache-busting revision derived from the file modification time",
        "opens the shared zoom/pan image preview dialog when selected",
        "missing `images/` folder is an empty catalog",
        "reported as a storage error instead of being treated as empty",
        "active manuscript or a known book satellite (`blurb.md`, `copyright.txt`)",
        "Google Docs `[IMAGE: ...]` text-directive form",
        "Google Docs escaped punctuation, angle destinations, percent-encoded paths, and reference-style Markdown images",
        "fenced code blocks or inline code is ignored",
        "Remote URLs, embedded data URIs, unsupported schemes, and paths escaping the book folder do not mark local catalog entries as used",
        "Usage is a read-only signal. It does not validate that references exist",
        "core-generated Google Docs directive",
        "Presentation displays and copies the core string; it never assembles the syntax itself",
        "catalog is read-only: it does not create, replace, rename, or delete files",
        "does not edit the manuscript or satellites",
    ] {
        assert!(
            docs.contains(expected),
            "docs/content-images.md must document {expected:?}"
        );
    }
}
