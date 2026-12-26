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
        "Use <strong>Edit attributes</strong> to set a description, width, height, <strong>Alone on a page</strong>, page anchor, or page placement through structured fields",
        "IrieBook saves those choices in the book's <code>content-images.yaml</code> and regenerates the copyable directive (including <code>.page-break</code> when selected) without rewriting existing manuscript text",
        "Selecting a page placement makes IrieBook insert the image automatically after the dedication or before a chosen published chapter (including unnumbered openings such as Prologue)",
        "no Google Docs directive is needed, and an existing manuscript reference to that same image is rejected",
        "Auto-placed rows show a note not to insert their directive in Google Docs",
        "With <strong>Alone on a page</strong> checked in <strong>Edit attributes</strong>, you can choose <strong>Page placement</strong> instead of inserting a directive",
        "<strong>After dedication</strong> (requires a dedication page) or <strong>Before chapter</strong> selected by the actual published chapter name",
        "unnumbered openings such as Prologue appear in the list and the first chapter is the default",
        "The selection is stored in <code>content-images.yaml</code> and is not part of the copyable directive",
        "do not also reference that image in the manuscript, because the duplicate is rejected",
        "Alternatively, with Alone on a page checked in Edit attributes, choose Page placement (after dedication or before a named chapter) to have IrieBook insert the image automatically without a manuscript directive",
        "In PDF the auto-placed image page has no printed page number or header/footer but still counts as a page",
        "<em>After dedication</em> replaces the first blank page after the dedication",
        "<em>Before chapter</em> puts the image on the left/verso page immediately before a right/recto chapter opening",
        "inserting any needed parity blank before the image rather than between the image and chapter",
        "Add <code>.page-break</code> inside the attribute block",
        "to place the image alone on its own page in PDF output: it is centered horizontally and vertically by default, with a page break before and after",
        "To position a <code>.page-break</code> image block (image plus caption) on its PDF page, add an anchor in the same attribute block",
        "<code>center</code> is the default. The whole block sits at that position within the printable page area, and the caption follows the horizontal anchor",
        "Anchors apply only with <code>.page-break</code> and are ignored by EPUB",
        "A standalone image with a description keeps its caption on that page; text around an inline directive is split before and after it",
        "EPUB is reflowable, so it ignores <code>.page-break</code>",
        "Without explicit width or height, PDF images scale uniformly to fit the printable page area, enlarging smaller images and shrinking larger ones as needed",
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
        "**Edit attributes** opens a structured dialog for one image with fields for description / alt text, width, height, **Alone on a page**, and (when **Alone on a page** is checked) a 3x3 page anchor grid",
        "There is no free-form attribute editor",
        "dialog sends the explicit user choices to core",
        "Core validates and normalizes them, regenerates the row's copyable directive, and persists the result; presentation never builds attribute syntax",
        "The generated directive places the description after `|` and adds width, height, non-center anchor, then the class attribute in that order",
        "`[IMAGE: images/map.png | The old city]{width=60% height=2in anchor=top-left .page-break}`",
        "**Page anchor** selects one of nine positions in a 3x3 grid: `top-left`, `top-center`, `top-right`, `middle-left`, `center`, `middle-right`, `bottom-left`, `bottom-center`, or `bottom-right`",
        "dialog shows the grid only while **Alone on a page** is checked; unchecking it clears the anchor back to `center`",
        "`center` is the default and is omitted from the directive and manifest",
        "non-center anchor is stored in the manifest as `anchor: top-left` and rendered in the directive as `anchor=top-left`",
        "non-center anchor is valid only with `page_break: true`; core rejects one without page break",
        "anchor: top-left",
        "Descriptions are trimmed and may not contain `]`, line breaks, or control characters",
        "Width and height must be positive lengths using `%`, `in`, `cm`, `mm`, `pt`, `px`, `em`, or `rem`; units are normalized to lowercase",
        "Blank fields are omitted",
        "**Alone on a page** adds `.page-break` to the attribute block",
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
        "Without explicit dimensions, a PDF image scales uniformly to fit within the printable page area (width and height), preserving aspect ratio and scaling both larger and smaller images up or down to the limiting dimension",
        "Explicit `width` and/or `height` values are respected",
        "Percentage dimensions resolve against that printable page area: width percentages use the text width and height percentages use the text height",
        "A single explicit dimension bounds the other while preserving aspect ratio; when both are given, both are used as given",
        "EPUB is reflowable and has no fixed pages. `.page-break` and the anchor are ignored in EPUB output; the image keeps its normal placement and other attributes",
        "Replacing an image keeps any existing layout entry for the same path",
        "Renaming moves the image's `content-images.yaml` entry to the new path when one exists; renaming an unconfigured image leaves the manifest unchanged",
        "Deleting also removes the image's `content-images.yaml` entry and removes the manifest file when no entries remain",
        "The tab manages only files under `<book folder>/images/`. Mutations never edit the manuscript, `blurb.md`, or `copyright.txt`",
        "**Add images…** opens a multi-select file picker",
        "accepts PNG and JPEG images (`.png`, `.jpg`, and `.jpeg`, case-insensitive)",
        "copies the selected files byte-for-byte into the root of `<book folder>/images/` under their original filenames",
        "Imported images are not resized, downscaled, or re-encoded",
        "Unsupported formats, hidden names, missing sources, and multiple selected files that share a basename are rejected before any file is written",
        "prompts for that conflict with **Overwrite** or **Skip**",
        "**Apply to all** checkbox applies the chosen action to the current and all remaining conflicts",
        "Decisions are accepted only for selected files whose destination already exists; a decision for a non-conflicting file is rejected before any writes",
        "No files are written until every conflict has an explicit choice; cancelling writes nothing",
        "Selecting a file that already lives in the same destination does not rewrite or truncate itself",
        "**Replace…** selects one PNG or JPEG replacement file and replaces the bytes of the row's existing image in place, keeping its filename and relative path",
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
        "A row with an automatic page placement shows **Auto-placed** instead and displays the auto-placed note",
        "Images with automatic page placement display a note that Irie inserts them during publication and that their Google Docs directive must not also be inserted in the manuscript",
        "fields for description / alt text, width, height, **Alone on a page**, and (when **Alone on a page** is checked) a 3x3 page anchor grid plus a page placement choice",
        "**Page placement** places the image automatically during publication",
        "With **Alone on a page** checked, choose **In manuscript** (the default, no automatic placement), **After dedication**, or **Before chapter** and pick a chapter from the book's actual published chapter list",
        "That list includes unnumbered openings such as Prologue and uses the published chapter titles; the first chapter is selected by default",
        "Unchecking **Alone on a page** clears the placement",
        "A placement is valid only with `page_break: true`; core rejects one without page break",
        "Automatic placement is stored in the manifest but not in the copyable Google Docs directive",
        "slot: after-dedication",
        "slot: before-chapter",
        "slot: before-chapter chapter: 2 title: Chapter 1",
        "`chapter` is the 1-based position among published chapters and `title` is a snapshot of the selected chapter title",
        "Saving validates the target against the current manuscript and rejects a missing dedication, an out-of-range chapter, a stale chapter title, or a manuscript reference to the same image",
        "A changed manuscript or hand-edited manifest is checked again at publication, where any mismatch fails publication before artifacts are written",
        "Only one image may target a given placement; duplicate targets are rejected",
        "Selecting a page placement makes the manifest authoritative for including that image",
        "The active manuscript must not also reference an auto-placed image path, whether through a Google Docs directive, an escaped directive, or a Markdown image reference",
        "Satellite references in `blurb.md` or `copyright.txt` do not conflict with publication placement",
        "`after-dedication` requires a dedication page",
        "`before-chapter` targets a published chapter by position and stored title",
        "inserting, removing, renaming, or reordering chapters so the stored target no longer matches fails publication rather than silently moving the image",
        "manifest with duplicate targets or malformed placement fields is rejected before any artifact is written",
        "EPUB inserts the auto-placed image as its own unlisted XHTML section at the selected reading-order position",
        "section has no table-of-contents entry, keeps normal image caption and dimension rendering, and ignores `.page-break` and the anchor because EPUB is reflowable",
        "PDF includes the auto-placed image as an isolated `.page-break` page using its stored description, width, height, and anchor",
        "The image page suppresses running headers, footers, and printed page numbers, but it still counts as a page and advances the page counter and recto/verso parity",
        "An `after-dedication` image occupies the blank page immediately after the dedication, replacing that empty page instead of adding another one",
        "Other blank/parity behavior around the first chapter remains unchanged, so no double blanks are introduced",
        "A `before-chapter` image forces the selected chapter to start on the right/recto page and places the image on the immediately preceding left/verso page",
        "When the preceding content would naturally leave the next page on the right/recto side, a clean parity blank page is inserted before the image, never between the image and its chapter",
        "Only the selected chapter is forced to open recto; chapters without a placement keep their normal opening behavior and the no-image blank-page baseline is unchanged",
        "renaming an auto-placed image moves its placement with the manifest entry",
        "## Automatic page placement",
    ] {
        assert!(
            docs.contains(expected),
            "docs/content-images.md must document {expected:?}"
        );
    }
}
