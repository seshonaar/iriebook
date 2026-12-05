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

- Layout commit `0f90b9e`; decomposition approved as a presentation-only change.
- Follow-ups on the earlier secondary-detail removal were closed in `bf3dc23`.
- Tab persistence commit `5a3c592`; decomposition review and native acceptance
  are pending.
- The tab labels **Metadata** and **PDF Profile** are still literals; Cover uses
  `t("cover.open")`. Externalizing the remaining two is a separate i18n pass.
- Milestone decomposition seal remains `0aca2a5`.
