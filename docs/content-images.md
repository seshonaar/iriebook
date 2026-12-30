# Content images

The **Content images** workspace tab presents the image assets a book keeps for its
manuscript. It sits directly after **Cover designs** and manages only files under the
active book folder's `images/` directory.

## Book scope and synchronization

- The tab has an **Active book** selector listing every discovered book in the active
  library, including translation editions.
- The selector reads and writes the same active-book selection as the Books list and
  other book-scoped tabs. Changing the book here updates the shared active book, and
  changing the active book in the main list reloads this tab.
- With no active book, the tab prompts for a selection and does not read any book files.
  A library with no discovered books shows the corresponding empty state.

## Catalog

- The catalog lists regular, non-hidden files under `<book folder>/images/`, recursively,
  ordered by book-relative path. Every file in the directory is listed normally,
  including formats such as SVG whose pixel dimensions are not readable.
- Each row reports the book-relative path (for example `images/map.png`), pixel
  dimensions when readable (otherwise "dimensions unavailable"), file size, and a
  cache-busting revision derived from the file modification time.
- The thumbnail loads the file directly and opens the shared zoom/pan image preview
  dialog when selected.
- A missing `images/` folder is an empty catalog. An `images` path that exists but is not
  a directory is reported as a storage error instead of being treated as empty.

## Usage indicator

- A row is marked **Used** when the active manuscript or a known book satellite
  (`blurb.md`, `copyright.txt`) references that image path. A row with an automatic
  page placement shows **Auto-placed** instead and displays the auto-placed note.
- Usage recognizes canonical Markdown image references and the Google Docs
  `[IMAGE: ...]` text-directive form, including Google Docs escaped punctuation, angle
  destinations, percent-encoded paths, and reference-style Markdown images.
- Image-like text inside fenced code blocks or inline code is ignored. Remote URLs,
  embedded data URIs, unsupported schemes, and paths escaping the book folder do not
  mark local catalog entries as used.
- Usage is a read-only signal. It does not validate that references exist; publication
  and Google Docs sync keep their own image-reference preflight.

## Directive copy

- Each row displays the core-generated Google Docs directive for that image, for example
  `[IMAGE: images/map.png]`, including any saved layout choices.
- The copy button copies that directive to the clipboard. Presentation displays and copies
  the core string; it never assembles the syntax itself.
- Images with automatic page placement display a note that Irie inserts them during
  publication and that their Google Docs directive must not also be inserted in the
  manuscript.
- Listing, usage scanning, and copying do not write files.

## Layout attributes and manifest

- **Edit attributes** opens a structured dialog for one image with fields for description /
  alt text, width, height, **Alone on a page**, and (when **Alone on a page** is checked) a
  3x3 page anchor grid plus a page placement choice. There is no free-form attribute editor.
  The checked section also offers a **Page container** choice: **Full physical page** (the
  default, which hides the anchor grid and shows **Page fill**) or **Printable area** (which
  shows the anchor grid).
- The dialog sends the explicit user choices to core. Core validates and normalizes them,
  regenerates the row's copyable directive, and persists the result; presentation never
  builds attribute syntax.
- The generated directive places the description after `|` and adds width, height,
  non-center anchor, then the class attribute in that order. For example:
  `[IMAGE: images/map.png | The old city]{width=60% height=2in anchor=top-left .page-break .printable-area}`.
  Full physical page is the default when no container class is present; generated
  directives add `.full-page` after `.page-break`, and fit adds `.full-page-fit`:
  `[IMAGE: images/map.png]{.page-break .full-page}` or
  `[IMAGE: images/map.png]{width=60% .page-break .full-page .full-page-fit}`.
  Printable area adds `.printable-area`:
  `[IMAGE: images/map.png]{.page-break .printable-area}` or
  `[IMAGE: images/map.png]{anchor=top-left .page-break .printable-area}`.
