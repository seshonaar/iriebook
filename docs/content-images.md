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
  (`blurb.md`, `copyright.txt`) references that image path.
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
  `[IMAGE: images/map.png]`.
- The copy button copies that directive to the clipboard. Presentation displays and copies
  the core string; it never assembles the syntax itself.
- Listing, usage scanning, and copying do not write files.

## Mutation actions

The tab manages only files under `<book folder>/images/`. Mutations never edit the
manuscript, `blurb.md`, or `copyright.txt`.

### Import

- **Import images** opens a multi-select file picker. It accepts PNG and JPEG images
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

### Replace contents

- **Replace contents** selects one PNG or JPEG replacement file and replaces the bytes of
  the row's existing image in place, keeping its filename and relative path.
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
- Missing-image validation remains with Google Docs sync and publication preflight.

### Delete

- **Delete** removes one regular file from `images/` after confirmation. When the image is
  marked **Used** by the active manuscript or a known satellite, the confirmation warns
  that deletion leaves broken references.
- Deleting does not edit the manuscript or satellites.
