# Book detail toolbar

The book viewer's detail header is a single compact toolbar. Its contract:

- **Open Folder** is an icon-only action with the accessible name from
  `common.actions.openFolder`; it has no visible label.
- Output links are listed directly, without a **View Book** label. Each link
  shows its generated freshness state: normal link color for fresh, amber/orange
  with a warning icon for outdated, and muted with a help icon for unknown
  legacy builds; the tooltip lists stale reasons and the build time. See
  `docs/generated-book-freshness.md`.
- The **Metadata**, **Cover**, **PDF Profile**, and **Style** tabs live in the
  same toolbar row, in that order.
- The overflow menu stays at the far right.
- **Edit Metadata** is a pencil floating at the top-right of the Metadata view
  (`absolute right-0 top-0`), not a separate toolbar row. Metadata fields
  reserve right padding so the pencil does not overlap them. The pencil keeps
  an `sr-only` **Edit Metadata** label for assistive technology and native
  selectors.

## Tab persistence

The selected detail tab is session UI state, stored as
`AppState.bookDetailTab` (`SET_BOOK_DETAIL_TAB`). Selecting another book
remounts the viewer's detail panel, which reads this value, so Cover, PDF
Profile, or Style stays selected instead of falling back to Metadata. A fresh
session starts on Metadata. The tab is not a property of a book and is not persisted to
disk.