- Descriptions are trimmed and may not contain `]`, line breaks, or control characters.
  Width and height must be positive lengths using `%`, `in`, `cm`, `mm`, `pt`, `px`, `em`,
  or `rem`; units are normalized to lowercase. Blank fields are omitted. Checking
  **Alone on a page** adds `.page-break` to the attribute block; full physical page adds
  `.full-page`, printable area adds `.printable-area`, and fit adds `.full-page-fit`.
- **Page container** selects where an isolated `.page-break` PDF image sits. **Full
  physical page** is the default and uses the entire physical paper sheet, removes
  margins, running headers, footers, printed page number, and caption, and always centers
  the image; selecting it clears the anchor to `center`. **Printable area** keeps the
  book's printable text area and shows the anchor grid. Unchecking **Alone on a page**
  resets the container to **Full physical page**, the fill to **Crop to fill page**, and
  the anchor to `center`. **Printable area** requires `page_break: true`; core rejects a
  printable container without page break. Full physical page is the default and needs no
  explicit manifest field.
- **Page fill** is available only with **Full physical page**. **Crop to fill page** (the
  default) scales the image to cover the physical sheet and crops overflow; **Fit inside
  page** scales it to fit completely inside the sheet with clean paper bands when the
  aspect ratios differ. The manifest stores `page_fill: fit` only for the non-default fit
  choice. A page fill choice without full physical page is rejected.
- **Page anchor** selects one of nine positions in a 3x3 grid: `top-left`, `top-center`,
  `top-right`, `middle-left`, `center`, `middle-right`, `bottom-left`, `bottom-center`,
  or `bottom-right`. The dialog shows the grid only while **Alone on a page** is checked
  with **Printable area** selected; unchecking **Alone on a page** or selecting **Full
  physical page** clears the anchor back to `center`. `center` is the default and is
  omitted from the directive and manifest. A non-center anchor is stored in the manifest
  as `anchor: top-left` and rendered in the directive as `anchor=top-left`. A non-center
  anchor is valid only with `page_break: true` and `page_container: printable-area`; core
  rejects one without page break or with full physical page layout.
- **Page placement** places the image automatically during publication. With **Alone on a
  page** checked, choose **In manuscript** (the default, no automatic placement), **After
  dedication**, or **Before chapter** and pick a chapter from the book's actual published
  chapter list. That list includes unnumbered openings such as Prologue and uses the
  published chapter titles; the first chapter is selected by default. Unchecking
  **Alone on a page** clears the placement. A placement is valid only with
  `page_break: true`; core rejects one without page break. Automatic placement works with
  either page container and page fill.
- Automatic placement is stored in the manifest but not in the copyable Google Docs
  directive. In YAML it is a `placement` mapping:

  ```yaml
  version: 1
  images:
    images/after.png:
      page_break: true
      placement:
        slot: after-dedication
    images/before.png:
      page_break: true
      placement:
        slot: before-chapter
        chapter: 2
        title: Chapter 1
  ```

  `chapter` is the 1-based position among published chapters and `title` is a snapshot of
  the selected chapter title. Saving validates the target against the current manuscript
  and rejects a missing dedication, an out-of-range chapter, a stale chapter title, or a
  manuscript reference to the same image. A changed manuscript or hand-edited manifest is
  checked again at publication, where any mismatch fails publication before artifacts are
  written. Only one image may target a given placement; duplicate targets are rejected.
- Saving attributes updates only the manifest and the displayed/copied directive. It never
  rewrites directives already written in the manuscript or satellite files.
- Choices persist in `<book folder>/content-images.yaml`, schema `version: 1`, with sparse
  entries keyed by book-relative image path:

  ```yaml
  version: 1
  images:
    images/map.png:
      description: The old city
      width: 60%
      height: 2in
      anchor: top-left
      page_break: true
      page_container: printable-area
      placement:
        slot: after-dedication
    images/plate.png:
      page_break: true
      page_fill: fit
  ```

  `page_container` is omitted for the default full physical page and stored as
  `printable-area` for the printable area. `page_fill` is omitted for the default crop and
  stored as `fit` only with full physical page.

