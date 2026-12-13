# Publication settings

Status: implemented 2026-12-10; scoped decomposition and E2E/acceptance seals
cover `b3cb831 + b841423` (the later `bump version` commit is packaging-only).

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

## Status

Production covered: `b3cb831 + b841423`.
Scoped decomposition seal: issued, carries to `b841423`.
Scoped E2E/acceptance seal: issued with test-only `1171ef1`; both journeys
re-ran green at `b841423`. The later `c5d4c96` app-version bump is outside both
seals.
Evidence: `../devlogs/2026-12-10-publication-settings-decomposition-review.md`,
`../devlogs/2026-12-11-publication-settings-acceptance.md` and the `b3cb831` /
`b841423` logs.
Milestone `4db873c`; nothing pushed or merged.
