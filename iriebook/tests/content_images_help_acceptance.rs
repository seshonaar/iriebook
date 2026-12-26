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
        "Use <strong>Edit attributes</strong> to set a description, width, height, page break, or page anchor through structured fields",
        "IrieBook saves those choices in the book's <code>content-images.yaml</code> and regenerates the copyable directive (including <code>.page-break</code> when selected) without rewriting existing manuscript text",
        "Add <code>.page-break</code> inside the attribute block",
        "to place the image alone on its own page in PDF output: it is centered horizontally and vertically by default, with a page break before and after",
        "To position a <code>.page-break</code> image block (image plus caption) on its PDF page, add an anchor in the same attribute block",
        "<code>center</code> is the default. The whole block sits at that position within the printable page area, and the caption follows the horizontal anchor",
        "Anchors apply only with <code>.page-break</code> and are ignored by EPUB",
        "A standalone image with a description keeps its caption on that page; text around an inline directive is split before and after it",
        "EPUB is reflowable, so it ignores <code>.page-break</code>",
        "Without explicit width or height, PDF images scale uniformly to fit the printable page area without enlarging beyond their natural size",
        "Explicit <code>width</code> and <code>height</code> are respected; percentages are relative to the printable page width or height",
        "<code>.page-break</code> with optional <code>anchor=top-left</code> to place the image alone on a PDF page",
        "import PNG or JPEG images",
        "replace an image's contents in place",
        "rename a file, or delete it",
        "renaming and deleting never rewrite manuscript references",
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
        "including any saved layout choices",
        "Presentation displays and copies the core string; it never assembles the syntax itself",
        "Listing, usage scanning, and copying do not write files",
        "**Edit attributes** opens a structured dialog for one image with fields for description / alt text, width, height, page break, and (when page break is checked) a 3x3 page anchor grid",
        "There is no free-form attribute editor",
        "dialog sends the explicit user choices to core",
        "Core validates and normalizes them, regenerates the row's copyable directive, and persists the result; presentation never builds attribute syntax",
        "The generated directive places the description after `|` and adds width, height, non-center anchor, then the class attribute in that order",
        "`[IMAGE: images/map.png | The old city]{width=60% height=2in anchor=top-left .page-break}`",
        "**Page anchor** selects one of nine positions in a 3x3 grid: `top-left`, `top-center`, `top-right`, `middle-left`, `center`, `middle-right`, `bottom-left`, `bottom-center`, or `bottom-right`",
        "dialog shows the grid only while **Page break** is checked; unchecking page break clears the anchor back to `center`",
        "`center` is the default and is omitted from the directive and manifest",
        "non-center anchor is stored in the manifest as `anchor: top-left` and rendered in the directive as `anchor=top-left`",
        "non-center anchor is valid only with `page_break: true`; core rejects one without page break",
        "anchor: top-left",
        "Descriptions are trimmed and may not contain `]`, line breaks, or control characters",
        "Width and height must be positive lengths using `%`, `in`, `cm`, `mm`, `pt`, `px`, `em`, or `rem`; units are normalized to lowercase",
        "Blank fields are omitted",
        "Checking **Page break** adds `.page-break` to the attribute block",
        "Saving attributes updates only the manifest and the displayed/copied directive. It never rewrites directives already written in the manuscript or satellite files",
        "Choices persist in `<book folder>/content-images.yaml`, schema `version: 1`, with sparse entries keyed by book-relative image path",
        "Only explicitly set fields are stored",
        "Clearing every field removes that image's entry, and the manifest file is removed when no entries remain",
        "Rewriting or replacing image contents at the same path keeps its existing entry",
        "Catalog reads and mutations validate the manifest and its image paths before writing",
        "Invalid YAML, an unsupported version, unknown fields, malformed paths, invalid values, or non-regular manifest files are reported as errors instead of being ignored",
        "## Publication layout",
        "`.page-break` and its anchor are PDF publication choices, active whenever they appear in the attribute block. There is no separate toggle",
        "In PDF output, an image marked `.page-break` starts on a fresh page and the following content resumes on a fresh page, so the image is alone on its page",
        "A standalone image with a description keeps its caption on the same page",
        "By default the image block (image plus caption below) is centered horizontally and vertically in the printable page area",
        "A non-center anchor positions that whole block on the 3x3 grid within the same printable page area: left/center/right sets horizontal alignment and top/middle/bottom sets vertical placement",
        "The caption stays below the image and follows the horizontal anchor (left-aligned, centered, or right-aligned with the block)",
        "The anchor is ignored without `.page-break` and is rejected in the manifest when present without `page_break: true`",
        "When a `.page-break` directive appears inline in a paragraph, the paragraph text before the image ends the preceding page and the text after the image resumes on the next page; an anchor positions the image block on that isolated page",
        "Without explicit dimensions, a PDF image scales uniformly to fit within the printable page area (width and height), preserving aspect ratio and not enlarging an image beyond its natural size",
        "Explicit `width` and/or `height` values are respected",
        "Percentage dimensions resolve against that printable page area: width percentages use the text width and height percentages use the text height",
        "A single explicit dimension bounds the other while preserving aspect ratio; when both are given, both are used as given",
        "EPUB is reflowable and has no fixed pages. `.page-break` and the anchor are ignored in EPUB output; the image keeps its normal placement and other attributes",
        "Replacing an image keeps any existing layout entry for the same path",
        "Renaming moves the image's `content-images.yaml` entry to the new path when one exists; renaming an unconfigured image leaves the manifest unchanged",
        "Deleting also removes the image's `content-images.yaml` entry and removes the manifest file when no entries remain",
        "The tab manages only files under `<book folder>/images/`. Mutations never edit the manuscript, `blurb.md`, or `copyright.txt`",
        "**Import images** opens a multi-select file picker",
        "accepts PNG and JPEG images (`.png`, `.jpg`, and `.jpeg`, case-insensitive)",
        "copies the selected files byte-for-byte into the root of `<book folder>/images/` under their original filenames",
        "Imported images are not resized, downscaled, or re-encoded",
        "Unsupported formats, hidden names, missing sources, and multiple selected files that share a basename are rejected before any file is written",
        "prompts for that conflict with **Overwrite** or **Skip**",
        "**Apply to all** checkbox applies the chosen action to the current and all remaining conflicts",
        "Decisions are accepted only for selected files whose destination already exists; a decision for a non-conflicting file is rejected before any writes",
        "No files are written until every conflict has an explicit choice; cancelling writes nothing",
        "Selecting a file that already lives in the same destination does not rewrite or truncate itself",
        "**Replace contents** selects one PNG or JPEG replacement file and replaces the bytes of the row's existing image in place, keeping its filename and relative path",
        "replacement must match the existing file's format family (`.png` for PNG, `.jpg`/`.jpeg` for JPEG)",
        "Other formats or mismatched replacements are rejected and leave the existing file unchanged",
        "Replacement does not edit references",
        "**Rename** changes a single file's name inside its current folder under `images/`",
        "Renaming is a filesystem rename only: manuscript and satellite references are not updated",
        "When the image is marked **Used**, the rename dialog warns that references will be left unchanged",
        "Missing-image validation remains with Google Docs sync and publication preflight",
        "**Delete** removes one regular file from `images/` after confirmation",
        "confirmation warns that deletion leaves broken references",
        "Deleting does not edit the manuscript or satellites",
    ] {
        assert!(
            docs.contains(expected),
            "docs/content-images.md must document {expected:?}"
        );
    }
}
