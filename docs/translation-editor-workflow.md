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

## Status

Production covered: `226de35` (Next chapter in the finished knowledge panel; offers
Finish knowledge review on the last chapter; supersedes `a3d913a` and `e7a7d80`).
Scoped decomposition seal: issued for `226de35` (docs `f5271b3`); evidence in
`../devlogs/2026-12-19-knowledge-next-chapter-decomposition-review.md`.
Scoped E2E/acceptance seal: issued for `226de35` with test-only `1dedf10`; evidence in
`../devlogs/2026-12-19-knowledge-next-chapter-acceptance.md`.
Milestone `4db873c`; nothing pushed or merged.
