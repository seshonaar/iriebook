# Global PDF profile

Status: implemented 2026-12-09; scoped decomposition and E2E/acceptance seals
issued.

## Why

The PDF page profile lived twice: as a per-book `pdf.active_profile` in each
book's `config.json`, and as a picker inside that book's **PDF Profile** tab.
Publishing a library therefore meant setting the same profile on every book, and
two books could silently disagree about the print standard.

The profile is now one global publication preference. It is chosen once, in the
main tab's **Publication settings** dialog, and every book uses it to generate
its interior PDF: batch publish, Google Docs sync, and edition preview/attempt.
The cover wrap keeps its own print-profile picker in the Cover tab; the global
selection does not replace it.

## Contract

- The selection is `PublicationOptions.pdf_profile`, a `PdfPageProfile` with
  `Draft2Digital` as the serialized default.
- `PublicationOptions` is already the one object persisted with the session and
  passed to every publication entry point. The profile rides the same request,
  so there is a single source and no per-book fallback.
- `Presentation` resolves the global selection against a book only to expose the
  per-book `profile.json` document and its path. The document still owns
  title-page lines, copyright/ISBN rendering, and geometry, and remains a book
  artifact.
- The per-book `BookConfig.pdf` / `BookPdfConfig` types are retired. Older
  `config.json` files may still contain a `pdf` object; serde ignores it.
- Old session files without `pdf_profile` deserialize to the default profile, so
  no migration is needed.

## Surfaces

- `PdfProfileSelector` is a presentation-only component with
  `data-testid="pdf-profile-selector"` and
  `data-testid="pdf-profile-selector-trigger"`. It reads the shared selection
  from `AppContext`, persists changes with `set_pdf_profile`, and keeps its own
  concerns limited to rendering the list.
- It is embedded in the main tab's **Publication settings** dialog as the PDF
  profile row. The component stays standalone, so it can move again without
  touching the backend or state.
- The book's **PDF Profile** tab no longer offers a per-book choice. It shows the
  inherited global profile and keeps **Edit profile.json**, which opens the
  selected profile document inside that book.

> 2026-12-11 extension: the tab now opens the friendly per-book editor and the
> raw **Edit profile.json** action moved to the book detail three-dots menu; see
> `docs/pdf-profile-editor.md`. The statement above describes this slice.

## Edges

- `PublicationOptions` is the only carrier from the session to publication. The
  manager reads `context.publication_options.pdf_profile`; it no longer reads
  `book_config.pdf`.
- `PdfProfileState` stays the per-book view (label, dimensions, document path).
  `get_pdf_profile_state(book_path, profile)` takes the already-selected profile
  instead of discovering one. The profile list is loaded once by the selector via
  `get_pdf_page_profiles`; the per-book view no longer carries a copy.
- `AppStateHolder` owns the live selection alongside the format toggles and feeds
  `start_processing`, Google Docs sync, and the edition publication commands.
- `cover_panel` no longer infers a book's active profile. A wrap uses the profile
  the caller passes; the generic path uses metadata for its ISBN.

## Tests

- Core: default profile, old session defaults, retired `BookConfig.pdf` is
  ignored, and the workflow test drives the PDF output path and page size from
  `PublicationOptions.pdf_profile`.
- ui-common: `PdfProfileState` uses the supplied profile and keeps no cover
  slots; legacy profile artwork stays untouched.
- React: the selector renders the shared value, persists a change through
  `setPdfProfile`, and survives a missing profile list; the book tab shows the
  inherited profile and the global note while keeping the editor.

## Sign-off status

Scoped decomposition seal: issued for `63c367b` (feature) and confirmed to carry
through `7789459` (persist-before-apply) and `ba3f0bb` (observation cleanups).
Coverage is `63c367b` + `7789459` + `ba3f0bb` with contract docs
`docs/pdf-profile-global.md`. Evidence:
`../devlogs/2026-12-09-pdf-profile-global-decomposition-review.md` (including the
"Extension 7789459" and "Extension ba3f0bb" sections). It covers the
stable/volatile split, reasons for change, dependency direction, orchestration
placement and boundary encapsulation. It does not cover correctness or E2E
acceptance and is not a milestone seal.

The reviewer's three non-blocking observations from the `63c367b` review were
closed in `ba3f0bb`: one shared default constant, the dead
`PdfProfileState.available_profiles` removed, and `MetadataEditor` no longer
seeds a retired `pdf` key. The contract's "Why" line was also softened to match
the cover wrap's own print-profile picker.

Scoped E2E/acceptance seal: issued for the integrated production tree
`ba3f0bb` with the test-only commit `89807c9 test(e2e): accept the global PDF
profile`. Two clean-worktree runs at that test commit cover the fresh default,
the Bookbite selection, a local publish that ignores a retired per-book
`pdf.active_profile` and writes a 148 x 210 mm Bookbite PDF, the inherited book
tab, single and two-book Google Docs syncs, byte-identical legacy profile
artwork, the cover profile ISBN (existing ISBN journey re-run green), and a real
relaunch restoring Bookbite from the saved session. Evidence:
`../devlogs/2026-12-09-pdf-profile-global-acceptance.md` and the
`2026-12-09-pdf-profile-global-*-89807c9` logs. It does not replace the
decomposition verdict and is not a milestone seal.

Milestone decomposition seal remains `4db873c`. Nothing pushed or merged.