- Only explicitly set fields are stored. Clearing every field removes that image's entry,
  and the manifest file is removed when no entries remain. Rewriting or replacing image
  contents at the same path keeps its existing entry; renaming an auto-placed image moves
  its placement with the manifest entry.
- Catalog reads and mutations validate the manifest and its image paths before writing.
  Invalid YAML, an unsupported version, unknown fields, malformed paths, invalid values, or
  non-regular manifest files are reported as errors instead of being ignored.

## Automatic page placement

- Selecting a page placement makes the manifest authoritative for including that image:
  publication inserts the image at the selected semantic slot without requiring a Google
  Docs directive in the manuscript.
- The active manuscript must not also reference an auto-placed image path, whether through
  a Google Docs directive, an escaped directive, or a Markdown image reference. Saving
  rejects the conflict, and publication fails validation before writing artifacts if the
  manuscript changes later. Satellite references in `blurb.md` or `copyright.txt` do not
  conflict with publication placement.
- `after-dedication` requires a dedication page. `before-chapter` targets a published
  chapter by position and stored title; inserting, removing, renaming, or reordering
  chapters so the stored target no longer matches fails publication rather than silently
  moving the image. A manifest with duplicate targets or malformed placement fields is
  rejected before any artifact is written.
- EPUB inserts the auto-placed image as its own unlisted XHTML section at the selected
  reading-order position (after the dedication or immediately before the chapter). The
  section has no table-of-contents entry, keeps normal image caption and dimension
  rendering, and ignores `.page-break` and the anchor because EPUB is reflowable. It
  likewise ignores `.full-page`, `.full-page-fit`, `.printable-area`, and page fill
  choices.
- PDF includes the auto-placed image as an isolated `.page-break` page using its stored
  description, width, height, page container, page fill, and printable-area anchor.
  Full physical page suppresses the caption and uses the physical sheet as described
  under Publication layout. The image page suppresses running headers, footers, and
  printed page numbers, but it still counts as a page and advances the page counter and
  recto/verso parity.
- An `after-dedication` image occupies the blank page immediately after the dedication,
  replacing that empty page instead of adding another one. Other blank/parity behavior
  around the first chapter remains unchanged, so no double blanks are introduced.
- A `before-chapter` image forces the selected chapter to start on the right/recto page
  and places the image on the immediately preceding left/verso page. When the preceding
  content would naturally leave the next page on the right/recto side, a clean parity
  blank page is inserted before the image, never between the image and its chapter. Only
  the selected chapter is forced to open recto; chapters without a placement keep their
  normal opening behavior and the no-image blank-page baseline is unchanged.

## Publication layout

- `.page-break` and its anchor are PDF publication choices, active whenever they appear
  in the attribute block. There is no separate toggle. `.full-page`, `.full-page-fit`,
  and `.printable-area` work the same way. When no page-container class is present,
  `.page-break` uses the default **Full physical page**; `.printable-area` selects the
  printable area.
- In PDF output, an image marked `.page-break` starts on a fresh page and the following
  content resumes on a fresh page, so the image is alone on its page. A standalone image
  with a description keeps its caption on the same page when **Printable area** is
  selected; **Full physical page** (the default) suppresses the caption.
- With **Printable area**, the image block (image plus caption below) is centered
  horizontally and vertically in the printable page area. A non-center anchor positions
  that whole block on the 3x3 grid within the same printable page area: left/center/right
  sets horizontal alignment and top/middle/bottom sets vertical placement. The caption
  stays below the image and follows the horizontal anchor (left-aligned, centered, or
  right-aligned with the block). The anchor is ignored without `.page-break` and is
  rejected in the manifest when present without `page_break: true` or with full physical
  page layout.
- With **Full physical page** (the default when `page_container` is omitted, or explicit
  `.full-page`), the isolated page uses the physical sheet (`paperwidth` × `paperheight`)
  edge to edge and ignores the book margins, drawing no running headers, footers, or
  printed page number; the image is always centered on the sheet. Anchors do not apply to
  full physical page and a non-center anchor is rejected in the manifest with full
  physical page layout (including the default when `page_container` is omitted). The
  description remains alt text and directive content, but no PDF caption is drawn on the
  full-page image.
