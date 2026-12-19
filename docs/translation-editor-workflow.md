# Translation chapter workflow

One visible sequence per chapter: draft, review and edit the text, accept, decide the
knowledge suggestions, then move on. The ribbon in the chapter header names those steps;
opening a chapter again restores whichever step is still unfinished.

## Knowledge review and the way onward

- The guided knowledge panel opens above the bilingual editors. It keeps the review and
  its approval in one place so the reviewer does not have to hunt in the header.
- When knowledge is finished (`applied` or `no_change`), or when the review proposed no
  changes and needs only completion, the primary **Next chapter** action appears at the
  end of the open knowledge panel while the manuscript tab is visible. The header keeps
  its own primary action whenever the panel is closed or hidden by another workspace tab;
  exactly one is shown at a time.
- On the last chapter the action reads **Finish knowledge review**.
- Skipping knowledge remains an explicit secondary action. The header's compact next
  arrow stays available only while knowledge is still pending or the chapter is retired,
  so browsing chapters never silently implies the review is done.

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

## Status

Earlier knowledge onward slice sealed at `226de35` (`f5271b3`, `1dedf10`).
Current production covered: `777a3e5` (closed manager intent for auto-translation;
supersedes the withdrawn `62aab18` scope-only fix).
Scoped decomposition seal: issued for `777a3e5` (docs `9390125`); evidence in
`../devlogs/2026-12-19-auto-translation-intent-decomposition-review.md`.
Scoped E2E/acceptance seal: issued for `777a3e5` with test-only `824193d`; evidence in
`../devlogs/2026-12-19-auto-translation-intent-acceptance.md` (supersedes local
`5771c4b` and the withdrawn `62aab18`).
Milestone `4db873c`; nothing pushed or merged.
