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

- **Draft with AI** in the chapter header runs the generation machinery scoped to the
  current chapter with `include_existing` enabled and `accept` false; the saved draft
  still waits for a person to review and accept it.
- **Auto-translate the rest** is book-wide: its preview and start carry no chapter scope,
  so the backend walks every remaining chapter through draft, accept and the next
  chapter in one run. It keeps its own plan, overwrite option and outcome, and is not
  narrowed to whichever chapter is open in the editor.
- Both surfaces observe the same live run events; progress and stop remain available
  wherever the active run is shown.

## Status

Earlier knowledge onward slice sealed at `226de35` (`f5271b3`, `1dedf10`; superseded
`a3d913a` and `e7a7d80`).
Current production covered: `62aab18` (keep book-wide auto translation unscoped).
Scoped decomposition seal: withdrawn for `62aab18` (retracted after Andrei's
core-owned-intent policy objection; awaiting superseding production SHA); evidence in
`../devlogs/2026-12-19-auto-translate-scope-decomposition-review.md`.
Scoped E2E/acceptance seal: withheld for `62aab18` (retracted after Andrei's
core-owned-intent policy objection; awaiting superseding production SHA); test-only
`5771c4b` is kept local only.
Milestone `4db873c`; nothing pushed or merged.
