# Publication settings

Status: implemented 2026-12-10; scoped decomposition and E2E/acceptance seals
cover `bd7116e + 63fffdf` (the later `bump version` commit is packaging-only).

## Why

The main tab showed the ebook format switches (EPUB, PDF, AZW3) and **Embed
cover** inline beneath the action buttons, while the global PDF profile lived at
the right of the menu bar. That spread three library-wide publication
preferences across two surfaces.

The translation tab already has the pattern the main tab needed: a settings
button that opens one dialog for machine-level preferences. This slice copies
that model for publication. One gear beside **Generate ebook** opens a single
**Publication settings** panel holding the ebook type, cover embedding, and the
shared PDF profile.

The per-book **PDF Profile** tab stays as it is. It still shows the inherited
profile and opens that book's `profile.json`; making the document editable in
the UI is a later slice.

## Contract

- A gear button sits immediately to the right of **Generate ebook** in the main
  tab (`data-testid="publication-settings-open"`). It opens
  `PublicationSettingsDialog`.
- The dialog is a single panel (`data-testid="publication-settings"`); it has no
  tabs. It contains, in order:
  - **Ebook type**: the EPUB / PDF / AZW3 switches, with their existing ids
    (`publish-epub`, `publish-pdf`, `publish-azw3`).
  - **Embed cover**: the existing `embed-cover` switch.
  - **PDF profile**: the existing `PdfProfileSelector` control, unchanged in
    behaviour and test ids.
- The inline format and embed-cover row is removed from `ProcessingPanel`. The
  publish button and its readiness rule are unchanged.
- Formats and cover embedding persist through `setPublicationOptions`; the PDF
  profile keeps persisting through `set_pdf_profile` before applying the visible
  change. The two conventions are intentional: the whole-options write is
  optimistic, while the single global profile must not show a value the backend
  has not accepted.
- AZW3 still implies EPUB: enabling AZW3 keeps EPUB enabled, and the EPUB switch
  is disabled while AZW3 is on.
- The menu bar no longer hosts the PDF profile selector.
- While a run is in progress the switches stay disabled. The gear remains
  available so the current choice can be inspected.

## Surfaces

- `PublicationSettings` is presentation only: it reads
  `AppContext.publicationOptions`, calls the two backend commands, and renders
  the controls. It owns no persistence rule beyond the existing AZW3/EPUB
  implication.
- `PublicationSettingsDialog` is the thin dialog shell, modelled on
  `TranslationSettingsDialog` without tabs.
- `ProcessingPanel` owns the gear and the open/closed state; the dialog content
  is a separate component so it can be tested and moved on its own.

## Edges

- `PdfProfileSelector` is unchanged apart from dropping its own uppercase label;
  the settings row supplies the visible label and the trigger keeps its
  `aria-label`.
- This slice does not touch Rust, session shape, or generated bindings.
- The per-book **PDF Profile** tab and its **Edit profile.json** action are
  intentionally untouched.

> 2026-12-11 extension: a later slice replaced the in-tab button with the
> friendly per-book editor and moved the raw action to the three-dots menu; see
> `docs/pdf-profile-editor.md`. The statements above describe this slice.

## Tests

- React: `PublicationSettings` lists formats, cover embedding and the PDF
  profile; format, AZW3-implies-EPUB and embed-cover changes reach
  `setPublicationOptions`. `PublicationSettingsDialog` renders only when open
  and closes from its dismiss control. Existing selector and menu-bar tests
  still pass.
- `tsc --noEmit` is clean; the full React suite is green.

## Sign-off status

Scoped decomposition seal: issued for `bd7116e` (parent `5ca4f77`) and confirmed
to carry to `63fffdf` (removal of the duplicated helper text). Coverage is
`bd7116e` + `63fffdf` with contract docs `docs/publication-settings.md`.
Evidence: `../devlogs/2026-12-10-publication-settings-decomposition-review.md`
(including the "Extension 63fffdf" section). It covers the stable/volatile
split, reasons for change, dependency direction, orchestration versus
presentation placement, and the replaceable dialog shell. It does not cover
correctness or E2E acceptance and is not a milestone seal.

The reviewer found no layer violation. Its three non-blocking observations:
the AZW3/EPUB rule is mirrored in the panel (acceptable because the UI needs the
immediate switch state and the backend stays authoritative); the two persistence
conventions are intentional and now stated in the contract; and
"presentation only" is the accurate description of the panel, since the reusable
pieces are the UI primitives it composes.

Record correction: an earlier draft of this seal-recording commit also bumped
`iriebook-tauri-ui/src-tauri/tauri.conf.json` from `0.1.40` to `0.1.41`. That is
packaging/app-version metadata, not code, dependency, placement or
orchestration, so it does not affect either seal. It has been split into its own
`bump version` commit so the E2E acceptance target stays unambiguous. The
decomposition seal covers the code at `bd7116e` + `63fffdf` only.

Scoped E2E/acceptance seal: issued for `bd7116e + 63fffdf` with the test-only
commit `74ba1ce test(e2e): open publication settings before choosing formats`.
Two consecutive clean-worktree runs of the global-profile journey and the
build-results journey at `bd7116e` cover the gear placement, the removal of the
inline row and menu-bar selector, the dialog's formats/embed-cover/profile
controls, the AZW3-implies-EPUB rule, profile persistence across closing and
reopening, the inherited per-book tab, the local and Google Docs publication
outputs, the retired config key, legacy artwork, the saved-session restore, and
the honest build-result dialogs and queue. The text-only `63fffdf` delta (both
duplicated helper lines and the unused key removed) passed a smoke re-run of
both journeys at that commit, plus 84 React files / 414 tests and a clean
`tsc`. Evidence: `../devlogs/2026-12-11-publication-settings-acceptance.md`, the
`2026-12-11-publication-settings-*-bd7116e` logs and the
`2026-12-11-publication-settings-63fffdf-*` logs. The later `154c99d bump
version` only changes `tauri.conf.json` app-version metadata and is outside the
acceptance target, matching the decomposition record. This seal does not
replace the decomposition verdict and is not a milestone seal.

Milestone decomposition seal remains `0aca2a5`. Nothing pushed or merged.
