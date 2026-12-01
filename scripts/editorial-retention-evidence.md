# Editorial-history retention — independent acceptance

Revision: **`a599cd9`** (`feat(editorial): retire dead editor history automatically`) on top of
`826c316`.

## Verdict

**PASS — scoped independent acceptance for automatic retention.** This is a slice acceptance,
not a milestone seal.

## Independent evidence

### Core / manager — 3/3 PASS

`iriebook/tests/editorial_retention_acceptance.rs` uses a real temporary edition, draft manager,
retention manager and state reader:

- five clean heads reduce to the newest two; an unreferenced snapshot is removed; current state
  and both retained checkpoints still read;
- a dirty branch survives and remains resumable; a pending editorial write skips the pass
  without deleting history;
- a symlink in editorial state refuses the pass without deleting any draft.

### Open path — 2/2 PASS

`iriebook-ui-common/tests/editorial_retention_acceptance.rs` uses the shared session surface:

- six ordinary clean opens keep the draft-head count bounded and current state readable;
- dirty work still requires explicit `ResumeRequired` after a fresh session.

## Named limits

- No native UI case: the ten-minute settlement trigger was not forced through the desktop
  surface. The clean-open trigger is covered at the shared open path; settlement is covered by
  production integration tests and was not duplicated natively.
- The independent core test uses a synthetic edition, not the copied real edition; the reported
  real-edition 36 → 2 heads / 236 → 55 snapshots measurement is production evidence, not
  independently reproduced here.
- The symlink refusal test is Unix-only.
- No Git-history rewrite is asserted; retention removes working-tree snapshots only.
- No manual cleanup command or UI button is expected.

## Commands

- `cargo test -p iriebook --test editorial_retention_acceptance` — 3/3
- `cargo test -p iriebook-ui-common --test editorial_retention_acceptance` — 2/2
