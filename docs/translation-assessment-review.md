# Translation assessment review

## Contract

The Assess surface projects findings from the verified, durable assessment report. Findings are
advisory: they never block accepting a chapter or publishing.

- **Apply correction** is the only finding action that changes the manuscript. It writes one
  suggested replacement through the shared editorial save path and adopts the returned
  workspace.
- **Dismiss** skips a finding without applying anything. It is view state only: the assessment
  report, coverage, verdict and stored findings are not modified, and the finding is not marked
  applied or rejected.
- A dismissed finding leaves the review queue for the current review session. Its row, overlay
  highlight and ribbon entry disappear, and the correction bubble advances to the next
  remaining finding in cyclic order from the dismissed one. Dismissing the last one closes
  the bubble.
- The queue is the report's findings minus the dismissed set. Both the dismiss step and the
  post-apply advance read that queue, so a dismissed finding is never selected again by either.
- **Restore dismissed findings** returns every skipped finding in the current review session.
  Restore is all-or-nothing; per-finding restore is not part of this slice.
- The editor stays mounted during in-session navigation, so dismissals persist while the user
  moves between tabs, editions and libraries. Starting a new app process starts a new review
  session and brings skipped findings back. "Dismiss" therefore means "skip for this session",
  not "hide permanently" and not "reject in storage".
- A finding-scoped accessible name identifies each Dismiss control by its target.

## Named limits

- Dismissal is not durable. It records no review decision and does not survive an app restart.
- Dismissal does not change assessment coverage. A partial report stays partial, and the
  dismissed count is a view count, not a report fact.
- The durable report remains authoritative: it still lists a finding the reviewer skipped.

## Status

Production covered: `1e6fc6b` (dismiss a review finding; slice base `78a60dd`).
Scoped decomposition seal: issued for `1e6fc6b`.
Scoped E2E/acceptance seal: issued for `1e6fc6b` with test-only `7eb0577`;
evidence in `../devlogs/2026-12-13-editor-dismiss-acceptance.md`.
Follow-up: split `EditionEditor.tsx` (1108 lines) and give the dismissal queue its
own `useDismissedFindings` hook when the component is split.
Milestone `4db873c`; nothing pushed or merged.
