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
- The catalog is read-only: it does not create, replace, rename, or delete files, and it
  does not edit the manuscript or satellites.
