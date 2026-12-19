# Translation assessment review

## Contract

The Assess surface projects findings from the verified, durable assessment report. Findings are
advisory: they never block accepting a chapter or publishing.

- **Apply correction** is the only finding action that changes the manuscript. It writes one
  suggested replacement through the shared editorial save path and adopts the returned
  workspace.
- After an applied correction the editor stays on the replacement: the replacement range is
  selected, focused and scrolled into view so the applied wording can be read and edited
  freely. A confirmation card shows **Applied and saved** with **Undo correction** and, when
  another finding remains, **Next finding**. Nothing advances automatically. Undo uses the
  editor's own history, and editing the applied text or selecting another finding clears the
  card. If no other finding remains, Next finding is not offered.
- **Dismiss** skips a finding without applying anything. It is view state only: the assessment
  report, coverage, verdict and stored findings are not modified, and the finding is not marked
  applied or rejected.
- A dismissed finding leaves the review queue for the current review session. Its row, overlay
  highlight and ribbon entry disappear, and the correction bubble advances to the next
  remaining finding in cyclic order from the dismissed one. Dismissing the last one closes
  the bubble.
- The queue is the report's findings minus the dismissed set. Both the dismiss step and the
  explicit **Next finding** action read that queue, so a dismissed finding is never selected
  again by either.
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

Earlier dismiss slice sealed at `1e6fc6b` (`7eb0577`).
Current production covered: `cda05dc` (stay on the applied correction before moving on;
supersedes the automatic post-apply advance).
Scoped decomposition seal: issued for `cda05dc` (docs `f12f671`); evidence in
`../devlogs/2026-12-19-assessment-apply-stay-decomposition-review.md`.
Scoped E2E/acceptance seal: issued for `cda05dc` with test-only `837c4d4`; evidence in
`../devlogs/2026-12-19-assessment-apply-stay-acceptance.md`.
Follow-up: split `EditionEditor.tsx` and give the dismissal queue its own
`useDismissedFindings` hook when the component is split.
Milestone `4db873c`; nothing pushed or merged.
