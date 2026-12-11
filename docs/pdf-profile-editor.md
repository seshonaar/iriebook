# Per-book PDF profile editor

Status: implemented 2026-12-11; scoped decomposition and E2E/acceptance seals
cover `a9bbc7e + af196d2`, extended through `c069fee` (E2E test-only
`1761660` + `696b51b`). The identity purge moved HEAD to `e4177ce` and changed
the default Bookbite title page, so E2E re-acceptance at that HEAD is pending.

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
- Frontend suite: 88 files / 438 tests green; `tsc --noEmit` clean.

## Sign-off status

Scoped decomposition seal: issued for `a9bbc7e` (parent `213c015`) and confirmed
to carry to `af196d2` (identity guard at the core writer, ISBN hint). Coverage is
`a9bbc7e` + `af196d2` with contract docs `bf59c9b` -> `docs/pdf-profile-editor.md`.
Evidence: `../devlogs/2026-12-11-pdf-profile-editor-decomposition-review.md`
(including the "Extension af196d2" section). It covers the
stable/volatile split, reasons for change, dependency direction, orchestration
versus presentation, validation ownership and replaceable adapters. It does not
cover correctness or E2E acceptance and is not a milestone seal. The reviewer
found no layer violation.

Six non-blocking observations and their disposition:

1. The document/profile identity guard belonged with the artifact writer rather
   than the ui-common save seam. Moved into
   `resource_access::file::save_pdf_profile_document` in `af196d2`, with a core
   test that also proves nothing is written on refusal; ui-common now validates
   and delegates. Confirmed in the `af196d2` extension: every caller inherits the
   rule, matching how `get_pdf_profile_file` already owns the directory layout.
2. Two measurement grammars: core accepts `mm/cm/in/pt/ex/em`, the form offers
   four. Accepted; the form is a visible subset and the backend is authoritative.
   Adding a unit means touching both or serving the list from the backend.
3. Defaults and vocabularies are mirrored in TypeScript (`DEFAULT_RENDER`,
   `FONT_CHOICES`, `ENGINE_CHOICES`, spacing bounds). Accepted; core materialises
   the loaded document and the dirty check normalises both sides, so drift cannot
   fabricate a change. A hand-edited file omitting a field could show a stale
   default; a generated table would remove the mirror if that becomes real.
4. The bibliographic block prints only with an ISBN while validation required
   only author heading and title. The card now states the print rule (`af196d2`)
   instead of rejecting a record the author may intend to complete later.
5. `render.enabled` is the pre-existing per-book override, now documented as an
   AND with the library's PDF format.
6. The advanced card duplicates a little section chrome and the eight
   `pdf-profile` components sit flat in `components/`. Accepted as cosmetic; no
   boundary change.

Contract-text amendment note: `docs/pdf-profile-global.md` and
`docs/publication-settings.md` were restored to their original sealed wording and
now carry a dated 2026-12-11 extension note pointing at this slice and the moved
raw action.

Scoped E2E/acceptance seal: issued for `af196d2` (feature `a9bbc7e` plus the
identity-guard move) with the test-only commit
`1761660 test(e2e): accept the per-book PDF profile editor`. Two consecutive
clean-worktree runs of the editor journey and the updated global-profile journey
cover the summary card and three-dots raw action, all five cards and the live
preview, the dirty state and durable save, reopening the saved values,
Cancel/Discard/Reset leaving the artifact untouched, an unreadable measurement
refused with the dialog open, another book and the global profile staying
unchanged, and the editor disabling during a run. Evidence:
`../devlogs/2026-12-11-pdf-profile-editor-acceptance.md` and the
`2026-12-11-pdf-profile-editor-*-1761660` logs. Supporting checks: React 88
files / 438 tests, `tsc` clean, Rust 86 suites / 2112 tests. This seal does not
replace the decomposition verdict and is not a milestone seal.

Follow-up `c069fee` (parent `ea2d26c`): the editor's placeholder hints had been
copied from test fixtures and showed a real name, imprint and catalog values in
the UI. They are now generic examples (`DOE, JANE`, ` / Jane Doe`,
`978-0-00-000000-0`, `821.0`, `Example Press`), and the new editor tests use the
same neutral values. Text-only: no locator, control, persistence, validation or
layout change. Both scoped seals are being extended for it; the earlier fixture
data elsewhere in the repository predates this slice and is tracked separately.

E2E/acceptance extension: issued for `c069fee` with the test-only commit
`696b51b test(e2e): assert the neutral PDF profile placeholders`. The editor
journey now asserts the neutral title-line, author-heading, suffix, ISBN and
catalog placeholders directly, and ran twice at `c069fee` with React 88 files /
438 tests and a clean `tsc`. Evidence:
`../devlogs/2026-12-11-pdf-profile-editor-acceptance.md` ("Extension c069fee")
and the `2026-12-11-pdf-profile-editor-placeholder-c069fee-*` logs. The earlier
`af196d2` + `1761660` seal remains; this extension is E2E-only and does not
replace the decomposition verdict.

Milestone decomposition seal remains `4db873c`. Nothing pushed or merged.