- Without explicit dimensions, a full-physical-page image uses **Page fill**: **Crop**
  (the default) scales uniformly to cover the sheet while preserving aspect ratio and
  crops overflow at the sheet edges; **Fit** scales uniformly to fit completely inside
  the sheet while preserving aspect ratio, centered with clean paper bands when the
  aspect ratios differ. Explicit `width` and/or `height` values are respected and
  override automatic crop/fit sizing; percentages resolve against the physical page
  width or height. A single explicit dimension bounds the other while preserving aspect
  ratio; when both are given, both are used as given.
- When a `.page-break` directive appears inline in a paragraph, the paragraph text before
  the image ends the preceding page and the text after the image resumes on the next
  page; a printable-area anchor positions the image block on that isolated page.
- Without explicit dimensions, a PDF image scales uniformly to fit within the printable
  page area (width and height), preserving aspect ratio and scaling both larger and
  smaller images up or down to the limiting dimension. Explicit `width` and/or `height`
  values are respected. Percentage
  dimensions resolve against that printable page area: width percentages use the text
  width and height percentages use the text height. A single explicit dimension bounds
  the other while preserving aspect ratio; when both are given, both are used as given.
- EPUB is reflowable and has no fixed pages. `.page-break`, `.full-page`,
  `.full-page-fit`, `.printable-area`, page fill choices, and the anchor are ignored in
  EPUB output; the image keeps its normal placement, caption, and other attributes.

## Mutation actions

The tab manages only files under `<book folder>/images/`. Mutations never edit the
manuscript, `blurb.md`, or `copyright.txt`.

### Add images

- **Add images…** opens a multi-select file picker. It accepts PNG and JPEG images
  (`.png`, `.jpg`, and `.jpeg`, case-insensitive) and copies the selected files
  byte-for-byte into the root of `<book folder>/images/` under their original filenames.
  Imported images are not resized, downscaled, or re-encoded.
- Unsupported formats, hidden names, missing sources, and multiple selected files that
  share a basename are rejected before any file is written.
- When a selected filename already exists in `images/`, the tab prompts for that conflict
  with **Overwrite** or **Skip**. The **Apply to all** checkbox applies the chosen action
  to the current and all remaining conflicts. Decisions are accepted only for selected
  files whose destination already exists; a decision for a non-conflicting file is rejected
  before any writes. No files are written until every conflict has an explicit choice;
  cancelling writes nothing.
- Overwriting replaces the existing regular file with the selected file's bytes. Skipping
  keeps the existing file. Selecting a file that already lives in the same destination
  does not rewrite or truncate itself.

### Replace

- **Replace…** selects one PNG or JPEG replacement file and replaces the bytes of
  the row's existing image in place, keeping its filename and relative path.
- Replacing an image keeps any existing layout entry for the same path.
- The replacement must match the existing file's format family (`.png` for PNG,
  `.jpg`/`.jpeg` for JPEG). Other formats or mismatched replacements are rejected and leave
  the existing file unchanged. Replacement does not edit references.

### Rename

- **Rename** changes a single file's name inside its current folder under `images/`. The
  new name must be a non-hidden filename with no path separators and must not already
  exist in that folder.
- Renaming is a filesystem rename only: manuscript and satellite references are not
  updated. When the image is marked **Used**, the rename dialog warns that references will
  be left unchanged.
- Renaming moves the image's `content-images.yaml` entry to the new path when one exists;
  renaming an unconfigured image leaves the manifest unchanged.
- Missing-image validation remains with Google Docs sync and publication preflight.

### Delete

- **Delete** removes one regular file from `images/` after confirmation. When the image is
  marked **Used** by the active manuscript or a known satellite, the confirmation warns
  that deletion leaves broken references.
- Deleting also removes the image's `content-images.yaml` entry and removes the manifest
  file when no entries remain.
- Deleting does not edit the manuscript or satellites.
