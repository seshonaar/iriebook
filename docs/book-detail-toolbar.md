# Book detail toolbar

The book viewer's detail header is a single compact toolbar. Its contract:

- **Open Folder** is an icon-only action with the accessible name from
  `common.actions.openFolder`; it has no visible label.
- Output links are listed directly, without a **View Book** label.
- The **Metadata**, **Cover**, and **PDF Profile** tabs live in the same toolbar
  row, in that order.
- The overflow menu stays at the far right.
- **Edit Metadata** is a pencil floating at the top-right of the Metadata view
  (`absolute right-0 top-0`), not a separate toolbar row. Metadata fields
  reserve right padding so the pencil does not overlap them. The pencil keeps
  an `sr-only` **Edit Metadata** label for assistive technology and native
  selectors.

## Tab persistence

The selected detail tab is session UI state, stored as
`AppState.bookDetailTab` (`SET_BOOK_DETAIL_TAB`). Selecting another book
remounts the viewer's detail panel, which reads this value, so Cover or PDF
Profile stays selected instead of falling back to Metadata. A fresh session
starts on Metadata. The tab is not a property of a book and is not persisted to
disk.

## Status (2026-12-05)

- Layout commit `fcdc0df`; decomposition approved as a presentation-only change
  and E2E accepted it with test commit `7710f0e`. The acceptance covers the
  icon-only folder action, removed View Book label, toolbar tab row/order, the
  floating pencil, and the three panes. Fresh counts: MetadataDisplay 6/6,
  full frontend 355/355 across 65 files.
- Follow-ups on the earlier secondary-detail removal were closed in `9ea3e95`.
- Tab persistence commit `5f3f494`; decomposition approved at observed HEAD
  `07cdac5`. `AppState.bookDetailTab` was confirmed as the right owner because
  the choice is navigation state, not a book fact, and the viewer/component
  lifetime is shorter than the requirement. E2E accepted it with test commit
  `b676a08`: Cover and PDF Profile stay active when the viewer remounts with a
  different `bookPath`, and the toolbar checks remain green. Fresh counts:
  MetadataDisplay + AppContext + acceptance 43/43, full frontend 357/357.
  Scoped acceptance for `fcdc0df` + `5f3f494`.
- Non-blocking follow-ups recorded: if a fourth tab appears, derive the
  vocabulary from one exported `BOOK_DETAIL_TABS` tuple; per-book memory, if
  ever wanted, belongs in a book-keyed map in the same session state; disk
  persistence, if requested, belongs in the existing session persistence; the
  Metadata/PDF Profile literals remain a separate i18n pass.
- The tab labels **Metadata** and **PDF Profile** are still literals; Cover uses
  `t("cover.open")`. Externalizing the remaining two is a separate i18n pass.
- Milestone decomposition seal remains `4db873c`.
