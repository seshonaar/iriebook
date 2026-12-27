# Library Changes view

The **Changes** tab shows commit history and the text differences in a
revision or in the uncommitted working tree. Every book and translation edition
is presented as one virtual book, never as a separate tab per stored file.

## Virtual books

- An original book's virtual book folds its manuscript together with
  `metadata.yaml`, `cover.yaml`, `blurb.md`, `copyright.txt`,
  `content-images.yaml`, `config.json`, and its shared manual instructions.
- A translation edition's virtual book reconstructs the manuscript by
  concatenating the ordered published chapter working snapshots from
  `chapters.json` (falling back to the edition manuscript when no editorial
  state exists). It folds the same edition companions plus the source book's
  shared manual instructions and the edition's own manual instructions.
- Absent optional sections are omitted; present empty sections keep their
  section heading.
- Snapshot files, chapter state, manifests, locks and local history are storage
  details. They never become their own diff tabs. Snapshot and state changes
  still make the edition's local-changes pencil appear.
- Files owned by a book or edition that are not folded text (for example
  `cover.jpg` or imported images) appear in the virtual book as readable asset
  notices: `<relative path> changed`, `added`, or `removed`.

## Revisions and working tree

- Each affected book or edition contributes one virtual book diff. A revision
  touching several editions produces one virtual book per edition, alongside any
  affected original book.
- Added and deleted files compare the missing side as empty text, so new books,
  removed sections, and root commits produce full diffs instead of aborting the
  change list.
- Text files outside any book folder remain individual diffs. Files inside a
  book or edition folder are represented only through that book's virtual book.
- The revision diff command processes the virtual-book build on the blocking
  worker pool so the window stays responsive.
- Unreadable or missing change data is shown as an inline error; a commit with
  no displayed changes shows an empty-state message. Local-diff failures and
  empty results are reported as toasts.
