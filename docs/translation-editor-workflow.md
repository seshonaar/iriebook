# Translation chapter workflow

One visible sequence per chapter: draft, review and edit the text, accept, then move on.
The ribbon in the chapter header names those steps; opening a chapter again restores
whichever step is still unfinished.

## Opening a translation

- Selecting a translation edition reads and prepares its editorial workspace on a blocking
  worker, so the window keeps painting while the edition loads. An “Opening or saving
  editorial work…” status line with a spinner is shown until the workspace arrives; retry
  remains available if opening fails.
- The projections read alongside the workspace — overlays, assessment view, generation and
  source-update records, auto-translation previews, manual instructions, and connection
  settings — also run on the blocking worker and fill in as they arrive. A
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
  change the translator role.

## Manual instructions and the way onward

- Manual instructions are optional, human-authored guidance. They are never generated or
  rewritten by AI. Book guidance lives beside the source and is shared by every edition;
  edition guidance specialises that edition. Both are composed verbatim into translation,
  assessment and source-update prompts as binding instructions.
- The Instructions tool in the chapter workspace shows Edition guidance first and Book
  guidance second, with each save button beside its field label; it edits the two homes
  independently. A save is compare-and-swap against the hash the form read; a stale write
  is refused and reported without changing either home. Empty text removes that home. The
  guidance explanation lives in the Authoring Guide rather than the panel.
- There is no automatic knowledge extraction, glossary entry store, review gate or world-fact
  memory. A `knowledge.json` left on disk by an older build is ignored and not rewritten.
- After a chapter is accepted, **Next chapter** appears directly in the chapter header
  ribbon when a later chapter exists. It is the only onward primary action; there is no
  knowledge review step or "Finish knowledge review" action. The header's compact next
  arrow is hidden while that primary action is shown. On the last chapter, no onward action
  is shown; the accepted chapter stays available for editing.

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
  that chapter, allows replacing its text for review, and never accepts it. It always
  resolves the translator role as it is at start and plans a fresh attempt with that
  connection; it does not reuse a cached completed or resumable attempt from the chapter.
  An existing live attempt is superseded (or an unresolved unknown outcome blocks with its
  acknowledgement rule), and the provider/model stored on historical records is
  informational provenance only, never the model a new provider call sends. A missing
  translator role refuses instead of falling back to cached text or another connection.
- The manager resolves scope, acceptance and overwrite; Tauri commands and React/TS hooks
  only choose the intent and expose explicit user choices. Both
  surfaces observe the same live run events; progress and stop remain available wherever
  the active run is shown.
