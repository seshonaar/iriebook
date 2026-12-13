# Per-book PDF profile editor

Status: implemented 2026-12-11. Scoped decomposition seal covers `a9bbc7e` +
`af196d2` + `c069fee` + `30df3a1` + `b37d405`; scoped E2E/acceptance seal
covers production `b37d405` with test-only `1761660` + `696b51b` + `5cacb3b` +
`2fe5fd6` + `e851c49`. `e4177ce` is a test-only UTF-8 fixture fix. `30df3a1`
restores the real imprint defaults after the identity purge: `Editura
Celestium` / `Oradea | {year}`.

## Why

The **PDF Profile** tab showed only the inherited global profile and an
**Edit profile.json** button. That button was the geekish version: it opened a
JSON document in an external editor, where the trim size, margins, title-page
lines and copyright record had to be typed by hand.

This slice keeps that raw escape hatch but moves it into the book's three-dots
menu, and gives the tab a friendly editor: one dialog with a card per concern,
number-plus-unit controls, and a live page preview. The dialog's **Save** is the
single deliberate write to the book's `profile.json`.

The document remains a book artifact. The global profile still chooses the
trim size family for the whole library; the editor lets a book deviate
deliberately, and **Reset to profile defaults** brings it back.

## Contract

- The **PDF Profile** tab renders a summary card
  (`data-testid="pdf-profile-summary"`) with the inherited profile label, its
  dimensions and the note that the profile is chosen once for the library. One
  primary button, **Edit PDF profile**
  (`data-testid="pdf-profile-edit-open"`), opens the editor. The button is
  disabled while a publication run is in progress and while the profile state is
  unknown.
- The raw **Edit profile.json** action moves to the book detail three-dots menu
  (`data-testid="pdf-profile-edit-json"`). It still opens the materialised
  `profile.json` in the OS editor and is disabled without a profile path or
  during a run.
- `PdfProfileEditorDialog` is a dialog shell that loads the document, owns the
  draft, and writes only on **Save**. A backdrop click or the shell's X cannot
  discard a dirty draft; **Cancel** and **Discard changes** are explicit.
- One panel, five cards, in order:
  1. **Page & type** (`pdf-profile-page-section`): width and height as number +
     unit (`mm`, `cm`, `in`, `pt`); font family from a short list with an
     "another installed font" escape; font size; line spacing as a `0.5–3.0`
     slider with a numeric twin; **Justify text**.
  2. **Margins** (`pdf-profile-margins-section`): inside (spine), outside, top,
     bottom.
  3. **Title page** (`pdf-profile-title-page-section`): the bottom lines, in
     order, with add, move up/down and remove. `PdfProfileTitlePageLine.style`
     is preserved but not exposed: the PDF renderer currently prints only the
     text.
  4. **Copyright page** (`pdf-profile-copyright-section`): **Standard** or
     **Bibliographic record** (`biblioteca_nationala_romaniei`), with author
     heading, record title, suffix, ISBN and catalog number. Switching to the
     record seeds author heading and title from the book's metadata. The
     renderer prints the bibliographic block only when an ISBN is present, so
     the ISBN field says so rather than the save rejecting an incomplete
     record.
  5. **Advanced** (`pdf-profile-advanced-section`), collapsed by default:
     generate-PDF switch, PDF engine, and identifier display. The switch is the
     pre-existing per-book override; a PDF is produced only when the library's
     PDF format is also enabled (`publication_options.pdf && render.enabled`).
- The **live preview** (`pdf-profile-preview`) mirrors the draft: trim ratio,
  margins as page percentages, font family and size, line spacing,
  justification, and the title-page lines at the foot. It is approximate by
  design; the caption says so.
- An **Unsaved changes** badge appears once the draft differs from the loaded
  document. **Save** is enabled only then; **Ctrl/Cmd+S** saves. Backend
  problems are listed in `pdf-profile-problems` and the dialog stays open.

## Persistence and validation

- `get_book_pdf_profile_document` materialises and returns the full
  `PdfProfileDocument`; `get_book_pdf_profile_defaults` returns the pristine
  document for the selected profile; `save_book_pdf_profile_document` writes it
  with the book's atomic `write_file`.
- Saving is authoritative in Rust. `validate_pdf_profile_document` rejects
  unreadable measurements, non-positive page/font sizes, negative margins, line
  spacing outside `0.5–3.0`, empty label/font/engine, and an empty bibliographic
  author heading or title. The artifact-layout rule — the document's `id` must
  be the profile currently selected for the library — lives with the core
  writer, so no caller can bypass it.
- No write happens when validation fails; the existing artifact is untouched.
- The document keeps the trailing newline the file already had.
- `PdfProfileDocument.readonly` stays `true`; it is metadata about the
  materialised artifact, not an editor switch.

## Surfaces

- `PdfProfileEditor` is presentation only: it receives a document and an
  `onChange`, and composes the cards and preview. Sections own no persistence.
- `PdfProfileEditorDialog` owns the draft, the dirty comparison, the load/save
  calls and the keyboard shortcut.
- The dialog shell pins its header and action bar; only the form body scrolls
  (`pdf-profile-editor-body`), so the title, the dirty badge and Save/Cancel stay
  in reach on a long form. A refused save lists its problems in the fixed bar.
- `PdfProfileSummary` is presentation only; `MetadataDisplay` owns the open
  state and refreshes the summary after a save.
- `PdfLengthInput` and `ui/select` are the shared form primitives.

## Edges

- Core gains `engines/validation/pdf_profile` and
  `resource_access::file::save_pdf_profile_document` (which also owns the
  document/profile identity check).
- ui-common gains `get_pdf_profile_document`, `pdf_profile_defaults` and
  `save_pdf_profile_document` (validate, then delegate the write).
- The Tauri layer gains three thin commands; no manager is constructed there.
- Existing readers (`cover_panel`, book outputs, publication) keep using
  `read_pdf_profile_document` and see no shape change.
- The global selector and `PublicationOptions.pdf_profile` are untouched.

## Tests

- Core: accepted units and rejected unitless values, every validation rule, and
  standard versus bibliographic copyright requirements.
- Resource access: save round-trip, overwrite, trailing newline, directory
  creation.
- ui-common: defaults are pristine, save round-trip through the command layer,
  mismatched-id refusal, invalid-document refusal without touching disk.
- React: form helpers, each card's edits, title-line ordering, metadata seeding,
  advanced disclosure, invalid measurement feedback, preview contents, dialog
  load/save/reset/discard/cancel/refusal, summary state, and the three-dots
  entry.
- Frontend suite: 88 files / 439 tests green; `tsc --noEmit` clean.

## Status

Production covered: `a9bbc7e + af196d2 + c069fee + 30df3a1 + b37d405`.
Scoped decomposition seal: issued, carries to `b37d405`.
Scoped E2E/acceptance seal: issued for `b37d405` with test-only `1761660`,
`696b51b`, `5cacb3b`, `2fe5fd6` and `e851c49`.
All six decomposition observations are closed or accepted; no open follow-ups.
Evidence: `../devlogs/2026-12-11-pdf-profile-editor-decomposition-review.md`,
`../devlogs/2026-12-11-pdf-profile-editor-acceptance.md`,
`../devlogs/2026-12-11-pdf-profile-editor-dialog-shell.md` and the `30df3a1` /
`b37d405` logs.
Milestone `4db873c`; nothing pushed or merged.
