# Translation chapter workflow

One visible sequence per chapter: draft, review and edit the text, accept, decide the
knowledge suggestions, then move on. The ribbon in the chapter header names those steps;
opening a chapter again restores whichever step is still unfinished.

## Opening a translation

- Selecting a translation edition reads and prepares its editorial workspace on a blocking
  worker, so the window keeps painting while the edition loads. An “Opening or saving
  editorial work…” status line with a spinner is shown until the workspace arrives; retry
  remains available if opening fails.
- The projections read alongside the workspace — overlays, assessment view, generation and
  source-update records, auto-translation previews, knowledge instructions and records, and
  connection settings — also run on the blocking worker and fill in as they arrive. A
  response for a chapter or revision that has since been superseded is ignored, so the
  editor shows the latest requested projection.
- Once a workspace is open, reading the editor view and these projections does not take the
  edition writer lease; only writes and the first open (history migration, retention and
  checkpoint creation) do. Auto-translation previews wait until the workspace is open so
  they do not race the initial load.
- A projection that finds a pending operation dispatch marker while another writer holds
  the lease leaves the stored operation unchanged and lets the next inspection or settled
  event recover it, instead of failing with a lock-busy error.

## Review connection in the chapter header

- A compact selector immediately after **Review with AI** shows the machine-local connection
  assigned to the assessor role. Selecting another saved connection assigns that role
  immediately through the revision-checked connection settings write; there is no separate
  save step.
- The selector is offered wherever **Review with AI** is offered. It is disabled while the
  connection view is loading or a write is in flight, shows a placeholder when no assessor
  connection is assigned, and shows a disabled empty state when no connections are saved.
- A refused write leaves the previous assignment displayed and reports the error.
- **Review with AI** keeps using the saved assessor role at start (`connection: null` in the
  start request), so the next review uses the selected connection. Changing it does not
  change the translator or knowledge role.

## Knowledge review and the way onward

- The guided knowledge panel opens above the bilingual editors. It keeps the review and
  its approval in one place so the reviewer does not have to hunt in the header.
- When knowledge is finished (`applied` or `no_change`), or when the review proposed no
  changes and needs only completion, the primary **Next chapter** action appears in the
  chapter header ribbon as a first-class action. It stays there whether the knowledge panel
  is open, closed, or hidden by another workspace tab, and the review panel never hosts or
  duplicates it. Exactly one is shown at a time.
- On the last chapter the action reads **Finish knowledge review**.
- Skipping knowledge remains an explicit secondary action. The header's compact next
  arrow stays available only while knowledge is still pending or the chapter is retired,
  so browsing chapters never silently implies the review is done.

## Bilingual scroll sync

- With **Sync scrolling** enabled, scrolling either bilingual pane aligns the other pane
  by paragraph number rather than by proportional pixel offset. Paragraphs are the
  numbered non-blank Markdown lines shown in each pane's gutter.
- The pane being scrolled is the anchor: its first numbered paragraph intersecting the
  visible viewport determines the target paragraph number, measured with a top offset of
  about one line so a paragraph becomes the anchor as it approaches the top edge rather
  than only when its top edge touches it. When the scrolled viewport shows only blank
  lines or the document has no numbered paragraphs, the other pane does not move.
- The other pane scrolls so the paragraph with the same number starts at the top of its
  viewport. If that number is beyond the paragraphs available in the other pane, it
  clamps to the last paragraph and the scroll limit. Differing paragraph heights make the
  offset jump, but both panes stay on the same paragraph index.
- The pane receiving the scroll gesture owns the sync while the gesture settles.
  Scroll events produced by mirroring the other pane, including CodeMirror measurement
  or scroll-anchoring adjustments, are not treated as new user input and cannot take
  over or move the gesturing pane back. Programmatic mirroring without a gesture still
  avoids echoing a return scroll. With sync disabled, both panes scroll independently.

## Draft with AI and book-wide auto-translation

- Auto-translation lives in `iriebook-ui-common` (framework-agnostic shared core) and
  accepts one closed `AutoTranslationRequest` for both preview and start:
  `AutoTranslationIntent::TranslateRemaining { include_existing }` or
  `AutoTranslationIntent::DraftChapter { chapter }`. There is no `accept` field and
  no top-level chapter scope.
- **TranslateRemaining** is the book-wide intent: the manager walks every remaining
  chapter in publication order, accepts manuscript chapters, drafts metadata without
  accepting it, and carries the explicit overwrite checkbox as `include_existing`.
- **DraftChapter** is the single-chapter Draft with AI intent: the manager targets only
  that chapter, allows replacing its text for review, never accepts it, and records the
  knowledge-before version.
- The manager resolves scope, acceptance, overwrite and knowledge policy; Tauri commands
  and React/TS hooks only choose the intent and expose explicit user choices. Both
  surfaces observe the same live run events; progress and stop remain available wherever
  the active run is shown.
